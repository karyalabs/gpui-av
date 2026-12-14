//! A standalone window for the same PlayerView you can embed in a parent.
use gpui::{App, AppContext, Bounds, Focusable, WindowBounds, WindowOptions, px, size};
use gpui_av::{Source, VideoPlayer};
use gpui_av_player::PlayerView;

fn main() {
    let target = std::env::args().nth(1).expect("pass a file or URL");
    let overlay = std::env::args().skip(2).any(|arg| arg == "--overlay");
    let source = if target.starts_with("https://") || target.starts_with("http://") {
        Source::url(target)
    } else {
        Source::file(target)
    };
    let source = if std::env::args().skip(2).any(|arg| arg == "--low-memory") {
        source.prefer_low_memory()
    } else {
        source
    };
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let bounds = Bounds::centered(None, size(px(800.), px(530.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            move |window, cx| {
                let player = cx.new(|cx| VideoPlayer::new(source, cx));
                player.update(cx, |player, _| player.play());
                cx.new(|cx| {
                    let view = PlayerView::new(player, cx).with_window_fullscreen();
                    let view = if overlay {
                        view.with_native_overlay()
                    } else {
                        view
                    };
                    window.focus(&view.focus_handle(cx), cx);
                    view
                })
            },
        );
        cx.spawn(async move |_| {
            opened.await.expect("open player window");
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
}
