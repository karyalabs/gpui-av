//! The contract between gpui-av and a decoder stack.
//!
//! A [`Backend`] opens a [`Source`] and returns a [`Session`]: one piece of
//! media being played. The session owns decoding, audio output and the
//! clock. It reports what happens through an [`EventSink`], takes commands
//! through its methods, and draws the current frame when asked.
//!
//! Nothing here names a platform type, so a backend can be written against
//! this module alone.

use std::any::Any;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Global, Pixels, SharedString, Window};

use crate::{Error, MediaInfo, PlaybackState, Source, Subtitles, TrackKind};

/// A decoder stack that can play media.
///
/// A backend is a factory; it holds no per-media state. An app sets one as
/// the default with [`set_default_backend`], or hands one to
/// [`VideoPlayer::with_backend`](crate::VideoPlayer::with_backend).
///
/// A backend of its own takes two small types. This one plays ten seconds
/// of nothing, on a clock that only runs while it plays:
///
/// ```
/// # use std::time::{Duration, Instant};
/// # use gpui::{App, Window};
/// # use gpui_av::{
/// #     Backend, Error, EventSink, MediaInfo, Placement, PlaybackState, Session, Source,
/// # };
/// struct Silence;
///
/// impl Backend for Silence {
///     fn name(&self) -> &'static str {
///         "silence"
///     }
///
///     fn open(
///         &self,
///         _source: Source,
///         events: EventSink,
///         _cx: &mut App,
///     ) -> Result<Box<dyn Session>, Error> {
///         let mut info = MediaInfo::default();
///         info.duration = Some(Duration::from_secs(10));
///         info.has_audio = Some(true);
///         events.info(info);
///         events.state(PlaybackState::Ready);
///         Ok(Box::new(SilenceSession {
///             events,
///             played: Duration::ZERO,
///             since: None,
///         }))
///     }
/// }
///
/// struct SilenceSession {
///     events: EventSink,
///     /// Time played before the current run.
///     played: Duration,
///     /// When the current run started, while playing.
///     since: Option<Instant>,
/// }
///
/// impl Session for SilenceSession {
///     fn play(&mut self) {
///         self.since.get_or_insert_with(Instant::now);
///         self.events.state(PlaybackState::Playing);
///     }
///
///     fn pause(&mut self) {
///         self.played = self.position();
///         self.since = None;
///         self.events.state(PlaybackState::Paused);
///     }
///
///     fn seek(&mut self, position: Duration) {
///         self.played = position.min(Duration::from_secs(10));
///         self.since = self.since.map(|_| Instant::now());
///         self.events.seeked(self.played);
///     }
///
///     fn set_volume(&mut self, _volume: f32) {}
///     fn set_muted(&mut self, _muted: bool) {}
///     fn set_looping(&mut self, _looping: bool) {}
///
///     fn position(&self) -> Duration {
///         let running = self.since.map_or(Duration::ZERO, |since| since.elapsed());
///         (self.played + running).min(Duration::from_secs(10))
///     }
///
///     // Nothing to draw: a session with a picture paints it here, at
///     // `placement.bounds`, or moves its own layer there.
///     fn paint(&mut self, _placement: Placement, _window: &mut Window, _cx: &mut App) {}
/// }
/// ```
///
/// A real session also reports [`PlaybackState::Ended`] at the end and
/// [`PlaybackState::Failed`] when loading or decoding fails, both through
/// its [`EventSink`].
pub trait Backend: 'static {
    /// A short stable name for stats and logs, such as `"avfoundation"`.
    fn name(&self) -> &'static str;

    /// How this backend gets frames on screen, for stats and logs: for
    /// example `"surface"`, `"image"` or `"overlay"`.
    fn presenter(&self) -> &'static str {
        "unknown"
    }

    /// Optional shared initialization to await before a fallback attempt.
    /// [`crate::Fallback`] retains commands while this task runs and calls
    /// [`Self::open`] once it finishes. Report initialization errors in
    /// `open`. Direct callers can still invoke `open` without this hint.
    fn prepare(&self, _cx: &mut App) -> Option<gpui::Task<()>> {
        None
    }

    /// Starts loading `source`. Runs on the main thread and must not block:
    /// loading goes on in the background and its progress arrives through
    /// `events`.
    ///
    /// Return an error only when the backend can tell at once that it will
    /// not play this source (for example a kind of source it does not take).
    /// Failures found while loading are reported as
    /// [`PlaybackState::Failed`] through `events`.
    fn open(
        &self,
        source: Source,
        events: EventSink,
        cx: &mut App,
    ) -> Result<Box<dyn Session>, Error>;
}

