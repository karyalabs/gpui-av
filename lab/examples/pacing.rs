//! Measure an embedded video without the lab's ticker and stats panel.
//! Run with a local film at least 15 seconds long, for example:
//! cargo run --release -p gpui-av-lab --example pacing -- "clips/real/Big Buck Bunny.mp4"

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use gpui_av::{PlaybackState, Source, VideoPlayer, video};
use serde_json::json;

#[path = "../src/metrics.rs"]
mod metrics;

struct Embedded {
    player: Entity<VideoPlayer>,
    renders: u64,
    overlay: bool,
    blank_bar: bool,
    controls: Option<Entity<gpui_av_player::PlayerView>>,
}

impl Render for Embedded {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        if let Some(controls) = &self.controls {
            return controls.clone().into_any_element();
        }
        if self.blank_bar {
            // Match PlayerView at the default font size. Keep the picture
            // and panel fill identical when measuring the control widgets.
            return div()
                .size_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div().flex_1().min_h_0().child(
                        video(&self.player)
                            .letterbox_color(rgb(0x090b0e))
                            .size_full(),
                    ),
                )
                .child(div().flex_none().h(px(77.)).bg(rgb(0x171c23)))
                .into_any_element();
        }
        video(&self.player)
            .prefer_native_overlay(self.overlay)
            .size_full()
            .into_any_element()
    }
}

// A dedicated X server keeps display work visible in the CPU comparison.
// The driver supplies its process ID and Linux clock tick frequency.
fn server_cpu() -> Option<f64> {
    let pid = std::env::var("GPUI_AV_XSERVER_PID")
        .ok()?
        .parse::<u32>()
        .ok()?;
    let hz = std::env::var("GPUI_AV_CLK_TCK").ok()?.parse::<u64>().ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Fields 14 and 15 follow the parenthesized command in field 2.
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let user = fields.next()?.parse::<u64>().ok()?;
    let system = fields.next()?.parse::<u64>().ok()?;
    Some((user + system) as f64 / hz as f64)
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass the path to a film");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let mode = std::env::args_os()
            .nth(2)
            .and_then(|s| s.into_string().ok());
        let controls = mode.as_deref() == Some("--controls");
        let blank_bar = mode.as_deref() == Some("--blank-bar");
        let overlay = mode.as_deref() == Some("--overlay");
        let size = if controls || blank_bar {
            size(px(800.), px(530.))
        } else {
            size(px(640.), px(360.))
        };
        let bounds = Bounds::centered(None, size, cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                inactive_frame_interval: None,
                ..WindowOptions::default()
            },
            move |_, cx| {
                let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
                player.update(cx, |player, cx| {
                    player.set_muted(true, cx);
                    player.play();
                });
                let controls = controls.then(|| {
                    cx.new(|cx| {
                        gpui_av_player::PlayerView::new(player.clone(), cx).with_window_fullscreen()
                    })
                });
                cx.new(|cx| {
                    cx.observe(&player, |_, _, cx| cx.notify()).detach();
                    Embedded {
                        player,
                        controls,
                        renders: 0,
                        overlay,
                        blank_bar,
                    }
                })
            },
        );
        cx.spawn(async move |cx| {
            let window = window.await.expect("open benchmark window");
            let view = cx
                .update(|cx| window.entity(cx))
                .expect("get benchmark view");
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
            let server_start = server_cpu();
            let cpu = metrics::cpu_time().expect("process CPU time");
            let wall = Instant::now();
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let elapsed = wall.elapsed().as_secs_f64();
            let cpu = metrics::cpu_time().unwrap() - cpu;
            let server_percent = server_cpu()
                .zip(server_start)
                .map(|(end, start)| (end - start) * 100. / elapsed);
            let (end_renders, end, end_position, _) = view.read_with(cx, snapshot);
            let shown = end.frames_presented - start.frames_presented;
            assert!(shown > 0 && end_position > position, "playback stalled");
            println!(
                "{}",
                json!({
                    "backend": backend,
                    "blank_bar": blank_bar,
                    "server_percent":server_percent,
                    "presenter": view.read_with(cx, |view, cx| view.player.read(cx).presenter()),
                    "seconds": elapsed,
                    "media_seconds": (end_position - position).as_secs_f64(),
                    "cpu_percent": cpu.as_secs_f64() * 100. / elapsed,
                    "rss_mib": metrics::resident_memory().map(|bytes| bytes as f64 / 1048576.),
                    "renders": (!controls).then_some(end_renders - renders),
                    "presented": shown,
                    "dropped": end.frames_dropped - start.frames_dropped,
                    "video_fps": shown as f64 / elapsed,
                    "view_fps": (!controls).then_some((end_renders - renders) as f64 / elapsed),
                })
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
