//! Play a local file to completion with no window, video output or polling.
//! cargo run -p gpui-av-platform --example listen -- song.wav
use gpui::{App, AppContext};
use gpui_av::{PlaybackState, PlayerEvent, Source, VideoPlayer};
use std::{cell::Cell, process::ExitCode, rc::Rc};

fn main() -> ExitCode {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("usage: listen <file>");
        return ExitCode::from(2);
    };
    let finished = Rc::new(Cell::new(false));
    let success = finished.clone();
    gpui_platform::headless().run(move |cx: &mut App| {
        gpui_av_platform::init(cx);
        let source = Source::file(path).audio_only();
        let player = cx.new(|cx| VideoPlayer::new(source, cx));

        // With no view to own the player, keep it alive until a terminal event.
        let mut owner = Some(player.clone());
        cx.subscribe(&player, move |player, event, cx| {
            match event {
                PlayerEvent::StateChanged(PlaybackState::Ended) => success.set(true),
                PlayerEvent::StateChanged(PlaybackState::Failed(error)) => {
                    eprintln!("Playback failed: {error}");
                }
                _ => return,
            }
            player.update(cx, |player, cx| player.close(cx));
            drop(owner.take());
            cx.quit();
        })
        .detach();
        player.update(cx, |player, _| player.play());
    });
    if finished.get() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