/// One piece of media being played by a backend.
///
/// Every method runs on the main thread and must return quickly. Commands
/// may arrive in any state, including while the media is still loading; the
/// session applies them as soon as it can. Dropping the session stops
/// playback and frees everything it holds.
pub trait Session: 'static {
    /// Starts or resumes playback. After the media has ended, plays it again
    /// from the start.
    fn play(&mut self);

    /// Pauses playback, keeping the position.
    fn pause(&mut self);

    /// Moves to `position`, clamped to the media's length. The session sends
    /// [`BackendEvent::Seeked`] once the frame at the new position is ready.
    fn seek(&mut self, position: Duration);

    /// Sets the volume, from 0.0 (silent) to 1.0 (full).
    fn set_volume(&mut self, volume: f32);

    /// Mutes or unmutes the sound without changing the volume.
    fn set_muted(&mut self, muted: bool);

    /// When looping, the media starts again at its end instead of ending.
    fn set_looping(&mut self, looping: bool);

    /// Picks the track of `kind` to play: an index into that kind's
    /// tracks in [`MediaInfo::tracks`], or `None` to turn text off (an
    /// audio track cannot be turned off this way; mute instead). The
    /// session reports the new choice in its next [`BackendEvent::Info`].
    /// The default ignores the request, for a session that cannot switch.
    fn select_track(&mut self, _kind: TrackKind, _index: Option<usize>) {}

    /// The text of the chosen text track inside the media that shows at
    /// the current position, markup removed and lines separated by `\n`;
    /// `None` when nothing shows, text is off, or the session draws text
    /// into the picture itself. The [`captions()`](crate::captions)
    /// element shows it.
    fn text(&self) -> Option<SharedString> {
        None
    }

    /// Takes sidecar subtitles to draw itself, for a session whose picture
    /// GPUI cannot draw over (a browser's media element), or `None` to take
    /// them away. Such a session also returns `true` from
    /// [`draws_subtitles`](Self::draws_subtitles). The default ignores
    /// them: [`captions()`](crate::captions) draws them over the picture.
    fn set_subtitles(&mut self, _subtitles: Option<&Subtitles>) {}

    /// Whether the session draws the subtitles given to
    /// [`set_subtitles`](Self::set_subtitles) itself, so that
    /// [`captions()`](crate::captions) leaves them out. `false` by default.
    fn draws_subtitles(&self) -> bool {
        false
    }

    /// The current position on the session's clock (the audio clock, where
    /// there is one).
    fn position(&self) -> Duration;

    /// The stretches of the media that can play without waiting for more
    /// data, in order and not overlapping. A local file is buffered from
    /// start to end once its length is known. The default, empty, means
    /// the session cannot tell.
    fn buffered(&self) -> Vec<Range<Duration>> {
        Vec::new()
    }

    /// Counters for how well the picture keeps up. The default reports
    /// nothing, for a session that cannot tell.
    fn stats(&self) -> Stats {
        Stats::default()
    }

    /// The name of the backend playing the media, when it is not the one
    /// that opened it: a session that hands the media on to another
    /// backend (as [`Fallback`](crate::Fallback) does) names that one. The
    /// default, `None`, means the backend that opened the session.
    fn backend_name(&self) -> Option<&'static str> {
        None
    }

    /// How the frames reach the screen, when that differs from what the
    /// opening backend's [`Backend::presenter`] says. `None` by default.
    fn presenter(&self) -> Option<&'static str> {
        None
    }

    /// Called when the [`video()`](crate::video) element starts showing the
    /// picture: it is on screen, has an area, and the size of the picture
    /// is known. The first [`paint`](Self::paint) follows. The value
    /// returned is kept for as long as that stays true and dropped when it
    /// stops (at the latest at the end of the first window frame that does
    /// not draw the element), so its `Drop` is where a session takes down
    /// anything it presents outside the window's scene: a native layer, a
    /// DOM element. Called again when the picture shows again. The default
    /// keeps nothing, which suits a session that only paints into the
    /// window.
    fn mount(&mut self) -> Option<Box<dyn Any>> {
        None
    }

    /// Whether the picture only moves on when [`paint`](Self::paint) runs.
    /// While this holds and the media plays, the
    /// [`video()`](crate::video) element asks the window for a new frame
    /// after each one, so `paint` runs at the display's rate. That is right
    /// for a session that draws into the window, and the default.
    ///
    /// A session whose platform shows the frames by itself (a browser's
    /// media element, a native layer) returns `false`: the window then
    /// draws only when something else changes, and `paint` still runs on
    /// each of those frames to say where the picture goes.
    ///
    /// A decoder that knows when a picture is due can also return `false`
    /// and call [`EventSink::frame_ready`] instead of polling at display rate.
    fn needs_frames(&self) -> bool {
        true
    }

    /// Try a native overlay when the host permits a rectangular surface
    /// above the GPUI scene. Return false to use normal paint. Tear down
    /// the overlay on normal paint or when the mount guard drops.
    fn try_paint_overlay(&mut self, _placement: Placement, _window: &mut Window) -> bool {
        false
    }

    /// Called on the UI thread for a frame-ready event. Return true only
    /// if an active native surface handled it without a GPUI repaint.
    fn present_frame(&mut self) -> bool {
        false
    }

    /// Draws the frame that is due now. Called during the paint phase of
    /// every window frame in which the [`video()`](crate::video) element
    /// shows the picture. The session presents the frame however its platform does
    /// it best: painting a GPU surface or an image into the window, or
    /// moving a native layer over `placement`.
    fn paint(&mut self, placement: Placement, window: &mut Window, cx: &mut App);
}

