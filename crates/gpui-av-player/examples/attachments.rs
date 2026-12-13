//! A single active player in a list of downloaded files.
//! cargo run -p gpui-av-player --example attachments -- movie.mp4 --audio voice.wav
use std::path::PathBuf;

use gpui::{
    App, Bounds, Context, Focusable, Role, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, rgb, size,
};
use gpui_av_player::{AttachmentPlayer, Source};

struct File {
    name: String,
    source: Source,
}

struct Attachments {
    files: Vec<File>,
    playback: AttachmentPlayer<usize>,
}

impl Render for Attachments {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .id("attachments")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(0x0d1219))
            .text_color(rgb(0xf2f4f8))
            .p_6()
            .child(div().text_xl().mb_4().child("Attachments"));
        for (id, file) in self.files.iter().enumerate() {
            let player = self.playback.view_for(&id);
            let active = player.is_some();
            let voice = file.source.is_audio_only();
            let action = if active { "Close" } else { "Play" };
            let row = div()
                .mb_3()
                .overflow_hidden()
                .rounded_lg()
                .bg(rgb(0x171c23))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .p_4()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_xs().text_color(rgb(0x9daec2)).child(if voice {
                                    "AUDIO"
                                } else {
                                    "VIDEO"
                                }))
                                .child(div().truncate().child(file.name.clone())),
                        )
                        .child(
                            div()
                                .id(("play", id))
                                .role(Role::Button)
                                .aria_label(format!("{action} {}", file.name))
                                .text_sm()
                                .rounded_md()
                                .px_4()
                                .py_2()
                                .bg(rgb(if active { 0x343b45 } else { 0x80e8cf }))
                                .text_color(rgb(if active { 0xf2f4f8 } else { 0x112722 }))
                                .cursor_pointer()
                                .child(action)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if this.playback.view_for(&id).is_some() {
                                        this.playback.close(cx);
                                    } else {
                                        this.playback.open(id, this.files[id].source.clone(), cx);
                                        if let Some(view) = this.playback.view_for(&id) {
                                            window.focus(&view.focus_handle(cx), cx);
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .children(
                    player.map(|view| div().w_full().when(!voice, |d| d.h(px(420.))).child(view)),
                );
            list = list.child(row);
        }
        list
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        let audio = arg == "--audio";
        let path = PathBuf::from(if audio {
            args.next().expect("pass a path after --audio")
        } else {
            arg
        });
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let source = Source::file(path);
        files.push(File {
            name,
            source: if audio { source.audio_only() } else { source },
        });
    }
    assert!(
        !files.is_empty(),
        "pass a video path or --audio followed by an audio path"
    );
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(720.), px(700.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            move |_, cx| {
                cx.new(|_| Attachments {
                    files,
                    playback: AttachmentPlayer::default(),
                })
            },
        );
        cx.spawn(async move |_| {
            opened.await.expect("open attachments window");
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
}
