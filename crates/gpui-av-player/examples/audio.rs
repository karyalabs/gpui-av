//! A compact audio player. Movies play their soundtrack only.
use gpui::{App, AppContext, Bounds, Focusable, WindowBounds, WindowOptions, px, size};
use gpui_av_player::{PlayerView, Source};

fn main() {
    let target = std::env::args().nth(1).expect("pass a file or URL");
    let source = if target.starts_with("https://") || target.starts_with("http://") {
        Source::url(target)
    } else {
        Source::file(target)
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(600.), px(100.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let view = PlayerView::audio(source, cx);
                    view.player().update(cx, |player, _| player.play());
                    window.focus(&view.focus_handle(cx), cx);
                    view
                })
            },
        );
        cx.spawn(async move |_| {
            opened.await.expect("open audio window");
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
}