/// Cumulative losses by observation point. A late picture can be
/// discarded downstream of the stage that delayed it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameDrops {
    /// Pictures skipped by the decoder.
    pub decoder: u64,
    /// Pictures skipped during orientation correction.
    pub orientation: u64,
    /// Pictures skipped during format conversion.
    pub conversion: u64,
    /// Late pictures discarded by the presentation sink.
    pub sink: u64,
    /// Samples that could not be mapped or copied into an image.
    pub copy: u64,
    /// Pending pictures superseded before the player consumed them.
    /// Excludes replacements entirely within unmounted playback.
    pub replaced: u64,
}

impl FrameDrops {
    /// Sum of reported losses, saturated for consistency with [`Stats`].
    pub fn total(self) -> u64 {
        [
            self.decoder,
            self.orientation,
            self.conversion,
            self.sink,
            self.copy,
            self.replaced,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }
}

/// How well a session's picture keeps up, counted since it was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stats {
    /// Frames drawn into the window, each counted once however many window
    /// frames showed it.
    pub frames_presented: u64,
    /// Presentation timestamp of the most recent counted picture, when
    /// available. This is the backend timestamp, which may have a different
    /// origin from the media clock. It does not measure physical scanout.
    pub last_frame_pts: Option<Duration>,
    /// Missed frames reported by the backend. GStreamer includes sink
    /// lateness, failed copies, replacements before paint and selected
    /// upstream video QoS reports for single-video streams. Some losses
    /// can go unreported. This is not a physical display counter.
    pub frames_dropped: u64,
    /// Breakdown of `frames_dropped` when supported. Currently GStreamer
    /// supplies this. Its upstream counters require a single video stream.
    pub frame_drops: Option<FrameDrops>,
    /// Samples superseded while no picture was mounted. Excluded from
    /// `frames_dropped`. Zero for backends that do not track this.
    pub frames_unmounted: u64,
    /// The largest gap seen between the timestamp of a frame and the
    /// session's clock (the audio clock, where there is one) at the moment
    /// the frame was drawn: how far picture and sound have been apart.
    /// `None` when the session does not measure it.
    pub max_drift: Option<Duration>,
}

