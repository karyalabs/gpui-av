//! Measure GPUI with no player. Run as an example in the lab.
use cpu_time::ProcessTime;
use gpui::{
    AppContext, Bounds, Context, IntoElement, Render, Window, WindowBounds, WindowOptions, div, px,
    size,
};
use std::time::{Duration, Instant};

fn switches() -> u64 {
    std::fs::read_to_string("/proc/thread-self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

struct Empty(u64);

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0 += 1;
        div()
    }
}

fn main() {
    gpui_platform::application().run(|cx| {
        let window = std::env::args().any(|arg| arg == "--window").then(|| {
            let bounds = Bounds::centered(None, size(px(800.), px(530.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    inactive_frame_interval: None,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| Empty(0)),
            )
        });
        cx.spawn(async move |cx| {
            let window = match window {
                Some(task) => Some(task.await.unwrap()),
                None => None,
            };
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let count =
                |cx: &gpui::AsyncApp| window.map_or(0, |w| w.read_with(cx, |v, _| v.0).unwrap());
            let initial = count(cx);
            let start = switches();
            let cpu = ProcessTime::now();
            let wall = Instant::now();
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let percent = 100. * cpu.elapsed().as_secs_f64() / wall.elapsed().as_secs_f64();
            let delta = switches() - start;
            println!(
                "{} {} {} {:.4}",
                window.is_some(),
                count(cx) - initial,
                delta,
                percent
            );
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
