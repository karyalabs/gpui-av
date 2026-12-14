//! One piece of media playing through GStreamer's `playbin`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_int;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui::{App, Corners, SharedString, Task, Window};
use gpui_av::{
    Error, ErrorKind, EventSink, FrameDrops, MediaInfo, Placement, PlaybackState, Rotation,
    Session, Stats, TrackKind,
};

use crate::ffi;
use crate::pipeline::{CUE_LIMIT, Event, Pipeline, VideoStage};

#[derive(Default)]
struct VideoDrops {
    seen: [u64; 4],
    counts: FrameDrops,
}

impl VideoDrops {
    fn record(&mut self, stage: VideoStage, dropped: u64) {
        let previous = &mut self.seen[stage as usize];
        // A counter may restart if an element is replaced.
        let delta = dropped.checked_sub(*previous).unwrap_or(dropped);
        let count = match stage {
            VideoStage::Decoder => &mut self.counts.decoder,
            VideoStage::Flip => &mut self.counts.orientation,
            VideoStage::Convert => &mut self.counts.conversion,
            VideoStage::Sink => &mut self.counts.sink,
        };
        *count = count.saturating_add(delta);
        *previous = dropped;
    }

    fn flushed(&mut self) {
        self.seen.fill(0);
    }
}

/// A text sink can deliver the next cue before the current one expires.
#[derive(Default)]
struct Cues(VecDeque<TimedText>);

type TimedText = (SharedString, Option<Duration>, Option<Duration>);

impl Cues {
    fn push(&mut self, (text, start, end): (String, Option<Duration>, Option<Duration>)) {
        // The preroll buffer can arrive again on resume, sometimes
        // clipped to the seek target. Keep the full known interval.
        if let (Some(start), Some(end)) = (start, end)
            && self.0.iter().any(|(old, from, to)| {
                *to == Some(end) && from.is_some_and(|t| t <= start) && old.as_ref() == text
            })
        {
            return;
        }
        if self.0.len() == CUE_LIMIT as usize {
            self.0.pop_front();
        }
        self.0.push_back((text.into(), start, end));
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    fn seek(&mut self, local: bool) {
        // A demuxer can restart after the subtitle packet but inside
        // its display interval. Only reuse finite cues from local files.
        if local {
            self.0
                .retain(|(_, start, end)| matches!((start, end), (Some(a), Some(b)) if a < b));
        } else {
            self.clear();
        }
    }

    fn at(&self, position: Duration) -> Option<SharedString> {
        // A backward seek can append an earlier cue. Prefer the
        // latest start time, falling back to arrival order for untimed
        // text and equal timestamps.
        let mut selected: Option<&TimedText> = None;
        for cue @ (_, start, _) in &self.0 {
            if start.is_some_and(|t| t > position) {
                continue;
            }
            if let (Some((_, Some(previous), _)), Some(next)) = (selected, start)
                && previous > next
            {
                continue;
            }
            selected = Some(cue);
        }
        let (text, _, end) = selected?;
        let ended = end.is_some_and(|end| position >= end);
        (!ended && !text.is_empty()).then(|| text.clone())
    }
}

/// How often the session reads the pipeline's bus. Frames do not wait for
/// this: they reach the session from GStreamer's own thread.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// A stream that ends this far before its stated length is cut off.
const TRUNCATED: Duration = Duration::from_secs(1);

/// How long after a seek, a loop or a resume drift is not measured.
const SETTLE: Duration = Duration::from_millis(250);

pub(crate) struct GstSession {
    inner: Rc<RefCell<Inner>>,
    _poll: Task<()>,
    foreground: gpui::ForegroundExecutor,
}

struct Inner {
    pipeline: Pipeline,
    /// The loopback proxy a URL with headers plays through.
    proxy: Option<gpui_av_remux::HlsProxy>,
    events: EventSink,
    /// The last state sent, so a state is reported once.
    reported: PlaybackState,
    /// The media prerolled: its properties are known.
    loaded: bool,
    /// Refreshed with MediaInfo at preroll and on DURATION_CHANGED.
    reported_duration: Option<Duration>,
    failed: bool,
    /// The app asked for playback or a pause.
    started: bool,
    /// The app wants the media to play.
    wants_play: bool,
    ended: bool,
    looping: bool,
    buffering: bool,
    /// The pipeline's own state.
    current: c_int,
    /// Latest seek before loading or before the next paused dispatch.
    pending_seek: Option<Duration>,
    /// Track choices made before the streams were known.
    pending_tracks: Vec<(TrackKind, Option<usize>)>,
    /// Whether a text track was chosen; text inside the media starts off.
    text_on: bool,
    cues: Cues,
    /// The seek in flight.
    seeking: Option<Duration>,
    rotation: Option<Rotation>,
    missing_plugin: Option<String>,
    /// The last counted timestamp outlives the CPU image when hidden.
    shown_pts: Option<Duration>,
    shown: Option<std::sync::Arc<gpui::RenderImage>>,
    /// Only images that went through GPUI need retiring from its atlas.
    uploaded: Option<std::sync::Arc<gpui::RenderImage>>,
    #[cfg(target_os = "linux")]
    overlay: Option<crate::x11::Overlay>,
    #[cfg(target_os = "linux")]
    overlay_failed: bool,
    presented: u64,
    video_drops: VideoDrops,
    drift_from: Option<Instant>,
    max_drift: Option<Duration>,
    /// Time spent in `paint_image` for new frames (GPUI's upload), for
    /// the E2 numbers.
    upload: Duration,
    uploads: u64,
}

impl GstSession {
    pub(crate) fn new(
        pipeline: Pipeline,
        proxy: Option<gpui_av_remux::HlsProxy>,
        events: EventSink,
        cx: &mut App,
    ) -> Self {
        // A refusal here also lands on the bus, which the first poll reads.
        pipeline.set_state(ffi::GST_STATE_PAUSED);
        #[cfg(target_os = "linux")]
        let mut bus = pipeline.bus_signal();
        let inner = Rc::new(RefCell::new(Inner {
            pipeline,
            proxy,
            events,
            reported: PlaybackState::Loading,
            loaded: false,
            reported_duration: None,
            failed: false,
            started: false,
            wants_play: false,
            ended: false,
            looping: false,
            buffering: false,
            current: ffi::GST_STATE_NULL,
            pending_seek: None,
            pending_tracks: Vec::new(),
            text_on: false,
            cues: Cues::default(),
            seeking: None,
            rotation: None,
            missing_plugin: None,
            shown_pts: None,
            shown: None,
            uploaded: None,
            #[cfg(target_os = "linux")]
            overlay: None,
            #[cfg(target_os = "linux")]
            overlay_failed: false,
            presented: 0,
            video_drops: VideoDrops::default(),
            drift_from: None,
            max_drift: None,
            upload: Duration::ZERO,
            uploads: 0,
        }));
        let poll = cx.spawn({
            let inner = Rc::downgrade(&inner);
            async move |cx| {
                loop {
                    let Some(inner) = inner.upgrade() else { break };
                    if let Ok(mut inner) = inner.try_borrow_mut() {
                        inner.poll();
                        if inner.failed {
                            break;
                        }
                    }
                    #[cfg(target_os = "linux")]
                    if let Some(signal) = &bus {
                        // Keep transition checks and video deadlines. Local
                        // audio has no captions, header checks or picture EOS.
                        // The bus reports state, errors, seeks and track EOS.
                        let delay = match inner.try_borrow() {
                            Ok(i) if i.loaded && !i.buffering && i.seeking.is_none() => {
                                (!i.pipeline.local_audio_only())
                                    .then_some(Duration::from_millis(250))
                            }
                            _ => Some(POLL_INTERVAL),
                        };
                        drop(inner);
                        let result = if let Some(delay) = delay {
                            let timer = cx.background_executor().timer(delay);
                            futures_lite::future::or(signal.readable(), async {
                                timer.await;
                                Ok(())
                            })
                            .await
                        } else {
                            signal.readable().await
                        };
                        if result.is_err() {
                            bus = None;
                        }
                        continue;
                    }
                    drop(inner);
                    cx.background_executor().timer(POLL_INTERVAL).await;
                }
            }
        });
        Self {
            inner,
            _poll: poll,
            foreground: cx.foreground_executor().clone(),
        }
    }
}

impl Inner {
    fn collect_cues(&mut self) {
        // A paused seek supplies a preroll sample. The normal sample
        // queue only receives it when playback resumes.
        if !self.wants_play
            && self.text_on
            && let Some(cue) = self.pipeline.take_cue(true)
        {
            self.cues.push(cue);
        }
        while let Some(cue) = self.pipeline.take_cue(false) {
            self.cues.push(cue);
        }
    }

