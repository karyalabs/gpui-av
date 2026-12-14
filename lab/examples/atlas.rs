//! Isolate GPUI's text and SVG allocations before starting a decoder.
//! Pass --icons-first to reverse the order, --hold to capture each stage.
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use serde_json::json;
use std::time::Duration;

#[path = "../../crates/gpui-av-player/src/icons.rs"]
mod icons;
#[path = "support/memory.rs"]
mod memory;

#[derive(Default)]
struct Panel {
    text: bool,
    icons: bool,
    stress: bool,
    paints: usize,
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use icons::Icon::*;
        self.paints += 1;
        let mut panel = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x131417))
            .text_color(rgb(0xd4d5da))
            .text_xs()
            .p_3()
            .gap_2();
        if self.text {
            panel = panel.child("0:00      −1:23:45      6:07      −8:09      Loading…");
        }
        if self.icons {
            let mut row = div().flex().items_center().gap_1();
            for (id, icon) in [
                ("back", Back),
                ("play", Play),
                ("pause", Pause),
                ("replay", Replay),
                ("forward", Forward),
                ("mute", Muted),
                ("sound", Sound),
                ("loop", Repeat),
                ("cc", Captions),
                ("audio", Audio),
                ("expand", Expand),
                ("collapse", Collapse),
            ] {
                row = row.child(icons::control(id, id, icon, id == "loop"));
            }
            panel = panel.child(row);
        }
        if self.stress {
            // Fill additional atlas pages while the original glyphs stay on screen.
            for n in 0..12 {
                panel = panel.child(
                    div()
                        .text_size(px(13. + n as f32))
                        .child("ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789"),
                );
            }
        }
        panel
    }
}

fn main() {
    let icons_first = std::env::args_os().any(|arg| arg == "--icons-first");
    let hold = std::env::args_os().any(|arg| arg == "--hold");
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(800.), px(530.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                inactive_frame_interval: None,
                ..WindowOptions::default()
            },
            |_, cx| cx.new(|_| Panel::default()),
        );
        cx.spawn(async move |cx| {
            let window = window.await.unwrap();
            let view = cx.update(|cx| window.entity(cx)).unwrap();
            let first = if icons_first { "icons" } else { "text" };
            for stage in ["blank", first, "both", "stress"] {
                let before = view.update(cx, |p, cx| {
                    p.icons = matches!(stage, "icons" | "both" | "stress");
                    p.text = matches!(stage, "text" | "both" | "stress");
                    p.stress = stage == "stress";
                    cx.notify();
                    p.paints
                });
                cx.background_executor()
                    .timer(Duration::from_millis(750))
                    .await;
                assert!(view.read_with(cx, |p, _| p.paints) > before);
                println!("{}", json!({"stage":stage,"memory":memory::snapshot()}));
                if hold {
                    cx.background_executor()
                        .timer(Duration::from_millis(1000))
                        .await;
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