impl Stats {
    /// Stats with these counts.
    pub fn new(frames_presented: u64, frames_dropped: u64) -> Self {
        Self {
            frames_presented,
            last_frame_pts: None,
            frames_dropped,
            frame_drops: None,
            frames_unmounted: 0,
            max_drift: None,
        }
    }

    /// The same stats with this as the largest drift seen.
    pub fn with_max_drift(mut self, max_drift: Duration) -> Self {
        self.max_drift = Some(max_drift);
        self
    }
}

/// Where a session draws its frame, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where the whole picture goes. gpui-av has already applied the
    /// element's object fit, so the session stretches the frame to exactly
    /// these bounds.
    pub bounds: Bounds<Pixels>,
    /// The part of the window the picture may show in. `bounds` can extend
    /// past it (with [`ObjectFit::Cover`](crate::ObjectFit::Cover)). What is
    /// painted into the window is clipped already; a session that presents
    /// outside the window's scene must clip to this itself.
    pub clip: Bounds<Pixels>,
}

/// What a session tells its player.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum BackendEvent {
    /// A new picture is ready for the views showing this player.
    FrameReady,
    /// The media's properties are known, or have changed.
    Info(MediaInfo),
    /// The playback state changed.
    State(PlaybackState),
    /// A seek finished: the frame at this position is ready to draw.
    Seeked(Duration),
}

/// The channel a session reports through. Cheap to clone, and safe to use
/// from any thread, so a decoder callback can report directly.
#[derive(Clone, Debug)]
pub struct EventSink {
    sender: async_channel::Sender<BackendEvent>,
}

impl EventSink {
    pub(crate) fn channel() -> (Self, async_channel::Receiver<BackendEvent>) {
        let (sender, receiver) = async_channel::unbounded();
        (Self { sender }, receiver)
    }

    /// Sends an event to the player. Does nothing once the player is gone.
    pub fn send(&self, event: BackendEvent) {
        // The channel is unbounded, so the only failure is a closed channel,
        // which means nobody is listening any more.
        let _ = self.sender.try_send(event);
    }

    /// Requests a repaint of mounted video views, including while paused.
    /// Call when a picture becomes due, after making it available to
    /// [`Session::paint`]. One wakeup suffices until paint takes the picture.
    /// This does not emit a player event or notify unrelated observers.
    pub fn frame_ready(&self) {
        self.send(BackendEvent::FrameReady);
    }

    /// Reports the media's properties.
    pub fn info(&self, info: MediaInfo) {
        self.send(BackendEvent::Info(info));
    }

    /// Reports a new playback state.
    pub fn state(&self, state: PlaybackState) {
        self.send(BackendEvent::State(state));
    }

    /// Reports a failure; shorthand for the [`PlaybackState::Failed`] state.
    pub fn fail(&self, error: Error) {
        self.state(PlaybackState::Failed(error));
    }

    /// Reports that a seek finished at `position`.
    pub fn seeked(&self, position: Duration) {
        self.send(BackendEvent::Seeked(position));
    }
}

struct DefaultBackend(Rc<dyn Backend>);

impl Global for DefaultBackend {}

/// Sets the backend that [`VideoPlayer::new`](crate::VideoPlayer::new) uses.
/// Players that already exist keep the backend they were created with.
pub fn set_default_backend(backend: Rc<dyn Backend>, cx: &mut App) {
    cx.set_global(DefaultBackend(backend));
}

/// The backend new players use, if one has been set.
pub fn default_backend(cx: &App) -> Option<Rc<dyn Backend>> {
    cx.try_global::<DefaultBackend>()
        .map(|backend| backend.0.clone())
}