    fn poll(&mut self) {
        if self.failed {
            return;
        }
        if let Some(error) = self.truncated() {
            self.fail(error);
            return;
        }
        self.collect_cues();
        while let Some(message) = self.pipeline.pop() {
            match self.pipeline.read(&message) {
                Event::Error(error) => {
                    let error = match self.missing_plugin.take() {
                        Some(plugin) if error.kind() != ErrorKind::NotFound => Error::new(
                            ErrorKind::Unsupported,
                            format!("GStreamer needs {plugin}, which is not installed"),
                        ),
                        // GStreamer sees only the proxy's answer; the
                        // proxy knows what the server said.
                        _ => match self.proxy.as_ref().and_then(|proxy| proxy.failure()) {
                            Some(failure) => proxy_error(failure),
                            None => error,
                        },
                    };
                    self.fail(error);
                    return;
                }
                // playbin plays what it can and leaves out the rest without
                // an error, so a missing picture or sound decoder would
                // look like a clip without that track. Refuse it instead,
                // so a fallback can try another backend.
                Event::MissingPlugin {
                    name,
                    essential: true,
                } => {
                    self.fail(Error::new(
                        ErrorKind::Unsupported,
                        format!("GStreamer needs {name}, which is not installed"),
                    ));
                    return;
                }
                Event::MissingPlugin { name, .. } => self.missing_plugin = Some(name),
                Event::Eos => self.on_end(),
                Event::Rotation(rotation) => {
                    if self.rotation != Some(rotation) {
                        self.rotation = Some(rotation);
                        if self.loaded {
                            self.send_info();
                        }
                    }
                }
                Event::Buffering(percent) => {
                    let buffering = percent < 100;
                    if buffering != self.buffering {
                        self.buffering = buffering;
                        // Hold the clock while the queue fills, as
                        // GStreamer asks of apps playing network streams.
                        if self.wants_play {
                            self.pipeline.set_state(if buffering {
                                ffi::GST_STATE_PAUSED
                            } else {
                                ffi::GST_STATE_PLAYING
                            });
                        }
                    }
                }
                Event::State(state) => self.current = state,
                Event::AsyncDone => {
                    if !self.loaded {
                        self.on_loaded();
                    } else if let Some(position) = self.seeking.take() {
                        self.events.seeked(position);
                    }
                }
                Event::DurationChanged | Event::TrackChanged => {
                    if self.loaded {
                        self.send_info();
                    }
                }
                Event::ClockLost => {
                    // GStreamer's advice: pause and play again to pick a
                    // new clock.
                    if self.wants_play {
                        self.pipeline.set_state(ffi::GST_STATE_PAUSED);
                        self.pipeline.set_state(ffi::GST_STATE_PLAYING);
                    }
                }
                Event::VideoDropped(stage, dropped) => self.video_drops.record(stage, dropped),
                Event::Other => {}
            }
        }
        let state = if !self.loaded {
            PlaybackState::Loading
        } else if self.ended {
            PlaybackState::Ended
        } else if self.wants_play {
            if self.buffering {
                PlaybackState::Buffering
            } else if self.current == ffi::GST_STATE_PLAYING
                || self.reported == PlaybackState::Playing
            {
                PlaybackState::Playing
            } else {
                // On its way to playing; say so once it gets there.
                self.reported.clone()
            }
        } else if self.started {
            PlaybackState::Paused
        } else {
            PlaybackState::Ready
        };
        self.report(state);
    }

    /// GStreamer's demuxers end a file that is cut off without an error,
    /// and the pipeline only says so when the clock reaches the stated
    /// length. A picture that ends well before that length is a cut-off
    /// file, said as soon as the picture ends.
    fn truncated(&self) -> Option<Error> {
        let shared = &self.pipeline.shared;
        if !shared.video_ended.load(Ordering::Acquire) || self.seeking.is_some() {
            return None;
        }
        let last = shared.last_pts()?;
        let duration = self.pipeline.duration()?;
        (duration.saturating_sub(last) > TRUNCATED).then(|| {
            Error::new(
                ErrorKind::Decode,
                format!(
                    "the picture stops at {:.1} s of {:.1} s: the file is cut off or damaged",
                    last.as_secs_f64(),
                    duration.as_secs_f64()
                ),
            )
        })
    }

