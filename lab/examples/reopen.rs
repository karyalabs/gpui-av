//! Reopen a movie in one process, allowing the platform to retire each
//! player. Linux also counts descriptors after each release.
use gpui::{App, AppContext};
use gpui_av::{PlaybackState, Source, VideoPlayer};
use serde_json::json;
use std::time::{Duration, Instant};

#[path = "../src/metrics.rs"]
mod metrics;

fn main() {
    let path = std::env::args_os().nth(1).expect("pass a local movie");
    let cycles: usize = std::env::args()
        .nth(2)
        .map(|s| s.parse().expect("expected a cycle count"))
        .unwrap_or(100);
    let close = std::env::args_os().skip(3).any(|a| a == "--close");
    let audio = std::env::args_os().skip(3).any(|a| a == "--audio");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let source = Source::file(path);
        let source = if audio { source.audio_only() } else { source };
        cx.spawn(async move |cx| {
            let ms = Duration::from_millis;
            for cycle in 1..=cycles {
                let started = Instant::now();
                let cpu = metrics::cpu_time().expect("process CPU");
                let player = cx.new(|cx| VideoPlayer::new(source.clone(), cx));
                player.update(cx, |p, cx| {
                    p.set_muted(true, cx);
                    p.play();
                });
                loop {
                    let ready = player.read_with(cx, |p, _| {
                        assert!(
                            !matches!(p.state(), PlaybackState::Failed(_)),
                            "{:?}",
                            p.state()
                        );
                        p.state() == &PlaybackState::Playing && p.position() >= ms(100)
                    });
                    if ready {
                        break;
                    }
                    assert!(started.elapsed() < ms(5000), "timeout on cycle {cycle}");
                    cx.background_executor().timer(ms(20)).await;
                }
                let elapsed = started.elapsed().as_millis();
                let weak = player.downgrade();
                let closing = Instant::now();
                let close_ms = close.then(|| {
                    player.update(cx, |p, cx| p.close(cx));
                    closing.elapsed().as_secs_f64() * 1000.
                });
                drop(player);
                cx.background_executor().timer(ms(100)).await;
                assert!(weak.upgrade().is_none());
                let descriptors = std::fs::read_dir("/proc/self/fd").ok().map(Iterator::count);
                let row = json!({
                    "cycle": cycle,
                    "audio": audio,
                    "close_ms": close_ms,
                    "threads": std::fs::read_dir("/proc/self/task").ok().map(Iterator::count),
                    "open_to_100ms": elapsed,
                    "fds": descriptors,
                    "cpu_ms": (metrics::cpu_time().unwrap() - cpu).as_millis(),
                    "rss_mib": metrics::resident_memory().map(|v| v as f64 / 1048576.)
                });
                println!("{row}");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
