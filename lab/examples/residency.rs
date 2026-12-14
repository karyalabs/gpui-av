//! Measure the cost of retaining player entities in an existing GPUI window.
//! Set GPUI_AV_MEMORY=1 on Linux for private and proportional memory.
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};
use gpui_av::{PlaybackState, Source, VideoPlayer};
use gpui_av_player::PlayerView;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[path = "support/memory.rs"]
mod memory;
#[path = "../src/metrics.rs"]
mod metrics;

struct Host(Option<Entity<PlayerView>>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.0 {
            None => div().size_full().child("Media host"),
            Some(view) => div().size_full().child(view.clone()),
        }
    }
}

fn footprint() -> Value {
    json!({
        "memory":memory::snapshot(),
        "rss_mib":metrics::resident_memory().map(|bytes| bytes as f64 / 1048576.),
        "fds":std::fs::read_dir("/proc/self/fd").ok().map(Iterator::count),
        "threads":std::fs::read_dir("/proc/self/task").ok().map(Iterator::count),
    })
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass a local film");
    let close = std::env::args().any(|arg| arg == "--close");
    let audio = std::env::args().any(|arg| arg == "--audio");
    gpui_platform::application().run(move |cx: &mut App| {
        let mut report = json!({"close":close,"audio":audio,"app":footprint()});
        let bounds = Bounds::centered(None, size(px(800.), px(530.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                inactive_frame_interval: None,
                ..WindowOptions::default()
            },
            |_, cx| cx.new(|_| Host(None)),
        );
        cx.spawn(async move |cx| {
            let ms = Duration::from_millis;
            let window = window.await.unwrap();
            let host = cx.update(|cx| window.entity(cx)).unwrap();
            cx.background_executor().timer(ms(1000)).await;
            report["window"] = footprint();
            cx.update(gpui_av_platform::init);
            cx.background_executor().timer(ms(1000)).await;
            report["registered"] = footprint();
            let mut held = Vec::new();
            for slot in ["first", "second"] {
                let started = Instant::now();
                let source = Source::file(path.clone());
                let player = cx.new(|cx| {
                    VideoPlayer::new(if audio { source.audio_only() } else { source }, cx)
                });
                player.update(cx, |p, cx| {
                    p.set_muted(true, cx);
                    p.play();
                });
                let view =
                    cx.new(|cx| PlayerView::new(player.clone(), cx).with_window_fullscreen());
                host.update(cx, |h, cx| {
                    h.0 = Some(view.clone());
                    cx.notify();
                });
                while !player.read_with(cx, |p, _| {
                    assert!(
                        !matches!(p.state(), PlaybackState::Failed(_)),
                        "{:?}",
                        p.state()
                    );
                    p.state() == &PlaybackState::Playing
                        && (audio || p.stats().frames_presented > 0)
                }) {
                    assert!(started.elapsed() < ms(10000), "startup stalled");
                    cx.background_executor().timer(ms(5)).await;
                }
                let ready = started.elapsed().as_secs_f64() * 1000.;
                cx.background_executor().timer(ms(3000)).await;
                let snapshot = |p: &VideoPlayer, _: &App| {
                    assert_eq!(p.state(), &PlaybackState::Playing);
                    (p.position(), p.stats())
                };
                let (position, before) = player.read_with(cx, snapshot);
                let cpu = metrics::cpu_time().unwrap();
                let wall = Instant::now();
                cx.background_executor().timer(ms(10000)).await;
                let seconds = wall.elapsed().as_secs_f64();
                let used = (metrics::cpu_time().unwrap() - cpu).as_secs_f64();
                let (end, after) = player.read_with(cx, snapshot);
                let shown = after.frames_presented - before.frames_presented;
                assert_eq!(shown == 0, audio);
                assert!(end.abs_diff(position + ms(10000)) < ms(500));
                let mut sample = footprint();
                sample["cpu_percent"] = json!(100. * used / seconds);
                sample["seconds"] = json!(seconds);
                sample["media_seconds"] = json!((end - position).as_secs_f64());
                sample["ready_ms"] = json!(ready);
                sample["presented"] = json!(shown);
                sample["dropped"] = json!(after.frames_dropped - before.frames_dropped);
                sample["drift_ms"] = json!(after.max_drift.map(|d| d.as_secs_f64() * 1000.));
                sample["backend"] = json!(player.read_with(cx, |p, _| p.backend_name()));
                sample["presenter"] = json!(player.read_with(cx, |p, _| p.presenter()));
                host.update(cx, |h, cx| {
                    h.0 = None;
                    cx.notify();
                });
                let stop = Instant::now();
                player.update(cx, |p, cx| if close { p.close(cx) } else { p.pause() });
                sample["command_ms"] = json!(stop.elapsed().as_secs_f64() * 1000.);
                cx.background_executor().timer(ms(500)).await;
                player.read_with(cx, |p, _| {
                    assert_eq!(
                        p.state(),
                        if close {
                            &PlaybackState::Closed
                        } else {
                            &PlaybackState::Paused
                        }
                    );
                    assert!(p.stats().frames_presented >= after.frames_presented);
                });
                sample["inactive"] = footprint();
                report[slot] = sample;
                held.push((view, player));
            }
            for slot in ["drop_second", "drop_first"] {
                let (view, player) = held.pop().unwrap();
                let weak = player.downgrade();
                drop(view);
                drop(player);
                cx.background_executor().timer(ms(500)).await;
                assert!(weak.upgrade().is_none(), "player retained");
                report[slot] = footprint();
            }
            println!("{report}");
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