    fn report(&mut self, state: PlaybackState) {
        if state != self.reported {
            self.reported = state.clone();
            self.events.state(state);
        }
    }

    fn fail(&mut self, error: Error) {
        self.failed = true;
        self.pipeline.set_state(ffi::GST_STATE_NULL);
        self.report(PlaybackState::Failed(error));
    }

    fn apply_track(&mut self, kind: TrackKind, index: Option<usize>) -> bool {
        let Some(index) = index else {
            if kind == TrackKind::Text && self.text_on {
                self.text_on = false;
                return true;
            }
            return false;
        };
        if kind == TrackKind::Audio {
            // playbin's current-audio switch can leave old samples queued
            // or discard the new caps during its audio-only flush. On
            // local files use one synchronized flush for all branches.
            if self.pipeline.local
                && !self.ended
                && self.seeking.is_none()
                && self.pending_seek.is_none()
                && let Some(position) = self.pipeline.position()
                && let Some(switch) = self.pipeline.prepare_audio_switch(index)
            {
                // FLUSH_STOP resets pending format events on the selector.
                // Choose the new input afterwards so it resends its caps.
                if self.flush_at(position) {
                    switch.activate();
                    return true;
                }
            }
            return self.pipeline.select_track(kind, index);
        }
        if kind != TrackKind::Text || !self.pipeline.has_text_track(index) {
            return false;
        }
        let changed = self.pipeline.text_track() != Some(index);
        let refresh = changed
            && self.pipeline.local
            && !self.ended
            && self.pending_seek.is_none()
            && self.seeking.is_none();
        let position = refresh.then(|| self.pipeline.position()).flatten();
        // On 1.28+ a flush sent while the input selector has a pending
        // pad change can block on its streaming lock. Flush before
        // requesting the new pad. Older selectors switch synchronously.
        let deferred = self.pipeline.deferred_selection();
        if deferred && let Some(position) = position {
            self.flush_at(position);
        }
        if !self.pipeline.select_track(kind, index) {
            return false;
        }
        self.text_on = true;
        if changed {
            self.cues.clear();
        }
        // playbin can have buffered the old stream all the way to EOS.
        // Flush local queues without generating a user seek completion.
        if !deferred && let Some(position) = position {
            self.flush_at(position);
        }
        true
    }

    fn on_loaded(&mut self) {
        self.loaded = true;
        for (kind, index) in std::mem::take(&mut self.pending_tracks) {
            self.apply_track(kind, index);
        }
        self.send_info();
        self.flush_seek();
        if self.wants_play {
            self.pipeline.set_state(ffi::GST_STATE_PLAYING);
        }
    }

    fn send_info(&mut self) {
        let has_video = self.pipeline.video_streams() > 0;
        if has_video && let Some(rotation) = self.pipeline.video_rotation() {
            self.rotation = Some(rotation);
        }
        let size = has_video
            .then(|| self.pipeline.display_size())
            .flatten()
            .map(|(width, height)| gpui::size(width, height));
        let info = MediaInfo {
            duration: self.pipeline.duration(),
            natural_size: size,
            rotation: has_video.then(|| self.rotation.unwrap_or_default()),
            has_video,
            has_audio: Some(self.pipeline.audio_streams() > 0),
            color: if has_video {
                self.pipeline.color()
            } else {
                Default::default()
            },
            tracks: self.pipeline.tracks(),
            audio_track: self.pipeline.audio_track(),
            text_track: self.text_on.then(|| self.pipeline.text_track()).flatten(),
        };
        self.reported_duration = info.duration;
        self.events.info(info);
    }

    fn on_end(&mut self) {
        if self.looping {
            self.seek_to(Duration::ZERO);
            return;
        }
        self.ended = true;
        self.wants_play = false;
        self.pipeline.set_state(ffi::GST_STATE_PAUSED);
    }

    fn flush_seek(&mut self) {
        if self.loaded
            && !self.failed
            && let Some(position) = self.pending_seek.take()
        {
            self.seek_to(position);
        }
    }

    fn seek_to(&mut self, position: Duration) {
        let position = match self.pipeline.duration() {
            Some(duration) => position.min(duration),
            None => position,
        };
        if self.flush_at(position) {
            self.seeking = Some(position);
        } else {
            // Not seekable (a live stream): report the seek as done where
            // the media is.
            self.events
                .seeked(self.pipeline.position().unwrap_or_default());
        }
    }

    fn flush_at(&mut self, position: Duration) -> bool {
        self.pipeline
            .shared
            .video_ended
            .store(false, Ordering::Release);
        if !self.pipeline.seek(position) {
            return false;
        }
        self.video_drops.flushed();
        self.cues.seek(self.pipeline.local);
        self.drift_from = Some(Instant::now() + SETTLE);
        true
    }

    fn take_frame(&mut self) {
        let frame = self
            .pipeline
            .shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some(frame) = frame else { return };
        if self.shown.is_some() && frame.pts.is_some() && self.shown_pts == frame.pts {
            // The preroll frame again, as the first sample.
            return;
        }
        let pts = frame.pts;
        let Some(picture) = frame.into_picture(&self.pipeline.shared) else {
            self.pipeline
                .shared
                .replacements
                .copy_failures
                .fetch_add(1, Ordering::Relaxed);
            return;
        };
        self.presented += 1;
        if self.wants_play
            && self.seeking.is_none()
            && self.drift_from.is_none_or(|from| Instant::now() >= from)
            && let (Some(pts), Some(position)) = (pts, self.pipeline.position())
        {
            let drift = position.abs_diff(pts);
            self.max_drift = Some(self.max_drift.unwrap_or_default().max(drift));
        }
        self.shown_pts = pts;
        self.shown = Some(picture);
    }

    fn release_hidden_picture(&mut self) {
        let shared = &self.pipeline.shared;
        // A paused view can remount without another callback. Keep its
        // image until a queued sample can supply the returning picture.
        if self.shown.is_some()
            && shared.mounts.load(Ordering::Relaxed) == 0
            && shared
                .latest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pending
                .is_some()
        {
            // GPUI uses weak references for automatic atlas cleanup.
            self.shown = None;
            self.uploaded = None;
        }
    }

