//! Measure a running decoder without a window. Use a local file longer than 15 s.
//! The default keeps video decoding. --audio opens only the sound track.
//! --audio-output also unmutes the sound. E43 uses a private virtual sink.
use gpui::{App, AppContext};
use gpui_av::{PlaybackState, PlayerEvent, Source, VideoPlayer};
use serde_json::json;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[path = "support/captions.rs"]
mod captions;
#[path = "support/loading.rs"]
mod loading;
#[path = "support/memory.rs"]
mod memory;
#[path = "../src/metrics.rs"]
mod metrics;

fn rss() -> f64 {
    metrics::resident_memory().expect("RSS") as f64 / 1048576.
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass a file");
    let audio = matches!(
        std::env::args().nth(2).as_deref(),
        Some("--audio" | "--probe-audio" | "--audio-output")
    );
    gpui_platform::application().run(move |cx| measure(path, audio, cx));
}

fn measure(path: std::ffi::OsString, audio: bool, cx: &mut App) {
    if std::env::args().nth(2).as_deref() == Some("--probe-unused") {
        let cpu = metrics::cpu_time().unwrap();
        let initial = rss();
        let started = Instant::now();
        loading::init(cx);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            println!(
                "{}",
                json!({
                    "seconds": started.elapsed().as_secs_f64(),
                    "cpu_ms": (metrics::cpu_time().unwrap()-cpu).as_secs_f64()*1000.,
                    "initial_mib": initial,
                    "final_mib": rss(),
                })
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
        return;
    }
    let captions = std::env::args().nth(2).as_deref() == Some("--captions");
    loading::init(cx);
    let source = Source::file(path);
    let initial = rss();
    let started = Instant::now();
    let player =
        cx.new(|cx| VideoPlayer::new(if audio { source.audio_only() } else { source }, cx));
    let created = started.elapsed();
    let playing = Rc::new(Cell::new(None));
    let seeked = Rc::new(Cell::new(None));
    let events = cx.subscribe(&player, {
        let playing = playing.clone();
        let seeked = seeked.clone();
        move |_, event, _| match event {
            PlayerEvent::StateChanged(PlaybackState::Playing) if playing.get().is_none() => {
                playing.set(Some(started.elapsed()))
            }
            PlayerEvent::Seeked(_) => seeked.set(Some(Instant::now())),
            _ => {}
        }
    });
    player.update(cx, |p, cx| {
        p.set_muted(
            std::env::args().nth(2).as_deref() != Some("--audio-output"),
            cx,
        );
        if captions {
            p.select_text_track(Some(0));
        }
        p.play();
    });
    let play_returned = started.elapsed();
    cx.spawn(async move |cx| {
        let wait = |ms| Duration::from_millis(ms);
        let mut startup = None;
        if audio && std::env::args().nth(2).as_deref() == Some("--probe-audio") {
            let first_poll = started.elapsed();
            let mut last = first_poll;
            let mut longest = Duration::ZERO;
            let mut polls = 0;
            // Initializing a fallback can block while the system builds
            // its plugin registry. Never count this as active playback.
            loop {
                let now = started.elapsed();
                longest = longest.max(now - last);
                last = now;
                polls += 1;
                let (backend, state) =
                    player.read_with(cx, |p, _| (p.backend_name(), p.state().clone()));
                let failure = match state {
                    PlaybackState::Failed(error) => Some(format!("{:?}", error.kind())),
                    _ if started.elapsed() >= wait(20000) => Some("StartupTimeout".to_string()),
                    PlaybackState::Playing if playing.get().is_some() => None,
                    _ => {
                        cx.background_executor().timer(wait(20)).await;
                        continue;
                    }
                };
                startup = Some(json!({
                    "created_us": created.as_micros(),
                    "play_returned_us": play_returned.as_micros(),
                    "first_poll_us": first_poll.as_micros(),
                    "max_poll_gap_us": longest.as_micros(),
                    "polls": polls,
                    "observed_us": now.as_micros(),
                }));
                let Some(failure) = failure else { break };
                println!(
                    "{}",
                    json!({
                        "backend": backend,
                        "audio": true,
                        "open_failure": failure,
                        "startup": startup,
                        "elapsed_ms": started.elapsed().as_millis(),
                    })
                );
                cx.update(|cx| cx.quit());
                return;
            }
        }
        cx.background_executor().timer(wait(3000)).await;
        let snapshot = |p: &VideoPlayer, _: &App| {
            assert_eq!(p.state(), &PlaybackState::Playing);
            if !audio {
                assert!(p.info().has_video);
            }
            (p.backend_name(), p.position(), p.stats())
        };
        let (backend, position, before) = player.read_with(cx, snapshot);
        if captions {
            player.read_with(cx, |p, _| captions::check(p, "Orchard"));
        }
        let cpu = metrics::cpu_time().unwrap();
        let start = Instant::now();
        cx.background_executor().timer(wait(10000)).await;
        let seconds = start.elapsed().as_secs_f64();
        let used = (metrics::cpu_time().unwrap() - cpu).as_secs_f64();
        let (_, end, after) = player.read_with(cx, snapshot);
        let active = rss();
        let memory = memory::snapshot();
        assert!((end - position).as_secs_f64() > 9.5);
        if captions {
            player.read_with(cx, |p, _| captions::check(p, "Forest"));
        }
        player.update(cx, |p, _| p.pause());
        cx.background_executor().timer(wait(250)).await;
        let paused = player.read_with(cx, |p, _| p.position());
        let cpu = metrics::cpu_time().unwrap();
        let switches = (captions || audio).then(captions::switches).flatten();
        let idle = Instant::now();
        cx.background_executor().timer(wait(2000)).await;
        let idle_cpu =
            (metrics::cpu_time().unwrap() - cpu).as_secs_f64() / idle.elapsed().as_secs_f64();
        let switches = switches.and_then(|start| captions::switches()?.checked_sub(start));
        player.read_with(cx, |p, _| {
            if captions {
                captions::check(p, "Forest");
            }
            assert_eq!(p.state(), &PlaybackState::Paused);
            assert!(p.position().abs_diff(paused) < wait(100));
        });
        let seek = Instant::now();
        player.update(cx, |p, _| p.seek(wait(4000)));
        for _ in 0..200 {
            if seeked.get().is_some() {
                break;
            }
            cx.background_executor().timer(wait(10)).await;
        }
        let latency = seeked.get().expect("no seek completion") - seek;
        player.read_with(cx, |p, _| {
            assert!(p.position().abs_diff(wait(4000)) < wait(250))
        });
        drop(events);
        let weak = player.downgrade();
        drop(player);
        cx.background_executor().timer(wait(500)).await;
        assert!(weak.upgrade().is_none());
        let mut result = json!({
            "backend": backend,
            "audio": audio,
            "presented": after.frames_presented - before.frames_presented,
            "dropped": after.frames_dropped - before.frames_dropped,
            "unmounted": after.frames_unmounted - before.frames_unmounted,
            "media_seconds": (end-position).as_secs_f64(),
            "cpu_percent":100.*used/seconds,
            "rss_mib": active,
            "initial_mib": initial,
            "after_drop_mib": rss(),
            "playing_ms":playing.get().expect("no Playing event").as_secs_f64()*1000.,
            "seek_ms":latency.as_secs_f64()*1000.,
            "paused_cpu_percent": idle_cpu*100.
        });
        if let Some(startup) = startup {
            result["startup"] = startup;
        }
        if captions || audio {
            result["paused_switches"] = json!(switches);
        }
        if let Some(active) = memory {
            result["active_memory"] = active;
            result["released_memory"] = json!(memory::snapshot());
        }
        println!("{result}");
        cx.update(|cx| cx.quit());
    })
    .detach();
}
