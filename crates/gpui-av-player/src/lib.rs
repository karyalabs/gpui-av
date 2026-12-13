//! Embeddable video and audio controls. Keep the view in your host.
//!
//! ```no_run
//! # use gpui::{App, AppContext, Entity};
//! use gpui_av_player::{PlayerView, Source, audio_player};
//! # fn create(cx: &mut App, source: Source) -> Entity<PlayerView> {
//! cx.new(|cx| PlayerView::from_source(source, cx))
//! # }
//! # fn listen(cx: &mut App, source: Source) -> Entity<gpui_av_player::VideoPlayer> {
//! // No window or element required.
//! let player = audio_player(source, cx);
//! player.update(cx, |p, _| p.play());
//! player
//! # }
//! ```

#![forbid(unsafe_code)]

mod attachments;
pub use attachments::AttachmentPlayer;

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    AccessibleAction, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, Stateful, Task,
    Window, div, prelude::*, px, relative, rgb,
};
pub use gpui_av::{PlaybackState, Source, VideoPlayer};
use gpui_av::{TrackKind, captions, video};

/// Open media using the host's configured backend or the platform defaults.
/// Keep the returned entity alive and call play when ready.
pub fn media_player(source: Source, cx: &mut App) -> Entity<VideoPlayer> {
    let backend =
        gpui_av::default_backend(cx).unwrap_or_else(|| Rc::new(gpui_av_platform::backend()));
    cx.new(|cx| VideoPlayer::with_backend(source, backend, cx))
}

/// Open an audio session without creating any view or video element.
/// The shared transport supports seek, volume, mute, looping and observation.
pub fn audio_player(source: Source, cx: &mut App) -> Entity<VideoPlayer> {
    media_player(source.audio_only(), cx)
}

/// A player that fills its parent and keeps controls below the picture.
///
/// Click the picture or press Space to toggle playback. While focused,
/// Left/Right seek five seconds, Up/Down change volume, M toggles mute,
/// L toggles looping and Home returns to the start.
pub struct PlayerView {
    player: Entity<VideoPlayer>,
    focus: FocusHandle,
    timeline: Rc<Cell<Bounds<Pixels>>>,
    preview: Option<Duration>,
    volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    adjusting_volume: bool,
    audio_only: bool,
    fullscreen: bool,
    overlay: bool,
    ticker: Option<Task<()>>,
}

impl Focusable for PlayerView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[derive(Clone, Copy)]
enum Command {
    Toggle,
    SeekBy(i32),
    Start,
    Volume(f32),
    Mute,
    Loop,
    Next(TrackKind),
}

impl PlayerView {
    /// Open an attachment with controls. Store this view once per active attachment.
    pub fn from_source(source: Source, cx: &mut Context<Self>) -> Self {
        Self::new(media_player(source, cx), cx)
    }

    /// A compact audio transport with no picture or captions.
    pub fn audio(source: Source, cx: &mut Context<Self>) -> Self {
        Self::from_source(source.audio_only(), cx)
    }

    /// Attach controls without changing the player's current settings.
    pub fn new(player: Entity<VideoPlayer>, cx: &mut Context<Self>) -> Self {
        cx.observe(&player, |this, _, cx| {
            this.update_ticker(cx);
            cx.notify();
        })
        .detach();
        let mut this = Self {
            audio_only: player.read(cx).is_audio_only(),
            player,
            focus: cx.focus_handle(),
            timeline: Default::default(),
            preview: None,
            volume_bounds: Default::default(),
            adjusting_volume: false,
            fullscreen: false,
            overlay: false,
            ticker: None,
        };
        this.update_ticker(cx);
        this
    }

    /// Offer a fullscreen button and F/Escape shortcuts for the entire
    /// window. Opt in only when the host wants the player to control it.
    pub fn with_window_fullscreen(mut self) -> Self {
        self.fullscreen = !self.audio_only;
        self
    }

    /// Permit a rectangular native child above GPUI on local X11.
    /// Use only when no GPUI content needs to cover the picture.
    pub fn with_native_overlay(mut self) -> Self {
        self.overlay = !self.audio_only;
        self
    }

    /// The underlying entity, for host commands and event subscriptions.
    pub fn player(&self) -> &Entity<VideoPlayer> {
        &self.player
    }

