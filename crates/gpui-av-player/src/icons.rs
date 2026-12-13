//! Original monochrome controls. Embed paths so host applications need
//! neither a font nor an asset provider. GPUI caches rasterized masks.
use gpui::{
    App, Context, Div, Render, SharedString, Stateful, Window, div, prelude::*, px, rgb, svg,
};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Play,
    Pause,
    Replay,
    Back,
    Forward,
    Muted,
    Sound,
    Repeat,
    Captions,
    Audio,
    Expand,
    Collapse,
}

impl Icon {
    fn bytes(self) -> &'static [u8] {
        macro_rules! glyph {
            ($shapes:literal) => {
                concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="black" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round">"#,
                    $shapes,
                    "</svg>"
                ).as_bytes()
            }
        }
        match self {
            Self::Play => glyph!(
                r#"<path fill="black" d="M7 4.7Q7 3.3 8.3 4L20 11.2Q21 12 20 12.8L8.3 20Q7 20.7 7 19.3Z"/>"#
            ),
            Self::Pause => glyph!(
                r#"<path fill="black" stroke-width="2.5" d="M6.5 5h2.7v14H6.5zM14.8 5h2.7v14h-2.7z"/>"#
            ),
            Self::Replay => glyph!(r#"<path d="M5 9A8 8 0 1 1 4.5 15M5 4v5h5"/>"#),
            Self::Back => glyph!(
                r#"<path d="M9 2 5 6l4 4M5 6h8a8 8 0 1 1-7.7 10"/><path stroke-width="1.5" d="M15 10.6h-4l-.4 3.1h2.2a2 2 0 1 1 0 4h-2.2"/>"#
            ),
            Self::Forward => glyph!(
                r#"<path d="m15 2 4 4-4 4m4-4h-8a8 8 0 1 0 7.7 10"/><path stroke-width="1.5" d="M13 10.6H9l-.4 3.1h2.2a2 2 0 1 1 0 4H8.6"/>"#
            ),
            Self::Muted => glyph!(r#"<path d="M3 9h4l5-4v14l-5-4H3zM16 9l6 6m0-6-6 6"/>"#),
            Self::Sound => {
                glyph!(r#"<path d="M3 9h4l5-4v14l-5-4H3zM16 9q2.5 3 0 6m3-9q5 6 0 12"/>"#)
            }
            Self::Repeat => glyph!(
                r#"<path d="m15 2 4 4-4 4m4-4H8q-5 0-5 5v2m6 9-4-4 4-4m-4 4h11q5 0 5-5v-2"/>"#
            ),
            Self::Captions => glyph!(
                r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M10 9H8q-2 0-2 3t2 3h2m8-6h-2q-2 0-2 3t2 3h2"/>"#
            ),
            Self::Audio => glyph!(r#"<path d="M3 10v4m4-8v12m5-15v18m5-13v8m4-6v4"/>"#),
            Self::Expand => glyph!(r#"<path d="M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5"/>"#),
            Self::Collapse => glyph!(r#"<path d="M4 9h5V4m6 0v5h5m0 6h-5v5m-6 0v-5H4"/>"#),
        }
    }
}

pub(super) struct Hint(pub(super) SharedString);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x232529))
            .rounded_md()
            .px_2()
            .py_1()
            .text_xs()
            .text_color(rgb(0xffffff))
            .child(self.0.clone())
    }
}

pub(super) fn control(
    id: &'static str,
    name: impl Into<SharedString>,
    icon: Icon,
    active: bool,
) -> Stateful<Div> {
    let name = name.into();
    let primary = matches!(icon, Icon::Play | Icon::Pause | Icon::Replay);
    let tint = if primary {
        0x121214
    } else if active {
        0xffb362
    } else {
        0xf2f2f4
    };
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(name.clone())
        .when(
            matches!(
                icon,
                Icon::Repeat | Icon::Muted | Icon::Sound | Icon::Captions
            ),
            |b| {
                b.aria_toggled(if active {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
            },
        )
        .tooltip(move |_, cx: &mut App| cx.new(|_| Hint(name.clone())).into())
        .size(px(if primary { 36. } else { 30. }))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .when(primary, |d| d.bg(rgb(0xfff6e9)))
        .hover(move |d| d.bg(rgb(if primary { 0xffb362 } else { 0x303138 })))
        .child(
            svg()
                .data(icon.bytes())
                .size(px(if primary { 17. } else { 20. }))
                .text_color(rgb(tint)),
        )
}
