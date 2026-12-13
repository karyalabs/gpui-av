//! Measure an embedded video without the lab's ticker and stats panel.
//! Run with a local film at least 15 seconds long, for example:
//! cargo run --release -p gpui-av-lab --example pacing -- "clips/real/Big Buck Bunny.mp4"

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, Render, Styled, Window, WindowBounds,
    WindowOptions, px, size,
};
use gpui_av::{PlaybackState, Source, VideoPlayer, video};
use serde_json::json;

#[path = "../src/metrics.rs"]
mod metrics;

struct Embedded {
    player: Entity<VideoPlayer>,
    renders: u64,
}

impl Render for Embedded {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        video(&self.player).size_full()
    }
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass the path to a film");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let bounds = Bounds::centered(None, size(px(640.), px(360.)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    inactive_frame_interval: None,
                    ..WindowOptions::default()
                },
                |_, cx| {
                    let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
                    player.update(cx, |player, cx| {
                        player.set_muted(true, cx);
                        player.play();
                    });
                    cx.new(|cx| {
                        cx.observe(&player, |_, _, cx| cx.notify()).detach();
                        Embedded { player, renders: 0 }
                    })
                },
            )
            .expect("open benchmark window");
        let view = window.entity(cx).expect("get benchmark view");
        cx.spawn(async move |cx| {
            let snapshot = |view: &Embedded, cx: &App| {
                let player = view.player.read(cx);
                assert_eq!(player.state(), &PlaybackState::Playing);
                (
                    view.renders,
                    player.stats(),
                    player.position(),
                    player.backend_name(),
                )
            };
            // Exclude device startup, preroll and the first uploads.
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let (renders, start, position, backend) = view.read_with(cx, snapshot);
            assert!(start.frames_presented > 0, "no picture after warmup");
            let cpu = metrics::cpu_time().expect("process CPU time");
            let wall = Instant::now();
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let elapsed = wall.elapsed().as_secs_f64();
            let cpu = metrics::cpu_time().unwrap() - cpu;
            let (end_renders, end, end_position, _) = view.read_with(cx, snapshot);
            let shown = end.frames_presented - start.frames_presented;
            assert!(shown > 0 && end_position > position, "playback stalled");
            println!(
                "{}",
                json!({
                    "backend": backend,
                    "seconds": elapsed,
                    "media_seconds": (end_position - position).as_secs_f64(),
                    "cpu_percent": cpu.as_secs_f64() * 100. / elapsed,
                    "rss_mib": metrics::resident_memory().map(|bytes| bytes as f64 / 1048576.),
                    "renders": end_renders - renders,
                    "presented": shown,
                    "dropped": end.frames_dropped - start.frames_dropped,
                    "video_fps": shown as f64 / elapsed,
                    "view_fps": (end_renders - renders) as f64 / elapsed,
                })
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