    fn update_ticker(&mut self, cx: &mut Context<Self>) {
        // In-scene video already repaints for each picture. Overlays
        // and audio need a clock only while playback advances. The
        // overlay preference takes effect at paint, after construction.
        let player = self.player.read(cx);
        let needed = player.state() == &PlaybackState::Playing
            && (self.audio_only
                || self.overlay
                || player.natural_size().is_none()
                || player.presenter() == "overlay");
        if !needed {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(250))
                        .await;
                    if this
                        .update(cx, |this, cx| {
                            let player = this.player.read(cx);
                            if this.audio_only
                                || player.natural_size().is_none()
                                || player.presenter() == "overlay"
                            {
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }

    fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| match command {
            Command::Toggle => match player.state() {
                PlaybackState::Playing | PlaybackState::Buffering => player.pause(),
                _ => player.play(),
            },
            Command::Start => player.seek(Duration::ZERO),
            Command::SeekBy(seconds) => {
                let Some(end) = player.duration() else { return };
                let delta = Duration::from_secs(seconds.unsigned_abs().into());
                let now = player.position();
                let target = if seconds < 0 {
                    now.saturating_sub(delta)
                } else {
                    now.saturating_add(delta)
                };
                player.seek(target.min(end));
            }
            Command::Volume(delta) => {
                player.set_volume(player.volume() + delta, cx);
                if player.muted() {
                    player.set_muted(false, cx);
                }
            }
            Command::Mute => player.set_muted(!player.muted(), cx),
            Command::Loop => player.set_looping(!player.looping(), cx),
            Command::Next(kind) => {
                let info = player.info();
                let mut tracks = info
                    .tracks
                    .iter()
                    .filter(|track| track.kind == kind)
                    .map(|t| t.index);
                let current = if kind == TrackKind::Audio {
                    info.audio_track
                } else {
                    info.text_track
                };
                let first = tracks.clone().next();
                let next = match current {
                    Some(i) => tracks.find(|index| *index > i),
                    None => first,
                };
                if kind == TrackKind::Audio {
                    if let Some(index) = next.or(first) {
                        player.select_audio_track(index);
                    }
                } else {
                    player.select_text_track(next);
                }
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.fullscreen && (key == "f" || (key == "escape" && window.is_fullscreen())) {
            if !event.is_held {
                window.toggle_fullscreen();
            }
            cx.stop_propagation();
            return;
        }
        let command = match key {
            "space" => Command::Toggle,
            "left" => Command::SeekBy(-5),
            "right" => Command::SeekBy(5),
            "home" => Command::Start,
            "up" => Command::Volume(0.05),
            "down" => Command::Volume(-0.05),
            "m" => Command::Mute,
            "l" => Command::Loop,
            _ => return,
        };
        cx.stop_propagation();
        if !event.is_held || matches!(command, Command::SeekBy(_) | Command::Volume(_)) {
            self.run(command, cx);
        }
    }

    fn target(&self, x: Pixels, cx: &App) -> Option<Duration> {
        let bounds = self.timeline.get();
        if bounds.size.width <= px(0.) {
            return None;
        }
        let fraction = ((x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        let duration = self.player.read(cx).duration()?;
        Some(if fraction == 1. {
            duration
        } else {
            duration.mul_f64(fraction.into())
        })
    }

    fn release(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.adjusting_volume {
            self.adjusting_volume = false;
            self.adjust_volume(event.position.x, cx);
        }
        if self.preview.take().is_some() {
            if let Some(position) = self.target(event.position.x, cx) {
                self.player.update(cx, |player, _| player.seek(position));
            }
            cx.notify();
        }
    }

    fn accessible_command(
        command: Command,
        cx: &Context<Self>,
    ) -> impl FnMut(Option<&gpui::accesskit::ActionData>, &mut Window, &mut App) + 'static {
        let view = cx.entity().downgrade();
        move |_, _, cx| {
            view.update(cx, |this, cx| this.run(command, cx)).ok();
        }
    }

    fn adjust_volume(&self, x: Pixels, cx: &mut Context<Self>) {
        let bounds = self.volume_bounds.get();
        if bounds.size.width > px(0.) {
            let volume = ((x - bounds.left()) / bounds.size.width).clamp(0., 1.);
            self.player.update(cx, |player, cx| {
                player.set_volume(volume, cx);
                if player.muted() {
                    player.set_muted(false, cx);
                }
            });
        }
    }

    fn volume(&self, cx: &Context<Self>) -> Stateful<Div> {
        let player = self.player.read(cx);
        let level = player.volume();
        let bounds = self.volume_bounds.clone();
        let color = rgb(if player.muted() { 0x798591 } else { 0xe5edf5 });
        div()
            .w(px(78.))
            .h(px(30.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_children_prepainted(move |children, _, _| bounds.set(children[0]))
            .id("volume")
            .role(Role::Slider)
            .aria_label("Volume")
            .aria_numeric_value(level.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .aria_numeric_value_step(0.05)
            .on_a11y_action(
                AccessibleAction::Increment,
                Self::accessible_command(Command::Volume(0.05), cx),
            )
            .on_a11y_action(
                AccessibleAction::Decrement,
                Self::accessible_command(Command::Volume(-0.05), cx),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.adjusting_volume = true;
                    this.adjust_volume(event.position.x, cx);
                }),
            )
            .child(
                div()
                    .w_full()
                    .relative()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(0x39404a))
                    .child(div().w(relative(level)).h_full().rounded_full().bg(color))
                    .child(
                        div()
                            .absolute()
                            .left(relative(level))
                            .top(px(-3.))
                            .ml(px(-5.))
                            .size(px(10.))
                            .rounded_full()
                            .bg(color),
                    ),
            )
    }

    fn button(
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        command: Command,
        selected: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = label.into();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .px_2()
            .h(px(30.))
            .rounded_md()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(selected, |button| {
                button.bg(rgb(0x244440)).text_color(rgb(0x89edd7))
            })
            .hover(move |style| {
                style.bg(rgb(if matches!(command, Command::Toggle) {
                    0xabf5e4
                } else {
                    0x343b45
                }))
            })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.run(command, cx)))
    }

    fn timeline(&self, cx: &Context<Self>) -> Div {
        let player = self.player.read(cx);
        let position = self.preview.unwrap_or_else(|| player.position());
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(26.))
            .text_xs()
            .text_color(rgb(0xc2cbd5))
            .child(
                div()
                    .flex_none()
                    .w(px(
                        if player.duration().is_some_and(|d| d.as_secs() >= 3600) {
                            60.
                        } else {
                            36.
                        },
                    ))
                    .child(clock(position)),
            );
        let Some(duration) = player.duration().filter(|d| !d.is_zero()) else {
            return row;
        };
        let fraction = |time: Duration| time.min(duration).div_duration_f32(duration);
        let progress = fraction(position);
        let bounds = self.timeline.clone();
        let color = if self.preview.is_some() {
            rgb(0xffcd82)
        } else {
            rgb(0x80e8cf)
        };
        let rail = div()
            .relative()
            .w_full()
            .h(px(5.))
            .rounded_full()
            .bg(rgb(0x39404a))
            .children(player.buffered().into_iter().filter_map(|range| {
                let start = fraction(range.start);
                let width = fraction(range.end) - start;
                (width > 0.).then(|| {
                    div()
                        .absolute()
                        .left(relative(start))
                        .w(relative(width))
                        .h_full()
                        .rounded_full()
                        .bg(rgb(0x626d7a))
                })
            }))
            .child(
                div()
                    .absolute()
                    .h_full()
                    .w(relative(progress))
                    .rounded_full()
                    .bg(color),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(progress))
                    .ml(px(-6.))
                    .top(px(-3.5))
                    .size(px(12.))
                    .rounded_full()
                    .bg(color),
            );
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .on_children_prepainted(move |children, _, _| bounds.set(children[0]))
                .id("timeline")
                .role(Role::Slider)
                .aria_label("Playback position")
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(duration.as_secs_f64())
                .aria_numeric_value(position.as_secs_f64())
                .aria_value(clock(position))
                .aria_numeric_value_step(5.)
                .on_a11y_action(
                    AccessibleAction::Increment,
                    Self::accessible_command(Command::SeekBy(5), cx),
                )
                .on_a11y_action(
                    AccessibleAction::Decrement,
                    Self::accessible_command(Command::SeekBy(-5), cx),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.preview = this.target(event.position.x, cx);
                        cx.notify();
                    }),
                )
                .child(rail),
        )
        .child(clock(duration))
    }

    fn controls(&self, window: &Window, cx: &Context<Self>) -> Div {
        let player = self.player.read(cx);
        let playing = matches!(
            player.state(),
            PlaybackState::Playing | PlaybackState::Buffering
        );
        let action = match player.state() {
            PlaybackState::Ended => "Replay",
            _ if playing => "Pause",
            _ => "Play",
        };
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                Self::button("play", action, Command::Toggle, false, cx)
                    .w(px(68.))
                    .bg(rgb(0x80e8cf))
                    .text_color(rgb(0x112722)),
            )
            .when(player.duration().is_some_and(|d| !d.is_zero()), |row| {
                row.child(
                    Self::button("back", "−5 s", Command::SeekBy(-5), false, cx)
                        .aria_label("Back five seconds"),
                )
                .child(
                    Self::button("forward", "+5 s", Command::SeekBy(5), false, cx)
                        .aria_label("Forward five seconds"),
                )
            })
            .child(Self::button(
                "mute",
                if player.muted() { "Unmute" } else { "Mute" },
                Command::Mute,
                player.muted(),
                cx,
            ))
            .child(self.volume(cx))
            .child(
                div()
                    .text_xs()
                    .text_center()
                    .text_color(rgb(0xc2cbd5))
                    .w(px(42.))
                    .child(format!("{:.0}%", player.volume() * 100.)),
            )
            .child(div().flex_1());
        let info = player.info();
        for (kind, name, current) in [
            (TrackKind::Audio, "Audio", info.audio_track),
            (TrackKind::Text, "CC", info.text_track),
        ] {
            if self.audio_only && kind == TrackKind::Text {
                continue;
            }
            let tracks = info.tracks.iter().filter(|track| track.kind == kind);
            if tracks.clone().count() <= usize::from(kind == TrackKind::Audio) {
                continue;
            }
            let selected = tracks
                .into_iter()
                .find(|track| Some(track.index) == current);
            let value = selected
                .map(|track| {
                    track
                        .language
                        .clone()
                        .unwrap_or_else(|| (track.index + 1).to_string())
                })
                .unwrap_or_else(|| {
                    if kind == TrackKind::Audio {
                        "auto"
                    } else {
                        "off"
                    }
                    .into()
                });
            row = row.child(Self::button(
                name,
                format!("{name} {value}"),
                Command::Next(kind),
                kind == TrackKind::Text && selected.is_some(),
                cx,
            ));
        }
        row.child(Self::button(
            "loop",
            "Loop",
            Command::Loop,
            player.looping(),
            cx,
        ))
        .when(self.fullscreen, |row| {
            row.child(
                div()
                    .id("fullscreen")
                    .role(Role::Button)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x343b45)))
                    .child(if window.is_fullscreen() {
                        "Exit full screen"
                    } else {
                        "Full screen"
                    })
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
        })
    }
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.overlay && self.ticker.is_none() {
            self.update_ticker(cx);
        }
        let player = self.player.read(cx);
        let status = match player.state() {
            PlaybackState::Failed(error) => {
                Some(format!("Cannot play this media ({:?})", error.kind()))
            }
            PlaybackState::Loading => Some("Loading…".into()),
            PlaybackState::Buffering => Some("Buffering…".into()),
            _ if !self.audio_only
                && player.info().has_audio == Some(true)
                && !player.info().has_video =>
            {
                Some("Audio".into())
            }
            _ => None,
        };
        let picture = (!self.audio_only).then(|| {
            div()
                .id("picture")
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    video(&self.player)
                        .letterbox_color(rgb(0x090b0e))
                        .prefer_native_overlay(self.overlay)
                        .size_full(),
                )
                .child(captions(&self.player))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.run(Command::Toggle, cx)))
        });
        let bar = div()
            .bg(rgb(0x171c23))
            .flex()
            .flex_col()
            .flex_none()
            .px_4()
            .pt_1()
            .pb_3()
            .gap_1()
            .children(status.map(|s| div().pt_1().text_color(rgb(0xc2cbd5)).child(s)))
            .child(self.timeline(cx))
            .child(self.controls(window, cx));
        div()
            .id("player")
            .w_full()
            .when(!self.audio_only, |root| root.h_full())
            .flex()
            .flex_col()
            .overflow_hidden()
            .text_sm()
            .text_color(rgb(0xf2f4f8))
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.adjusting_volume {
                    if event.dragging() {
                        this.adjust_volume(event.position.x, cx);
                    } else {
                        this.adjusting_volume = false;
                    }
                }
                if this.preview.is_some() {
                    this.preview = if event.dragging() {
                        this.target(event.position.x, cx)
                    } else {
                        None
                    };
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .children(picture)
            .child(bar)
    }
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests;
