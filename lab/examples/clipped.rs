//! Keep the full PlayerView in layout and move it outside a clipping parent.
//! Pass --check to require zero presentation while it is fully clipped.
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};
use gpui_av::{PlaybackState, Source, VideoPlayer};
use gpui_av_player::PlayerView;
use serde_json::json;
use std::time::{Duration, Instant};

#[path = "../src/metrics.rs"]
mod metrics;

struct View {
    player: Entity<VideoPlayer>,
    controls: Entity<PlayerView>,
    top: f32,
    renders: u64,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .top(px(self.top))
                .left_0()
                .w(px(800.))
                .h(px(530.))
                .child(self.controls.clone()),
        )
    }
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass a file");
    let check = std::env::args_os()
        .nth(2)
        .is_some_and(|arg| arg == "--check");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let bounds = Bounds::centered(None, size(px(800.), px(530.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                inactive_frame_interval: None,
                ..WindowOptions::default()
            },
            move |_, cx| {
                let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
                player.update(cx, |p, cx| {
                    p.set_muted(true, cx);
                    p.play();
                });
                let controls =
                    cx.new(|cx| PlayerView::new(player.clone(), cx).with_window_fullscreen());
                cx.new(|_| View {
                    player,
                    controls,
                    top: 0.,
                    renders: 0,
                })
            },
        );
        cx.spawn(async move |cx| {
            let window = window.await.expect("open window");
            let view = cx.update(|cx| window.entity(cx)).unwrap();
            let player = view.read_with(cx, |v, _| v.player.clone());
            let snapshot = |v: &View, cx: &App| {
                let p = v.player.read(cx);
                assert_eq!(p.state(), &PlaybackState::Playing);
                (p.stats(), p.position(), v.renders)
            };
            let ms = Duration::from_millis;
            cx.background_executor().timer(ms(3000)).await;
            let (visible, _, _) = view.read_with(cx, snapshot);
            assert!(visible.frames_presented > 0);
            view.update(cx, |v, cx| {
                v.top = 550.;
                cx.notify();
            });
            cx.background_executor().timer(ms(500)).await;
            let (start, position, renders) = view.read_with(cx, snapshot);
            let cpu = metrics::cpu_time().unwrap();
            let wall = Instant::now();
            cx.background_executor().timer(ms(10000)).await;
            let seconds = wall.elapsed().as_secs_f64();
            let used = (metrics::cpu_time().unwrap() - cpu).as_secs_f64();
            let (end, finish, last) = view.read_with(cx, snapshot);
            let rss = metrics::resident_memory().unwrap();
            assert!(finish.abs_diff(position + ms(10000)) < ms(500));
            if check {
                assert_eq!(end.frames_presented, start.frames_presented);
                if player.read_with(cx, |p, _| p.backend_name()) == "gstreamer" {
                    assert!(end.frames_unmounted > start.frames_unmounted);
                }
            }
            player.update(cx, |p, _| p.pause());
            cx.background_executor().timer(ms(250)).await;
            player.update(cx, |p, _| p.seek(ms(8000)));
            cx.background_executor().timer(ms(500)).await;
            let paused = player.read_with(cx, |p, _| p.stats());
            if check {
                assert_eq!(paused.frames_presented, end.frames_presented);
            }
            // Expose a strip tall enough to include the picture below its top bar.
            view.update(cx, |v, cx| {
                v.top = 498.;
                cx.notify();
            });
            cx.background_executor().timer(ms(500)).await;
            let partial = player.read_with(cx, |p, _| {
                assert_eq!(p.state(), &PlaybackState::Paused);
                assert!(p.position().abs_diff(ms(8000)) < ms(250));
                p.stats()
            });
            if check {
                assert_eq!(partial.frames_presented, paused.frames_presented + 1);
                assert_eq!(partial.frames_unmounted, paused.frames_unmounted);
                assert_eq!(partial.frames_dropped, paused.frames_dropped);
            }
            view.update(cx, |v, cx| {
                v.top = 0.;
                cx.notify();
            });
            player.update(cx, |p, _| p.play());
            cx.background_executor().timer(ms(1000)).await;
            let (resumed, _, _) = view.read_with(cx, snapshot);
            assert!(resumed.frames_presented > partial.frames_presented);
            // Leave just the transport on screen while the clock advances.
            view.update(cx, |v, cx| {
                v.top = -460.;
                cx.notify();
            });
            cx.background_executor().timer(ms(250)).await;
            let (bar_start, _, first_render) = view.read_with(cx, snapshot);
            cx.background_executor().timer(ms(1000)).await;
            let (bar_end, _, last_render) = view.read_with(cx, snapshot);
            if check {
                assert_eq!(bar_start.frames_presented, bar_end.frames_presented);
                assert!(last_render > first_render, "visible timeline stopped");
            }
            println!(
                "{}",
                json!({
                    "backend": player.read_with(cx, |p, _| p.backend_name()),
                    "presenter": player.read_with(cx, |p, _| p.presenter()),
                    "seconds": seconds, "cpu_percent": used * 100. / seconds,
                    "rss_mib": rss as f64 / 1048576.,
                    "media_seconds": (finish - position).as_secs_f64(),
                    "renders": last - renders,
                    "presented": end.frames_presented - start.frames_presented,
                    "dropped": end.frames_dropped - start.frames_dropped,
                    "unmounted": end.frames_unmounted - start.frames_unmounted,
                    "drops_on_return": partial.frames_dropped - paused.frames_dropped,
                    "paused_redraws": partial.frames_presented - paused.frames_presented,
                    "transport_renders": last_render - first_render,
                    "resumed": resumed.frames_presented - partial.frames_presented,
                })
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
