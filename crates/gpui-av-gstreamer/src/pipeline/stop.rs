//! Optional Linux teardown. Keep GPUI, bus watchers and proxy ownership
//! on the app thread. Give only playbin to GStreamer's own thread pool.
use super::{Pipeline, ffi};
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

// One outstanding NULL transition. Burst closes fall back to joining.
static STOPPING: AtomicBool = AtomicBool::new(false);

fn settled(pipeline: &Pipeline, expected: c_int, timeout_ns: u64) -> bool {
    let mut state = 0;
    // SAFETY: live playbin, writable state, optional pending output omitted.
    let result = unsafe {
        (pipeline.api.gst.gst_element_get_state)(
            pipeline.playbin,
            &mut state,
            ptr::null_mut(),
            timeout_ns,
        )
    };
    result == ffi::GST_STATE_CHANGE_SUCCESS && state == expected
}

pub(super) fn defer(pipeline: &Pipeline) -> bool {
    // Never start preroll during drop. Require a completed pause before
    // returning. The 2 ms timeout only bounds the second get_state call.
    if !pipeline.local
        || pipeline.source_setup.is_some()
        || !settled(pipeline, ffi::GST_STATE_PLAYING, 0)
        || !pipeline.set_state(ffi::GST_STATE_PAUSED)
        || !settled(pipeline, ffi::GST_STATE_PAUSED, 2_000_000)
        || STOPPING.swap(true, Ordering::AcqRel)
    {
        return false;
    }

    // SAFETY: call_async takes a reference before returning. Playbin owns
    // its sinks and each appsink callback retains its own Arc to Shared.
    // No callback borrows Pipeline. The API stays loaded for process life.
    unsafe {
        (pipeline.api.gst.gst_element_call_async)(
            pipeline.playbin,
            stop_playbin,
            ptr::null_mut(),
            finish_stop,
        );
    }
    true
}

unsafe extern "C" fn stop_playbin(element: *mut c_void, _: *mut c_void) {
    if let Ok(api) = ffi::api() {
        // SAFETY: gst_element_call_async holds a reference for this call.
        unsafe { (api.gst.gst_element_set_state)(element, ffi::GST_STATE_NULL) };
    }
}

unsafe extern "C" fn finish_stop(_: *mut c_void) {
    #[cfg(test)]
    COMPLETED.fetch_add(1, Ordering::Release);
    STOPPING.store(false, Ordering::Release);
}

#[cfg(test)]
static COMPLETED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use gpui_av::{PlaybackState, Source, VideoPlayer};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    #[gpui::test]
    #[ignore = "needs GStreamer and GPUI_AV_CLIP, run in isolation"]
    fn deferred_stop_releases_slot_and_keeps_handles_closed(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_CLIP").expect("GPUI_AV_CLIP"));
        let backend = Rc::new(crate::GStreamerBackend::new());
        let mut held = Vec::new();
        for audio in [false, true] {
            let before = COMPLETED.load(Ordering::Acquire);
            // A slow pause can legitimately take the synchronous path.
            for _ in 0..4 {
                let mut file = source.clone();
                if audio {
                    file = file.audio_only();
                }
                let player = cx.new(|cx| {
                    let mut p = VideoPlayer::with_backend(file, backend.clone(), cx);
                    p.set_muted(true, cx);
                    p.play();
                    p
                });
                let start = Instant::now();
                loop {
                    cx.run_until_parked();
                    let playing = player.read_with(cx, |p, _| {
                        assert!(!matches!(p.state(), PlaybackState::Failed(_)));
                        p.state() == &PlaybackState::Playing
                            && p.position() > Duration::from_millis(100)
                    });
                    if playing {
                        break;
                    }
                    assert!(start.elapsed() < Duration::from_secs(8));
                    std::thread::sleep(Duration::from_millis(10));
                }
                player.update(cx, |p, cx| p.close(cx));
                held.push(player);
                while STOPPING.load(Ordering::Acquire) {
                    assert!(start.elapsed() < Duration::from_secs(10), "stop stalled");
                    std::thread::sleep(Duration::from_millis(5));
                }
                if COMPLETED.load(Ordering::Acquire) > before {
                    break;
                }
            }
            assert!(
                COMPLETED.load(Ordering::Acquire) > before,
                "no async completion, audio={audio}"
            );
        }
        cx.run_until_parked();
        for player in held {
            player.read_with(cx, |p, _| assert_eq!(p.state(), &PlaybackState::Closed));
        }
    }
}
