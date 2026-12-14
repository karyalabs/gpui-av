use std::any::Any;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{App, Context, EntityId, EventEmitter, SharedString, Size, Task, Window};

use crate::backend::{
    Backend, BackendEvent, EventSink, Placement, Session, Stats, default_backend,
};
use crate::{Error, ErrorKind, MediaInfo, Source, Subtitles, TrackKind};

/// Where a player is in the life of its media.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackState {
    /// The source is being opened; nothing can be shown yet.
    Loading,
    /// The media is loaded and has not been started.
    Ready,
    /// Playing.
    Playing,
    /// Paused by the app.
    Paused,
    /// Playback is wanted but stalled, waiting for data.
    Buffering,
    /// Played to the end (never reached while looping).
    Ended,
    /// The session was explicitly released. Open a new player to play again.
    Closed,
    /// Playback failed and will not continue.
    Failed(Error),
}

/// What a [`VideoPlayer`] emits. Subscribe with `cx.subscribe(&player, ..)`.
///
/// ```no_run
/// # use gpui::{App, AppContext, Entity};
/// # use gpui_av::{PlaybackState, PlayerEvent, VideoPlayer};
/// # fn example(player: &Entity<VideoPlayer>, cx: &mut App) {
/// cx.subscribe(player, |_player, event: &PlayerEvent, _cx| match event {
///     PlayerEvent::StateChanged(PlaybackState::Ended) => println!("done"),
///     PlayerEvent::StateChanged(PlaybackState::Failed(error)) => {
///         eprintln!("cannot play: {error}")
///     }
///     _ => {}
/// })
/// .detach();
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PlayerEvent {
    /// [`VideoPlayer::state`] changed to this.
    StateChanged(PlaybackState),
    /// [`VideoPlayer::info`] changed (duration, size and so on).
    InfoChanged,
    /// A seek finished at this position.
    Seeked(Duration),
}

/// A piece of media and its playback, as a GPUI entity.
///
/// Create one with `cx.new(|cx| VideoPlayer::new(source, cx))`, draw it with
/// [`video()`](crate::video), and control it with the methods here. The
/// entity notifies its observers whenever its state or media info changes.
///
/// ```no_run
/// # use std::time::Duration;
/// # use gpui::{App, AppContext};
/// # use gpui_av::{PlaybackState, Source, VideoPlayer};
/// # fn example(cx: &mut App) {
/// let player = cx.new(|cx| VideoPlayer::new(Source::file("film.mkv"), cx));
/// player.update(cx, |player, cx| {
///     player.set_muted(true, cx);
///     player.play();
///     player.seek(Duration::from_secs(90));
/// });
/// // Later, from a view that observes the player:
/// let player = player.read(cx);
/// if let PlaybackState::Playing = player.state() {
///     let shown = (player.position(), player.info().duration);
/// }
/// # }
/// ```
pub struct VideoPlayer {
    audio_only: bool,
    backend_name: &'static str,
    presenter: &'static str,
    /// The session's last stats, kept after a failure or explicit close.
    final_stats: Stats,
    session: Option<Box<dyn Session>>,
    state: PlaybackState,
    info: MediaInfo,
    volume: f32,
    muted: bool,
    looping: bool,
    /// The sidecar subtitles set with `set_subtitles`.
    subtitles: Option<Subtitles>,
    // The element owns the strong reference for exactly as long as it
    // shows a picture. A frame must not wake a hidden player or its controls.
    views: Vec<Weak<EntityId>>,
    events: Option<Task<()>>,
}

impl VideoPlayer {
    /// True if the host requested audio only, including during loading or failure.
    pub fn is_audio_only(&self) -> bool {
        self.audio_only
    }

