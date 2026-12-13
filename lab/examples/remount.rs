//! Real window regression probe. Use a movie longer than ten seconds.
use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowOptions, div,
};
use gpui_av::{PlaybackState, Source, VideoPlayer, video};
use std::time::Duration;

struct View {
    player: Entity<VideoPlayer>,
    visible: bool,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .children(self.visible.then(|| video(&self.player).size_full()))
    }
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass a file");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let window = cx.open_window(WindowOptions::default(), move |_, cx| {
            let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
            player.update(cx, |p, cx| {
                p.set_muted(true, cx);
                p.play();
            });
            cx.new(|cx| {
                cx.observe(&player, |_, _, cx| cx.notify()).detach();
                View {
                    player,
                    visible: true,
                }
            })
        });
        cx.spawn(async move |cx| {
            let window = window.await.expect("open window");
            let view = cx.update(|cx| window.entity(cx)).unwrap();
            let player = view.read_with(cx, |v, _| v.player.clone());
            let snapshot = |p: &VideoPlayer, _: &App| (p.stats().frames_presented, p.position());
            let ms = Duration::from_millis;
            cx.background_executor().timer(ms(2500)).await;
            assert!(player.read_with(cx, snapshot).0 > 0);
            view.update(cx, |v, cx| {
                v.visible = false;
                cx.notify();
            });
            cx.background_executor().timer(ms(250)).await;
            let (frames, position) = player.read_with(cx, snapshot);
            cx.background_executor().timer(ms(1000)).await;
            let (hidden, end) = player.read_with(cx, snapshot);
            assert_eq!(frames, hidden);
            assert!(end > position + ms(850));
            player.update(cx, |p, _| p.pause());
            cx.background_executor().timer(ms(250)).await;
            player.update(cx, |p, _| p.seek(ms(8000)));
            cx.background_executor().timer(ms(500)).await;
            assert_eq!(player.read_with(cx, snapshot).0, hidden);
            view.update(cx, |v, cx| {
                v.visible = true;
                cx.notify();
            });
            cx.background_executor().timer(ms(500)).await;
            player.read_with(cx, |p, _| {
                assert_eq!(p.state(), &PlaybackState::Paused);
                assert!(p.position().abs_diff(ms(8000)) < ms(250));
                assert_eq!(p.stats().frames_presented, hidden + 1);
            });
            player.update(cx, |p, _| p.play());
            cx.background_executor().timer(ms(1000)).await;
            assert!(player.read_with(cx, snapshot).0 > hidden + 1);
            println!("Paused remount and resume passed");
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
