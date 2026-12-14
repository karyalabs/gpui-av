//! Bound decoded read-ahead on small local movies. This queue is
//! upstream of appsink. Leave network buffering and audio alone.
use super::{Caps, Object, ffi};
use std::ffi::{c_uint, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

/// # Safety
/// The playbin is live and has not entered READY yet.
pub(super) unsafe fn watch(api: &ffi::Api, playbin: *mut c_void) {
    // SAFETY: playbin owns the handler and no data is borrowed.
    unsafe {
        (api.gobject.g_signal_connect_data)(
            playbin,
            c"element-setup".as_ptr(),
            element_setup as *mut c_void,
            ptr::null_mut(),
            None,
            0,
        );
    }
}

unsafe extern "C" fn element_setup(_: *mut c_void, element: *mut c_void, _: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: the signal borrows the element. The returned pad reference
    // is ours. Tie the flag to the pad without retaining its parent.
    unsafe {
        if ffi::string((api.gobject.g_type_name_from_instance)(element)).as_deref()
            != Some("GstQueue")
        {
            return;
        }
        let raw = (api.gst.gst_element_get_static_pad)(element, c"sink".as_ptr());
        if raw.is_null() {
            return;
        }
        let pad = Object(raw);
        (api.gobject.g_signal_connect_data)(
            pad.0,
            c"notify::caps".as_ptr(),
            negotiated as *mut c_void,
            Box::into_raw(Box::new(AtomicBool::new(false))).cast(),
            Some(release),
            0,
        );
    }
}

unsafe extern "C" fn release(data: *mut c_void, _: *mut c_void) {
    // SAFETY: the handler owns this allocation and frees it once.
    drop(unsafe { Box::from_raw(data.cast::<AtomicBool>()) });
}

fn eligible(caps: &Caps) -> bool {
    let gst = &caps.api.gst;
    // SAFETY: current caps are fixed. The borrowed structure, features
    // and strings live for as long as these caps.
    unsafe {
        let s = (gst.gst_caps_get_structure)(caps.raw, 0);
        let features = (gst.gst_caps_get_features)(caps.raw, 0);
        let (mut w, mut h, mut num, mut den) = (0, 0, 0, 0);
        !s.is_null()
            && !features.is_null()
            && (gst.gst_caps_features_is_any)(features) == 0
            && (gst.gst_caps_features_contains)(features, c"memory:SystemMemory".as_ptr()) != 0
            && ffi::string((gst.gst_structure_get_name)(s)).as_deref() == Some("video/x-raw")
            && ffi::string((gst.gst_structure_get_string)(s, c"format".as_ptr())).as_deref()
                == Some("I420")
            && (gst.gst_structure_get_int)(s, c"width".as_ptr(), &mut w) != 0
            && (gst.gst_structure_get_int)(s, c"height".as_ptr(), &mut h) != 0
            && (gst.gst_structure_get_fraction)(s, c"framerate".as_ptr(), &mut num, &mut den) != 0
            && w > 0
            && h > 0
            && i64::from(w) * i64::from(h) <= 720 * 576
            && num > 0
            && den > 0
            && i64::from(num) <= 30 * i64::from(den)
    }
}

fn next_limit(short: bool, current: u32, has_minimum: bool) -> Option<c_uint> {
    match (short, current, has_minimum) {
        (true, 3, false) => Some(1),
        (false, 1, _) => Some(3),
        _ => None,
    }
}

unsafe extern "C" fn negotiated(pad: *mut c_void, _: *mut c_void, data: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: notify borrows this queue's sink pad and flag. Hold both
    // returned references until after reading the queue's typed properties.
    unsafe {
        let raw = (api.gst.gst_pad_get_current_caps)(pad);
        if raw.is_null() {
            return;
        }
        let short = eligible(&Caps { api, raw });
        let changed = &*data.cast::<AtomicBool>();
        if short == changed.load(Ordering::Relaxed) {
            return;
        }
        let parent = (api.gst.gst_pad_get_parent_element)(pad);
        if parent.is_null() {
            return;
        }
        let queue = Object(parent);
        let (mut limit, mut buffers, mut bytes, mut time) = (0u32, 0u32, 0u32, 0u64);
        (api.gobject.g_object_get)(
            queue.0,
            c"max-size-buffers".as_ptr(),
            &mut limit,
            c"min-threshold-buffers".as_ptr(),
            &mut buffers,
            c"min-threshold-bytes".as_ptr(),
            &mut bytes,
            c"min-threshold-time".as_ptr(),
            &mut time,
            ptr::null::<c_void>(),
        );
        // Only change the three-frame queue with no minimum fill.
        // Restore it if renegotiation changes the stream.
        let Some(next) = next_limit(short, limit, buffers != 0 || bytes != 0 || time != 0) else {
            return;
        };
        (api.gobject.g_object_set)(
            queue.0,
            c"max-size-buffers".as_ptr(),
            next,
            ptr::null::<c_void>(),
        );
        changed.store(short, Ordering::Relaxed);
        if std::env::var_os("GPUI_AV_GSTREAMER_STATS").is_some() {
            use std::io::Write;
            let _ = writeln!(
                std::io::stderr(),
                "gpui-av-gstreamer: decoded video queue {limit} -> {next}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_custom_queues_and_restores_previous_limit() {
        assert_eq!(next_limit(true, 3, false), Some(1));
        assert_eq!(next_limit(false, 1, false), Some(3));
        assert_eq!(next_limit(true, 3, true), None);
        for n in [0, 1, 2, 4, 200] {
            assert_eq!(next_limit(true, n, false), None);
        }
        assert_eq!(next_limit(false, 4, false), None);
    }

    #[test]
    #[ignore = "requires GStreamer"]
    fn only_known_sd_system_memory_i420_at_most_30_fps() {
        let api = ffi::api().unwrap();
        for (text, expected) in [
            (
                "video/x-raw,format=I420,width=640,height=360,framerate=24/1",
                true,
            ),
            (
                "video/x-raw,format=I420,width=720,height=576,framerate=30000/1001",
                true,
            ),
            (
                "video/x-raw,format=I420,width=640,height=360,framerate=60/1",
                false,
            ),
            (
                "video/x-raw,format=I420,width=640,height=360,framerate=0/1",
                false,
            ),
            ("video/x-raw,format=I420,width=640,height=360", false),
            (
                "video/x-raw,format=I420,width=1920,height=1080,framerate=24/1",
                false,
            ),
            (
                "video/x-raw(memory:DMABuf),format=I420,width=640,height=360,framerate=24/1",
                false,
            ),
            (
                "video/x-raw,format=NV12,width=640,height=360,framerate=24/1",
                false,
            ),
            ("audio/x-raw,format=F32LE,channels=2,rate=48000", false),
            ("text/x-raw,format=utf8", false),
        ] {
            let description = std::ffi::CString::new(text).unwrap();
            // SAFETY: each literal describes one fixed caps structure.
            let raw = unsafe { (api.gst.gst_caps_from_string)(description.as_ptr()) };
            assert!(!raw.is_null(), "{text}");
            assert_eq!(eligible(&Caps { api, raw }), expected, "{text}");
        }
    }
}