    fn retire(&mut self, window: &mut Window) {
        if let Some(image) = self.uploaded.take()
            && let Err(error) = window.drop_image(image)
        {
            log(&format!("could not free a frame: {error}"));
        }
    }
}

struct Mount(std::rc::Weak<RefCell<Inner>>);

impl Drop for Mount {
    fn drop(&mut self) {
        if let Some(inner) = self.0.upgrade() {
            let inner = &mut *inner.borrow_mut();
            let last = inner.pipeline.shared.mounts.fetch_sub(1, Ordering::Relaxed) == 1;
            if last {
                inner.release_hidden_picture();
                #[cfg(target_os = "linux")]
                {
                    inner.overlay = None;
                }
            }
        }
    }
}

impl Session for GstSession {
    fn mount(&mut self) -> Option<Box<dyn std::any::Any>> {
        self.inner
            .borrow()
            .pipeline
            .shared
            .mounts
            .fetch_add(1, Ordering::Relaxed);
        Some(Box::new(Mount(Rc::downgrade(&self.inner))))
    }

    #[cfg(target_os = "linux")]
    fn presenter(&self) -> Option<&'static str> {
        self.inner.borrow().overlay.is_some().then_some("overlay")
    }

    #[cfg(target_os = "linux")]
    fn try_paint_overlay(&mut self, placement: Placement, window: &mut Window) -> bool {
        let inner = &mut *self.inner.borrow_mut();
        if inner.failed || inner.text_on || inner.overlay_failed {
            return false;
        }
        inner.take_frame();
        let Some(image) = &inner.shown else {
            return false;
        };
        match crate::x11::Overlay::place(
            &mut inner.overlay,
            window,
            placement,
            image,
            inner.presented,
        ) {
            Ok(true) => {
                inner.retire(window);
                true
            }
            Ok(false) => false,
            Err(error) => {
                // A server lacking Shape or the required visual will
                // keep refusing. Avoid reconnecting on every picture.
                inner.overlay_failed = true;
                log(&format!(
                    "using GPUI images instead of the X11 overlay: {error}"
                ));
                false
            }
        }
    }

    fn present_frame(&mut self) -> bool {
        let inner = &mut *self.inner.borrow_mut();
        inner.release_hidden_picture();
        #[cfg(target_os = "linux")]
        if inner.overlay.is_some() && !inner.text_on {
            inner.take_frame();
            if let (Some(overlay), Some(image)) = (&mut inner.overlay, &inner.shown)
                && overlay.draw(image, inner.presented).is_ok()
            {
                return true;
            }
            inner.overlay = None;
        }
        false
    }

    fn play(&mut self) {
        let mut inner = self.inner.borrow_mut();
        if inner.failed {
            return;
        }
        if inner.ended {
            inner.ended = false;
            if inner.loaded {
                inner.seek_to(Duration::ZERO);
            }
        }
        inner.started = true;
        inner.flush_seek();
        inner.wants_play = true;
        inner.drift_from = Some(Instant::now() + SETTLE);
        if !inner.buffering {
            inner.pipeline.set_state(ffi::GST_STATE_PLAYING);
        }
        inner.poll();
    }

    fn pause(&mut self) {
        let mut inner = self.inner.borrow_mut();
        if inner.failed {
            return;
        }
        inner.started = true;
        inner.wants_play = false;
        inner.pipeline.set_state(ffi::GST_STATE_PAUSED);
        inner.poll();
    }

    fn seek(&mut self, position: Duration) {
        let mut inner = self.inner.borrow_mut();
        if inner.failed {
            return;
        }
        if inner.ended {
            inner.ended = false;
        }
        if inner.loaded
            && inner.pipeline.local
            && inner.reported == PlaybackState::Paused
            && !inner.wants_play
        {
            // A host can submit several targets in one event. Flush only
            // the final one before resuming or on the next foreground turn.
            if inner.pending_seek.replace(position).is_none() {
                let weak = Rc::downgrade(&self.inner);
                self.foreground
                    .spawn(async move {
                        if let Some(inner) = weak.upgrade() {
                            let mut inner = inner.borrow_mut();
                            inner.flush_seek();
                        }
                    })
                    .detach();
            }
            return;
        }
        inner.pending_seek = Some(position);
        inner.flush_seek();
        inner.poll();
    }

    fn set_volume(&mut self, volume: f32) {
        self.inner.borrow().pipeline.set_volume(volume);
    }

    fn set_muted(&mut self, muted: bool) {
        self.inner.borrow().pipeline.set_muted(muted);
    }

    fn set_looping(&mut self, looping: bool) {
        self.inner.borrow_mut().looping = looping;
    }

    fn select_track(&mut self, kind: TrackKind, index: Option<usize>) {
        let mut inner = self.inner.borrow_mut();
        if !inner.loaded {
            inner.pending_tracks.push((kind, index));
            return;
        }
        if inner.apply_track(kind, index) {
            inner.send_info();
        }
    }

    fn text(&self) -> Option<SharedString> {
        if !self.inner.borrow().text_on {
            return None;
        }
        // Samples arrive independently of bus messages. Check the
        // nonblocking text sink on demand, even between timer ticks.
        let position = self.position();
        let mut inner = self.inner.borrow_mut();
        inner.collect_cues();
        inner.cues.at(position)
    }

    fn position(&self) -> Duration {
        let inner = self.inner.borrow();
        if !inner.loaded {
            return inner.pending_seek.unwrap_or_default();
        }
        if let Some(target) = inner.pending_seek {
            return inner
                .pipeline
                .duration()
                .map_or(target, |end| target.min(end));
        }
        if let Some(position) = inner.seeking {
            return position;
        }
        if inner.ended
            && let Some(duration) = inner.pipeline.duration()
        {
            return duration;
        }
        inner.pipeline.position().unwrap_or_default()
    }

    fn buffered(&self) -> Vec<std::ops::Range<Duration>> {
        let inner = self.inner.borrow();
        if !inner.loaded {
            return Vec::new();
        }
        inner.pipeline.buffered(inner.reported_duration)
    }

    fn stats(&self) -> Stats {
        let inner = self.inner.borrow();
        let counts = &inner.pipeline.shared.replacements;
        let mut drops = inner.video_drops.counts;
        drops.copy = counts.copy_failures.load(Ordering::Relaxed);
        drops.replaced = counts.dropped.load(Ordering::Relaxed);
        let mut stats = Stats::new(inner.presented, drops.total());
        stats.frame_drops = Some(drops);
        stats.last_frame_pts = inner.shown_pts;
        stats.frames_unmounted = counts.unmounted.load(Ordering::Relaxed);
        match inner.max_drift {
            Some(drift) => stats.with_max_drift(drift),
            None => stats,
        }
    }