    /// Opens `source` with the default backend (see
    /// [`set_default_backend`](crate::set_default_backend)). With no default
    /// set, the player fails at once, as described on
    /// [`with_backend`](Self::with_backend).
    pub fn new(source: Source, cx: &mut Context<Self>) -> Self {
        match default_backend(cx) {
            Some(backend) => Self::with_backend(source, backend, cx),
            None => Self::failed(
                source.is_audio_only(),
                "none",
                "none",
                Error::new(
                    ErrorKind::NoBackend,
                    "no gpui-av backend is set; call gpui_av::set_default_backend at startup",
                ),
                cx,
            ),
        }
    }

    /// Opens `source` with a backend of the app's choice.
    ///
    /// When the backend refuses the source outright, the player starts in
    /// [`PlaybackState::Failed`], and a [`PlayerEvent::StateChanged`] with
    /// that failure follows once the code that created the player has had
    /// the chance to subscribe. So a failure is reported the same way
    /// whether it is found at once or later.
    pub fn with_backend(source: Source, backend: Rc<dyn Backend>, cx: &mut Context<Self>) -> Self {
        let (name, presenter) = (backend.name(), backend.presenter());
        let audio_only = source.is_audio_only();
        if !source.valid_headers() {
            return Self::failed(
                audio_only,
                name,
                presenter,
                Error::new(ErrorKind::Unsupported, "invalid HTTP request header"),
                cx,
            );
        }
        let (sink, events) = EventSink::channel();
        let session = match backend.open(source, sink, cx) {
            Ok(session) => session,
            Err(error) => return Self::failed(audio_only, name, presenter, error, cx),
        };
        let pump = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let alive = this.update(cx, |this, cx| this.handle_event(event, cx));
                if alive.is_err() {
                    break;
                }
            }
        });
        Self {
            audio_only,
            backend_name: name,
            presenter,
            final_stats: Stats::default(),
            session: Some(session),
            state: PlaybackState::Loading,
            info: MediaInfo::default(),
            volume: 1.0,
            muted: false,
            looping: false,
            subtitles: None,
            views: Vec::new(),
            events: Some(pump),
        }
    }

    fn failed(
        audio_only: bool,
        backend_name: &'static str,
        presenter: &'static str,
        error: Error,
        cx: &mut Context<Self>,
    ) -> Self {
        // Nobody can have subscribed yet, so the event waits for the code
        // that is creating the player to finish.
        let announce = cx.spawn(async move |this, cx| {
            this.update(cx, |this, cx| {
                cx.emit(PlayerEvent::StateChanged(this.state.clone()));
                cx.notify();
            })
            .ok();
        });
        Self {
            audio_only,
            backend_name,
            presenter,
            final_stats: Stats::default(),
            session: None,
            state: PlaybackState::Failed(error),
            info: MediaInfo::default(),
            volume: 1.0,
            muted: false,
            looping: false,
            subtitles: None,
            views: Vec::new(),
            events: Some(announce),
        }
    }

    fn handle_event(&mut self, event: BackendEvent, cx: &mut Context<Self>) {
        // Ignore any queued callbacks from a terminal session.
        if matches!(self.state, PlaybackState::Failed(_) | PlaybackState::Closed) {
            return;
        }
        match event {
            BackendEvent::FrameReady => {
                if self
                    .session
                    .as_mut()
                    .is_some_and(|session| session.present_frame())
                {
                    return;
                }
                for view in self.views.iter().filter_map(Weak::upgrade) {
                    App::notify(cx, *view);
                }
            }
            BackendEvent::Info(info) => {
                if self.info != info {
                    self.info = info;
                    cx.emit(PlayerEvent::InfoChanged);
                    cx.notify();
                }
            }
            BackendEvent::State(state) => {
                if self.state != state {
                    if state == PlaybackState::Closed {
                        self.subtitles = None;
                        // A bare video element may have no player observer.
                        // Repaint its owner to release the mounted frame.
                        for view in self.views.drain(..).filter_map(|v| v.upgrade()) {
                            App::notify(cx, *view);
                        }
                    }
                    if matches!(state, PlaybackState::Failed(_) | PlaybackState::Closed) {
                        // Nothing more can play; stop the backend's work,
                        // keeping what it counted and who it was.
                        if let Some(session) = self.session.take() {
                            self.final_stats = session.stats();
                            self.backend_name = session.backend_name().unwrap_or(self.backend_name);
                            self.presenter = session.presenter().unwrap_or(self.presenter);
                        }
                    }
                    self.state = state.clone();
                    cx.emit(PlayerEvent::StateChanged(state));
                    cx.notify();
                }
            }
            BackendEvent::Seeked(position) => {
                cx.emit(PlayerEvent::Seeked(position));
                cx.notify();
            }
        }
    }

    /// Release the session even if the host still holds the player entity.
    ///
    /// This is permanent for all handles. Use [`Self::pause`] to resume later.
    /// Closing preserves media metadata and final statistics, clears sidecar
    /// captions and emits [`PlaybackState::Closed`] once. Failed players retain
    /// their error. Dropping the last handle still releases a player normally.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.events = None;
            self.handle_event(BackendEvent::State(PlaybackState::Closed), cx);
        }
    }

    /// Starts or resumes playback. After the end, plays again from the start.
    pub fn play(&mut self) {
        if let Some(session) = &mut self.session {
            session.play();
        }
    }

    /// Pauses playback, keeping the position.
    pub fn pause(&mut self) {
        if let Some(session) = &mut self.session {
            session.pause();
        }
    }

    /// Moves to `position`, clamped to the media's length. A
    /// [`PlayerEvent::Seeked`] follows when the new frame is ready.
    /// A newer request can supersede an earlier one before it finishes.
    /// Wait for the final target rather than counting events per call.
    pub fn seek(&mut self, position: Duration) {
        if let Some(session) = &mut self.session {
            session.seek(position);
        }
    }

    /// Sets the volume, from 0.0 (silent) to 1.0 (full). Values outside that
    /// range are clamped.
    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = if volume.is_nan() {
            0.0
        } else {
            volume.clamp(0.0, 1.0)
        };
        self.volume = volume;
        if let Some(session) = &mut self.session {
            session.set_volume(volume);
        }
        cx.notify();
    }

    /// Mutes or unmutes the sound without changing the volume.
    pub fn set_muted(&mut self, muted: bool, cx: &mut Context<Self>) {
        self.muted = muted;
        if let Some(session) = &mut self.session {
            session.set_muted(muted);
        }
        cx.notify();
    }

    /// When looping, the media starts again at its end instead of ending.
    pub fn set_looping(&mut self, looping: bool, cx: &mut Context<Self>) {
        self.looping = looping;
        if let Some(session) = &mut self.session {
            session.set_looping(looping);
        }
        cx.notify();
    }

    /// Plays the audio track at `index` among the media's audio tracks
    /// (see [`MediaInfo::tracks`]). An [`PlayerEvent::InfoChanged`] follows
    /// with the new [`MediaInfo::audio_track`]; a backend that cannot
    /// switch tracks ignores it.
    pub fn select_audio_track(&mut self, index: usize) {
        if let Some(session) = &mut self.session {
            session.select_track(TrackKind::Audio, Some(index));
        }
    }

    /// Shows the text track at `index` among the media's text tracks, or
    /// none. Subtitles inside the media start off. An
    /// [`PlayerEvent::InfoChanged`] follows with the new
    /// [`MediaInfo::text_track`]; a backend that cannot switch ignores it.
    pub fn select_text_track(&mut self, index: Option<usize>) {
        if let Some(session) = &mut self.session {
            session.select_track(TrackKind::Text, index);
        }
    }

    /// Shows these sidecar subtitles with the picture, or none. On
    /// backends that draw into the window, [`captions()`](crate::captions)
    /// draws them over the [`video()`](crate::video) element; a backend
    /// whose picture GPUI cannot draw over (the web's) draws them itself.
    /// Either way, this is the way to show a subtitle file on every
    /// backend.
    pub fn set_subtitles(&mut self, subtitles: Option<Subtitles>, cx: &mut Context<Self>) {
        if self.state == PlaybackState::Closed {
            return;
        }
        if let Some(session) = &mut self.session {
            session.set_subtitles(subtitles.as_ref());
        }
        self.subtitles = subtitles;
        cx.notify();
    }

    /// The sidecar subtitles set with [`set_subtitles`](Self::set_subtitles).
    pub fn subtitles(&self) -> Option<&Subtitles> {
        self.subtitles.as_ref()
    }

    /// Whether the session draws the sidecar subtitles itself.
    pub(crate) fn session_draws_subtitles(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.draws_subtitles())
    }

    /// The subtitle from the chosen text track inside the media that
    /// shows now, if any (see [`select_text_track`](Self::select_text_track)).
    pub fn text(&self) -> Option<SharedString> {
        self.session.as_ref().and_then(|session| session.text())
    }

    /// The playback state.
    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    /// The current position. Zero before the media has loaded and after a
    /// failure or explicit close.
    pub fn position(&self) -> Duration {
        self.session
            .as_ref()
            .map_or(Duration::ZERO, |session| session.position())
    }

    /// The stretches of the media that can play without waiting for more
    /// data, for a timeline to show. Empty while loading, after a failure,
    /// and when the backend cannot tell.
    pub fn buffered(&self) -> Vec<Range<Duration>> {
        self.session
            .as_ref()
            .map_or_else(Vec::new, |session| session.buffered())
    }

    /// How well the picture keeps up: frames presented and dropped, as the
    /// backend counts them. All zero when the backend cannot tell. After a
    /// failure or explicit close, the last counts reported by the session.
    pub fn stats(&self) -> Stats {
        self.session
            .as_ref()
            .map_or(self.final_stats, |session| session.stats())
    }

    /// The media's length, once known. `None` for media without one.
    pub fn duration(&self) -> Option<Duration> {
        self.info.duration
    }

    /// The size of the picture as shown, in pixels, once known.
    pub fn natural_size(&self) -> Option<Size<u32>> {
        self.info.natural_size
    }

    /// Everything the backend reported about the media.
    pub fn info(&self) -> &MediaInfo {
        &self.info
    }

    /// The volume, from 0.0 to 1.0.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Whether the sound is muted.
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// Whether the media loops.
    pub fn looping(&self) -> bool {
        self.looping
    }

    /// The name of the backend playing this media. With a
    /// [`Fallback`](crate::Fallback), the backend it is trying or has
    /// settled on.
    pub fn backend_name(&self) -> &'static str {
        self.session
            .as_ref()
            .and_then(|session| session.backend_name())
            .unwrap_or(self.backend_name)
    }

    /// How the backend gets frames on screen, such as `"surface"`.
    pub fn presenter(&self) -> &'static str {
        self.session
            .as_ref()
            .and_then(|session| session.presenter())
            .unwrap_or(self.presenter)
    }

    /// Whether the picture can change without a new event and only shows
    /// when the window draws: the element keeps asking for frames while
    /// this holds.
    pub(crate) fn wants_frames(&self) -> bool {
        matches!(
            self.state,
            PlaybackState::Playing | PlaybackState::Buffering
        ) && self
            .session
            .as_ref()
            .is_some_and(|session| session.needs_frames())
    }

    pub(crate) fn mount(&mut self, view: EntityId) -> Box<dyn Any> {
        let view = Rc::new(view);
        self.views.retain(|old| old.strong_count() != 0);
        self.views.push(Rc::downgrade(&view));
        let guard = self.session.as_mut().and_then(|session| session.mount());
        Box::new((view, guard))
    }

    pub(crate) fn paint(
        &mut self,
        placement: Placement,
        overlay: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(session) = &mut self.session {
            if overlay
                && self.subtitles.is_none()
                && self.info.text_track.is_none()
                && session.try_paint_overlay(placement, window)
            {
                return;
            }
            session.paint(placement, window, cx);
        }
    }
}

impl EventEmitter<PlayerEvent> for VideoPlayer {}