    fn needs_frames(&self) -> bool {
        // Both preroll (including paused seeks) and playback signal
        // frame_ready directly from the clocked appsink.
        false
    }

    fn paint(&mut self, placement: Placement, window: &mut Window, _cx: &mut App) {
        let mut inner = self.inner.borrow_mut();
        if inner.failed {
            return;
        }
        #[cfg(target_os = "linux")]
        {
            inner.overlay = None;
        }
        let shown = inner.presented;
        inner.take_frame();
        let new_frame = inner.presented != shown;
        let started = Instant::now();
        let mut uploaded = None;
        if let Some(image) = &inner.shown {
            if let Err(error) = window.paint_image(
                placement.bounds,
                placement.bounds,
                Corners::default(),
                image.clone(),
                0,
                false,
            ) {
                log(&format!("could not draw a frame: {error}"));
            } else {
                uploaded = Some(image.clone());
            }
        }
        // Upload first. Removing the last tile frees its entire atlas
        // texture, so dropping the old frame first can force a fresh
        // texture allocation and clear on every frame.
        if let Some(image) = uploaded
            && inner
                .uploaded
                .as_ref()
                .is_none_or(|last| !std::sync::Arc::ptr_eq(last, &image))
        {
            inner.retire(window);
            inner.uploaded = Some(image);
        }
        if new_frame {
            inner.upload += started.elapsed();
            inner.uploads += 1;
        }
    }
}

impl Drop for GstSession {
    fn drop(&mut self) {
        // E2's per-frame costs, on request (experiments/e2-gstreamer).
        if std::env::var_os("GPUI_AV_GSTREAMER_STATS").is_none() {
            return;
        }
        let inner = self.inner.borrow();
        let shared = &inner.pipeline.shared;
        let copies = shared.copies.load(Ordering::Relaxed);
        let copy = Duration::from_nanos(shared.copy_nanos.load(Ordering::Relaxed));
        let per_frame =
            |total: Duration, count: u64| total.as_secs_f64() * 1000.0 / count.max(1) as f64;
        log(&format!(
            "{copies} frames copied at {:.2} ms each; {} drawn, {:.2} ms each in paint_image",
            per_frame(copy, copies),
            inner.uploads,
            per_frame(inner.upload, inner.uploads),
        ));
    }
}

/// The lab installs no logger, so the few things worth saying go to
/// standard error, as the other backends do.
fn log(message: &str) {
    eprintln!("gpui-av-gstreamer: {message}");
}

/// The error for what the server behind the proxy answered.
fn proxy_error(failure: gpui_av_remux::Failure) -> Error {
    let kind = match failure.kind {
        gpui_av_remux::FailureKind::Io(std::io::ErrorKind::NotFound) => ErrorKind::NotFound,
        gpui_av_remux::FailureKind::Io(std::io::ErrorKind::PermissionDenied) => {
            ErrorKind::Unauthorized
        }
        _ => ErrorKind::Network,
    };
    Error::new(kind, failure.message)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use gpui_av::{PlayerEvent, Source, VideoPlayer};
    use std::cell::Cell;

    #[test]
    fn qos_counters_are_independent_and_restart_after_flush() {
        use VideoStage::*;
        let mut drops = VideoDrops::default();
        for (stage, count) in [(Sink, 1), (Flip, 1), (Flip, 3), (Decoder, 20), (Sink, 1)] {
            drops.record(stage, count);
        }
        assert_eq!(drops.counts.total(), 24);
        drops.record(Convert, 2);
        drops.record(Decoder, 1);
        assert_eq!(drops.counts.total(), 27);
        drops.flushed();
        drops.record(Sink, 1);
        drops.record(Flip, 4);
        assert_eq!(drops.counts.total(), 32);
        assert_eq!(drops.counts.decoder, 21);
        assert_eq!(drops.counts.orientation, 7);
        assert_eq!(drops.counts.conversion, 2);
        assert_eq!(drops.counts.sink, 2);
    }

    #[test]
    fn early_cues_preserve_the_active_caption_and_history_is_bounded() {
        let mut cues = Cues::default();
        let ms = Duration::from_millis;
        cues.push(("Orchard".into(), Some(ms(250)), Some(ms(2500))));
        cues.push(("Tree".into(), Some(ms(3000)), Some(ms(3750))));
        assert_eq!(cues.at(ms(249)), None);
        assert_eq!(cues.at(ms(250)).as_deref(), Some("Orchard"));
        assert_eq!(cues.at(ms(2500)), None);
        assert_eq!(cues.at(ms(3000)).as_deref(), Some("Tree"));
        assert_eq!(cues.at(ms(3750)), None);
        for _ in 0..CUE_LIMIT {
            cues.push((String::new(), Some(ms(4000)), None));
        }
        assert_eq!(cues.0.len(), CUE_LIMIT as usize);
        assert_eq!(cues.at(ms(3000)), None);
        assert_eq!(cues.at(ms(4000)), None);
    }

    #[test]
    fn local_seek_keeps_only_finite_cues_in_the_same_language() {
        let ms = Duration::from_millis;
        let mut cues = Cues::default();
        cues.push(("Forest".into(), Some(ms(7500)), Some(ms(16000))));
        cues.push(("Unknown".into(), None, None));
        cues.push(("Open".into(), Some(ms(12000)), None));
        cues.seek(true);
        assert_eq!(cues.0.len(), 1);
        // Demuxers may clip the same sample to the requested position.
        for _ in 0..CUE_LIMIT {
            cues.push(("Forest".into(), Some(ms(10000)), Some(ms(16000))));
        }
        assert_eq!(cues.0.len(), 1);
        cues.push(("Orchard".into(), Some(ms(500)), Some(ms(6000))));
        assert_eq!(cues.at(ms(4000)).as_deref(), Some("Orchard"));
        assert_eq!(cues.at(ms(7000)), None);
        assert_eq!(cues.at(ms(8000)).as_deref(), Some("Forest"));
        assert_eq!(cues.at(ms(16000)), None);
        cues.seek(false);
        assert!(cues.0.is_empty());
        cues.push(("Untimed".into(), None, None));
        cues.push(("Next".into(), Some(ms(100)), Some(ms(200))));
        assert_eq!(cues.at(ms(150)).as_deref(), Some("Next"));
        cues.clear();
        assert_eq!(cues.at(ms(150)), None);
    }

    #[gpui::test]
    #[ignore = "needs GPUI_AV_CAPTION_CLIP generated by E11"]
    fn paused_caption_prerolls_without_playing(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_CAPTION_CLIP").unwrap());
        let player = cx.new(|cx| {
            let mut p =
                VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
            p.set_muted(true, cx);
            p.select_text_track(Some(0));
            p.pause();
            p
        });
        let seeked = Rc::new(Cell::new(None));
        let _events = cx.update(|cx| {
            let seeked = seeked.clone();
            cx.subscribe(&player, move |_, event, _| {
                if let PlayerEvent::Seeked(target) = event {
                    seeked.set(Some(*target));
                }
            })
        });
        await_player(&player, cx, |p| p.state() == &PlaybackState::Paused);
        for (ms, expected) in [
            (1000, Some("Orchard")),
            (3000, None),
            (750, Some("Orchard")),
        ] {
            let target = Duration::from_millis(ms);
            seeked.set(None);
            player.update(cx, |p, _| p.seek(target));
            await_player(&player, cx, |_| seeked.get() == Some(target));
            player.read_with(cx, |p, _| {
                assert_eq!(p.state(), &PlaybackState::Paused);
                assert_eq!(p.text().as_deref(), expected, "at {target:?}");
            });
        }
    }

    #[gpui::test]
    #[ignore = "needs the verified local GPUI_AV_CLIP with at least eight seconds"]
    fn hidden_picture_lifetime(cx: &mut TestAppContext) {
        use std::sync::Arc;

        // Keep a weak handle for checking ownership without needing a GPU.
        #[derive(Default)]
        struct Probe(RefCell<std::rc::Weak<RefCell<Inner>>>);
        impl gpui_av::Backend for Probe {
            fn name(&self) -> &'static str {
                "probe"
            }

            fn open(
                &self,
                source: Source,
                events: EventSink,
                cx: &mut App,
            ) -> Result<Box<dyn Session>, Error> {
                let api = ffi::api().unwrap();
                let uri = crate::native::file_uri(api, source.path().unwrap())?;
                let pipeline = Pipeline::new(api, &uri, &source, None, None, events.clone())?;
                let session = GstSession::new(pipeline, None, events, cx);
                self.0.replace(Rc::downgrade(&session.inner));
                Ok(Box::new(session))
            }
        }

        cx.executor().allow_parking();
        let backend = Rc::new(Probe::default());
        let source = Source::file(std::env::var_os("GPUI_AV_CLIP").unwrap());
        let player = cx.new(|cx| {
            let mut p = VideoPlayer::with_backend(source, backend.clone(), cx);
            p.set_muted(true, cx);
            p.pause();
            p
        });
        let inner = backend.0.borrow().upgrade().unwrap();
        let mount = || {
            inner
                .borrow()
                .pipeline
                .shared
                .mounts
                .fetch_add(1, Ordering::Relaxed);
            Mount(Rc::downgrade(&inner))
        };
        let paint = || {
            let mut session = inner.borrow_mut();
            session.take_frame();
            session.uploaded = session.shown.clone();
            Arc::downgrade(session.shown.as_ref().unwrap())
        };
        let queued = |target| {
            inner
                .borrow()
                .pipeline
                .shared
                .latest
                .lock()
                .unwrap()
                .pending
                .as_ref()
                .is_some_and(|frame| frame.pts == Some(target))
        };
        let paused = |p: &VideoPlayer| p.state() == &PlaybackState::Paused;
        await_player(&player, cx, |p| paused(p) && queued(Duration::ZERO));
        // A missing duration must fall back to a live query. A subsequent
        // metadata refresh must replace the previous duration.
        {
            let mut session = inner.borrow_mut();
            let duration = session.pipeline.duration().unwrap();
            let check = |ranges: Vec<std::ops::Range<Duration>>| {
                assert_eq!(ranges.len(), 1);
                assert_eq!(ranges[0], Duration::ZERO..duration);
            };
            check(session.pipeline.buffered(None));
            assert_eq!(session.reported_duration, Some(duration));
            session.reported_duration = Some(Duration::from_millis(1));
            let cached = session.pipeline.buffered(session.reported_duration);
            assert_eq!(cached[0].end, Duration::from_millis(1));
            session.send_info();
            assert_eq!(session.reported_duration, Some(duration));
            check(session.pipeline.buffered(session.reported_duration));
        }
        let first = mount();
        let second = mount();
        let image = paint();
        let target = Duration::from_secs(4);
        player.update(cx, |p, _| p.seek(target));
        await_player(&player, cx, |p| paused(p) && queued(target));
        drop(first);
        assert!(image.upgrade().is_some(), "other view still mounted");
        drop(second);
        assert!(image.upgrade().is_none(), "replacement already queued");
        let guard = mount();
        let image = paint();
        drop(guard);
        assert!(image.upgrade().is_some(), "paused with no replacement");
        let next = Duration::from_secs(8);
        player.update(cx, |p, _| p.seek(next));
        await_player(&player, cx, |p| {
            paused(p) && queued(next) && image.upgrade().is_none()
        });
        assert_eq!(
            player.read_with(cx, |p, _| p.stats().last_frame_pts),
            Some(target)
        );
        let _guard = mount();
        paint();
        assert_eq!(
            player.read_with(cx, |p, _| p.stats().last_frame_pts),
            Some(next)
        );

        // Now seek while mounted so the callback supplies a ready picture.
        // On resume, appsink replays that timestamp before advancing.
        // No second handoff should be visible to the returning view.
        player.update(cx, |p, _| p.seek(target));
        await_player(&player, cx, |p| paused(p) && queued(target));
        let accepted = paint();
        player.update(cx, |p, _| p.play());
        await_player(&player, cx, |_| {
            let session = inner.borrow();
            let inbox = session.pipeline.shared.latest.lock().unwrap();
            if let Some(frame) = &inbox.pending {
                assert!(
                    frame.pts.is_some_and(|pts| pts > target),
                    "replayed preroll"
                );
                true
            } else {
                false
            }
        });
        assert!(accepted.upgrade().is_some());
        paint();
        assert!(accepted.upgrade().is_none());
    }

    fn await_player(
        player: &gpui::Entity<VideoPlayer>,
        cx: &TestAppContext,
        check: impl Fn(&VideoPlayer) -> bool,
    ) {
        let start = Instant::now();
        loop {
            cx.executor().advance_clock(Duration::from_millis(10));
            cx.run_until_parked();
            if player.read_with(cx, |p, _| {
                assert!(
                    !matches!(p.state(), PlaybackState::Failed(_))
                        && start.elapsed() < Duration::from_secs(8),
                    "{:?} at {:?}, {:?}, {:?}",
                    p.state(),
                    p.position(),
                    p.info(),
                    p.text()
                );
                check(p)
            }) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    include!("session/pcm.rs");

    #[gpui::test]
    #[ignore = "needs GPUI_AV_TRACK_CLIP from experiments/e27-tracks/fixture.sh"]
    fn alternate_tracks_selected_before_preroll(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_TRACK_CLIP").unwrap());
        let player = cx.new(|cx| {
            let mut p =
                VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
            p.set_muted(true, cx);
            p.select_text_track(Some(1));
            p.play();
            p
        });
        await_player(&player, cx, |p| {
            if let Some(text) = p.text() {
                assert_eq!(text.as_ref(), "Verger");
                assert_eq!(p.info().text_track, Some(1));
                return true;
            }
            false
        });
        player.update(cx, |p, cx| p.close(cx));
    }

    #[gpui::test]
    #[ignore = "needs GPUI_AV_TRACK_CLIP from experiments/e27-tracks/fixture.sh"]
    fn alternate_tracks_survive_a_loop(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let ms = Duration::from_millis;
        for audio in [false, true] {
            let source = Source::file(std::env::var_os("GPUI_AV_TRACK_CLIP").unwrap());
            let player = cx.new(|cx| {
                let source = if audio { source.audio_only() } else { source };
                let mut p =
                    VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
                p.set_muted(true, cx);
                p.set_looping(true, cx);
                p.select_audio_track(1);
                p.select_text_track(Some(if audio { 0 } else { 99 }));
                p.play();
                p
            });
            await_player(&player, cx, |p| {
                p.state() == &PlaybackState::Playing && p.info().audio_track == Some(1)
            });
            player.update(cx, |p, _| {
                let tracks = |kind| p.info().tracks.iter().filter(|t| t.kind == kind).count();
                assert_eq!(tracks(TrackKind::Audio), 2);
                assert_eq!(tracks(TrackKind::Text), if audio { 0 } else { 2 });
                assert_eq!(p.info().audio_track, Some(1));
                assert_eq!(p.info().text_track, None);
                if !audio {
                    p.select_text_track(Some(0));
                }
            });
            if !audio {
                await_player(&player, cx, |p| p.text().as_deref() == Some("Orchard"));
                player.update(cx, |p, _| {
                    p.select_text_track(Some(usize::MAX));
                    p.select_text_track(Some(0));
                    assert_eq!(p.text().as_deref(), Some("Orchard"));
                    p.select_text_track(Some(1));
                    assert_eq!(p.text(), None, "previous language still visible");
                });
                await_player(&player, cx, |p| p.text().as_deref() == Some("Verger"));
            }
            player.update(cx, |p, _| p.select_audio_track(0));
            await_player(&player, cx, |p| p.position() > ms(3500));
            await_player(&player, cx, |p| p.position() < ms(1000));
            player.update(cx, |p, cx| {
                assert_eq!(p.state(), &PlaybackState::Playing);
                assert_eq!(p.info().audio_track, Some(0));
                assert_eq!(p.info().text_track, (!audio).then_some(1));
                p.set_looping(false, cx);
            });
            if !audio {
                await_player(&player, cx, |p| p.text().as_deref() == Some("Verger"));
                player.update(cx, |p, _| {
                    p.select_text_track(None);
                    assert_eq!(p.text(), None);
                });
            }
            await_player(&player, cx, |p| p.state() == &PlaybackState::Ended);
            player.update(cx, |p, cx| {
                assert_eq!(p.info().text_track, None);
                let stats = p.stats();
                eprintln!(
                    "audio_only={audio} submitted={} unmounted={} dropped={}",
                    stats.frames_presented, stats.frames_unmounted, stats.frames_dropped
                );
                p.close(cx);
            });
        }
    }

    #[gpui::test]
    #[ignore = "needs GStreamer 1.14+ and a seekable GPUI_AV_CLIP"]
    fn bus_wakes_a_paused_seek_without_advancing_the_timer(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_CLIP").expect("GPUI_AV_CLIP"));
        for source in [source.clone(), source.audio_only()] {
            verify_bus_seek(cx, source);
        }
    }

    #[gpui::test]
    #[ignore = "needs GStreamer 1.14+ and a seekable GPUI_AV_CLIP longer than five seconds"]
    fn audio_loops_and_ends_without_advancing_the_timer(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_CLIP").expect("GPUI_AV_CLIP"));
        let player = cx.new(|cx| {
            let mut p = VideoPlayer::with_backend(
                source.audio_only(),
                Rc::new(crate::GStreamerBackend::new()),
                cx,
            );
            p.set_muted(true, cx);
            p.set_looping(true, cx);
            p.play();
            p
        });
        let looped = Rc::new(Cell::new(false));
        let _events = cx.update(|cx| {
            cx.subscribe(&player, {
                let looped = looped.clone();
                move |_, event, _| {
                    if matches!(event, PlayerEvent::Seeked(position) if position.is_zero()) {
                        looped.set(true);
                    }
                }
            })
        });
        let start = Instant::now();
        let mut phase = 0;
        loop {
            cx.run_until_parked();
            let state = player.read_with(cx, |p, _| p.state().clone());
            assert!(!matches!(state, PlaybackState::Failed(_)), "{state:?}");
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "phase {phase}: {state:?}"
            );
            if phase == 0 && state == PlaybackState::Playing {
                player.update(cx, |p, _| {
                    let end = p.info().duration.unwrap();
                    p.seek(end - Duration::from_millis(500));
                });
                phase = 1;
            } else if phase == 1 && looped.get() {
                player.update(cx, |p, cx| {
                    p.set_looping(false, cx);
                    let end = p.info().duration.unwrap();
                    p.seek(end - Duration::from_millis(500));
                });
                phase = 2;
            } else if phase == 2 && state == PlaybackState::Ended {
                player.update(cx, |p, cx| {
                    assert_eq!(p.stats().frames_presented, 0);
                    assert_eq!(p.stats().frames_unmounted, 0);
                    p.close(cx);
                });
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn verify_bus_seek(cx: &mut TestAppContext, source: Source) {
        let player = cx.new(|cx| {
            let mut p =
                VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
            p.set_muted(true, cx);
            p.play();
            p
        });
        let seeked = Rc::new(Cell::new(false));
        let _events = cx.update(|cx| {
            cx.subscribe(&player, {
                let seeked = seeked.clone();
                move |_, event, _| {
                    if matches!(event, PlayerEvent::Seeked(_)) {
                        seeked.set(true);
                    }
                }
            })
        });
        let start = Instant::now();
        let mut phase = 0;
        // Keep GPUI's test clock frozen. Only native notifications can
        // progress the session, even if the safety timer would normally fire.
        while !seeked.get() {
            cx.run_until_parked();
            let state = player.read_with(cx, |p, _| p.state().clone());
            assert!(!matches!(state, PlaybackState::Failed(_)), "{state:?}");
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "stuck in {state:?}"
            );
            if phase == 0 && state == PlaybackState::Playing {
                player.update(cx, |p, _| p.pause());
                phase = 1;
            } else if phase == 1 && state == PlaybackState::Paused {
                phase = 2;
                player.update(cx, |p, _| p.seek(Duration::from_secs(3)));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        player.read_with(cx, |p, _| {
            assert_eq!(p.state(), &PlaybackState::Paused);
            assert!(p.position().abs_diff(Duration::from_secs(3)) < Duration::from_millis(250));
            let ranges = p.buffered();
            assert_eq!(ranges.len(), 1);
            assert_eq!(ranges[0], Duration::ZERO..p.duration().unwrap());
        });
    }

    #[gpui::test]
    #[ignore = "needs GStreamer and a seekable GPUI_AV_CLIP longer than five seconds"]
    fn paused_file_bursts_keep_the_last_target(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source = Source::file(std::env::var_os("GPUI_AV_CLIP").expect("GPUI_AV_CLIP"));
        let seconds = Duration::from_secs;
        for audio in [false, true] {
            let file = if audio {
                source.clone().audio_only()
            } else {
                source.clone()
            };
            let player = cx.new(|cx| {
                let mut p =
                    VideoPlayer::with_backend(file, Rc::new(crate::GStreamerBackend::new()), cx);
                p.set_muted(true, cx);
                p.pause();
                p
            });
            let events = Rc::new(RefCell::new(Vec::new()));
            let _subscription = cx.update(|cx| {
                cx.subscribe(&player, {
                    let events = events.clone();
                    move |_, event, _| {
                        if let PlayerEvent::Seeked(target) = event {
                            events.borrow_mut().push(*target);
                        }
                    }
                })
            });
            let start = Instant::now();
            for (step, target) in [0, 3, 1].into_iter().enumerate() {
                if step != 0 {
                    player.update(cx, |p, _| {
                        p.seek(Duration::MAX);
                        assert_eq!(Some(p.position()), p.duration());
                        p.seek(seconds(4));
                        p.seek(seconds(target));
                        assert_eq!(p.position(), seconds(target));
                        if step == 2 {
                            p.play();
                        }
                    });
                }
                loop {
                    cx.executor().advance_clock(Duration::from_millis(10));
                    cx.run_until_parked();
                    let ready = player.read_with(cx, |p, _| {
                        assert!(
                            !matches!(p.state(), PlaybackState::Failed(_)),
                            "{:?}",
                            p.state()
                        );
                        if step == 2 {
                            p.state() == &PlaybackState::Playing
                                && p.position() > seconds(1)
                                && p.position() < seconds(2)
                        } else {
                            p.state() == &PlaybackState::Paused
                                && p.position().abs_diff(seconds(target))
                                    < Duration::from_millis(100)
                        }
                    });
                    if ready && events.borrow().len() == step {
                        break;
                    }
                    assert!(
                        start.elapsed() < seconds(10),
                        "step {step}, audio={audio}, events {events:?}"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            assert_eq!(&*events.borrow(), &[seconds(3), seconds(1)]);
            player.update(cx, |p, cx| {
                p.pause();
                p.seek(seconds(2));
                p.close(cx);
            });
            cx.run_until_parked();
            player.read_with(cx, |p, _| assert_eq!(p.state(), &PlaybackState::Closed));
            assert_eq!(events.borrow().len(), 2);
        }
    }

    #[gpui::test]
    #[ignore = "needs GPUI_AV_CAPTION_CLIP generated by E11"]
    fn timed_cue_arrives_during_playback(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let source =
            Source::file(std::env::var_os("GPUI_AV_CAPTION_CLIP").expect("caption fixture"));
        let player = cx.new(|cx| {
            let mut p =
                VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
            p.set_muted(true, cx);
            p.select_text_track(Some(0));
            p.play();
            p
        });
        let start = Instant::now();
        let mut saw_cue = false;
        // Keep GPUI time frozen. After startup, do not even dispatch
        // foreground events until the cue has appeared and expired.
        // Reading the clock and caption must suffice between bus wakes.
        loop {
            cx.run_until_parked();
            if player.read_with(cx, |p, _| p.state() == &PlaybackState::Playing) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
        loop {
            let (position, cue) = player.read_with(cx, |p, _| {
                assert!(
                    !matches!(p.state(), PlaybackState::Failed(_)),
                    "{:?}",
                    p.state()
                );
                (p.position(), p.text())
            });
            if let Some(cue) = cue {
                assert_eq!(cue.as_ref(), "Orchard");
                assert!(position >= Duration::from_millis(490));
                saw_cue = true;
            } else if position > Duration::from_millis(1750) {
                assert!(saw_cue, "missed timed cue");
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[gpui::test]
    #[ignore = "needs GStreamer 1.14+"]
    fn missing_file_reports_failure_without_advancing_the_timer(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let path = std::env::temp_dir().join(format!("gpui-av-absent-{}.mp4", std::process::id()));
        assert!(!path.exists());
        let player = cx.new(|cx| {
            let mut p = VideoPlayer::with_backend(
                Source::file(path),
                Rc::new(crate::GStreamerBackend::new()),
                cx,
            );
            p.play();
            p
        });
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if player.read_with(cx, |p, _| matches!(p.state(), PlaybackState::Failed(_))) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "missing failure event"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
