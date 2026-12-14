//! A `playbin` whose video ends in an `appsink` that hands out BGRA
//! frames as GPUI images, and the safe calls the session makes on it.

use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::ops::Range;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::RenderImage;
use gpui_av::{
    ColorInfo, ColorMatrix, ColorRange, Error, ErrorKind, Rotation, Track, TrackKind,
    TransferFunction,
};
use image::{Frame as ImageFrame, RgbaImage};

use crate::ffi::{self, Api, GstMessage};

/// Bound both the text appsink and the session's recent cue history.
pub(crate) const CUE_LIMIT: c_uint = 8;
const DEFERRED_SELECTION: (u32, u32, u32) = (1, 28, 0);

mod diagnostics;
#[cfg(any(target_os = "linux", feature = "short-queue"))]
mod queue;
#[cfg(all(target_os = "linux", feature = "deferred-stop"))]
mod stop;

/// Convert on the streaming thread for small AVC frames. Larger or
/// unknown streams keep automatic parallelism. Both branches apply the
/// same rotation tags, clock and backpressure policy.
fn video_sink(serial: bool, planar: bool) -> String {
    let threads = u8::from(serial);
    let formats = if planar {
        // Limited-range BT.601 (including SMPTE 170M with BT.709
        // transfer) and BT.709. BGRA remains available at renegotiation.
        r#""video/x-raw,format=I420,interlace-mode=progressive,colorimetry=(string){bt601,2:4:5:4,bt709};video/x-raw,format=BGRA""#
    } else {
        "video/x-raw,format=BGRA"
    };
    format!(
        "videoflip video-direction=auto ! videoconvert n-threads={threads} \
        ! appsink name=sink caps={formats} sync=true qos=true \
        max-lateness=20000000 enable-last-sample=false max-buffers=1 drop=true"
    )
}

/// Only the latest sample survives when the element isn't mounted.
pub(crate) struct Frame {
    pub pts: Option<Duration>,
    picture: Picture,
}

enum Picture {
    Ready(Arc<RenderImage>),
    Deferred(Sample),
}

/// One owned reference from appsink. Never store a mapped buffer.
struct Sample {
    api: &'static Api,
    raw: *mut c_void,
}

// SAFETY: GstSample is a refcounted, thread-safe mini-object. We only
// transfer an owned, immutable reference. No borrowed data escapes.
unsafe impl Send for Sample {}

impl Drop for Sample {
    fn drop(&mut self) {
        // SAFETY: pull_sample or pull_preroll transferred this reference.
        unsafe { (self.api.gst.gst_mini_object_unref)(self.raw) }
    }
}

impl Sample {
    fn copy(&self, shared: &Shared) -> Option<Arc<RenderImage>> {
        let started = std::time::Instant::now();
        // SAFETY: self holds the reference through mapping and unmapping.
        let picture = unsafe { copy_frame(self.api, self.raw, shared) }?;
        shared
            .copy_nanos
            .fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        shared.copies.fetch_add(1, Ordering::Relaxed);
        Some(picture)
    }
}

impl Frame {
    pub fn into_picture(self, shared: &Shared) -> Option<Arc<RenderImage>> {
        match self.picture {
            Picture::Ready(image) => Some(image),
            Picture::Deferred(sample) => sample.copy(shared),
        }
    }
}

/// Count each superseded picture at replacement time. A reader need
/// not wait for the next paint, which may be after a long absence.
#[derive(Default)]
pub(crate) struct Replacements {
    pub dropped: AtomicU64,
    pub copy_failures: AtomicU64,
    pub unmounted: AtomicU64,
}

impl Replacements {
    fn record(&self, old: Option<Duration>, new: Option<Duration>, both_unmounted: bool) {
        // A preroll can arrive again with the same presentation time.
        if old.is_some() && old == new {
            return;
        }
        let counter = if both_unmounted {
            &self.unmounted
        } else {
            &self.dropped
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

/// Keep the handoff and its timestamp under the same lock. A ready
/// picture cannot fail to map on the UI thread. A deferred one can.
#[derive(Default)]
pub(crate) struct Inbox {
    pub pending: Option<Frame>,
    accepted: Option<Duration>,
}

impl Inbox {
    pub fn take(&mut self) -> Option<Frame> {
        let frame = self.pending.take()?;
        self.accepted = match &frame.picture {
            Picture::Ready(_) => frame.pts,
            Picture::Deferred(_) => None,
        };
        Some(frame)
    }

    fn already_shown(&self, pts: Duration) -> bool {
        self.pending.is_none() && self.accepted == Some(pts)
    }
}

/// Shared between the appsink's callbacks and the session.
pub(crate) struct Shared {
    events: gpui_av::EventSink,
    pub latest: Mutex<Inbox>,
    pub replacements: Replacements,
    #[cfg(feature = "planar")]
    converter: Mutex<Option<Box<crate::planar::Converter>>>,
    /// A hint only. Either representation is valid if mounting races a sample.
    pub mounts: AtomicUsize,
    /// Time spent copying frames out of GStreamer, and how many, for the
    /// copy cost in E2.
    pub copy_nanos: AtomicU64,
    pub copies: AtomicU64,
    /// The presentation time of the newest frame, in nanoseconds plus one
    /// (0: none yet).
    last_pts: AtomicU64,
    /// The video branch reached its end.
    pub video_ended: AtomicBool,
}

impl Shared {
    /// The presentation time of the newest frame the sink took.
    pub fn last_pts(&self) -> Option<Duration> {
        match self.last_pts.load(Ordering::Acquire) {
            0 => None,
            nanos => Some(Duration::from_nanos(nanos - 1)),
        }
    }
}

/// One GStreamer object reference, released on drop.
struct Object(*mut c_void);

/// Block both inputs while old samples drain, letting flush events through.
struct BlockedPad {
    api: &'static Api,
    pad: Object,
    id: std::ffi::c_ulong,
}

impl BlockedPad {
    fn new(api: &'static Api, pad: Object) -> Option<Self> {
        // GST_PAD_PROBE_TYPE_BLOCK_DOWNSTREAM excludes flush events.
        const BLOCK_DOWNSTREAM: c_uint = (1 << 1) | (1 << 4) | (1 << 5) | (1 << 6);
        // SAFETY: the callback needs no session data and the pad stays alive.
        let id = unsafe {
            (api.gst.gst_pad_add_probe)(pad.0, BLOCK_DOWNSTREAM, hold_audio, ptr::null_mut(), None)
        };
        if id == 0 {
            return None;
        }
        Some(Self { api, pad, id })
    }
}

impl Drop for BlockedPad {
    fn drop(&mut self) {
        // SAFETY: this guard owns the probe and holds the pad alive.
        unsafe { (self.api.gst.gst_pad_remove_probe)(self.pad.0, self.id) }
    }
}

pub(crate) struct AudioSwitch {
    selector: Object,
    target: BlockedPad,
    _previous: BlockedPad,
}

impl AudioSwitch {
    pub fn activate(self) {
        // SAFETY: both inputs belong to this selector and remain blocked
        // until after the property change. The selector notifies playbin.
        unsafe {
            (self.target.api.gobject.g_object_set)(
                self.selector.0,
                c"active-pad".as_ptr(),
                self.target.pad.0,
                ptr::null::<c_void>(),
            );
        }
    }
}

unsafe extern "C" fn hold_audio(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> c_int {
    1 // GST_PAD_PROBE_OK keeps the blocking probe installed.
}

impl Drop for Object {
    fn drop(&mut self) {
        if let Ok(api) = ffi::api() {
            // SAFETY: we own one reference.
            unsafe { (api.gst.gst_object_unref)(self.0) };
        }
    }
}

/// A message popped from the bus, released on drop.
pub(crate) struct Message<'a> {
    api: &'a Api,
    raw: *mut GstMessage,
}

impl Drop for Message<'_> {
    fn drop(&mut self) {
        // SAFETY: we own the message.
        unsafe { (self.api.gst.gst_mini_object_unref)(self.raw.cast()) };
    }
}

/// Each stage reports its own cumulative count since the last flush.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VideoStage {
    Decoder,
    Flip,
    Convert,
    Sink,
}

/// What a bus message means to the session.
pub(crate) enum Event {
    Eos,
    Error(Error),
    /// The orientation tag of the video.
    Rotation(Rotation),
    Buffering(i32),
    /// The pipeline itself reached this state.
    State(c_int),
    AsyncDone,
    DurationChanged,
    TrackChanged,
    ClockLost,
    /// GStreamer lacks a plugin for part of the media: its name, and
    /// whether the part is the picture or the sound.
    MissingPlugin {
        name: String,
        essential: bool,
    },
    VideoDropped(VideoStage, u64),
    Other,
}

pub(crate) struct Pipeline {
    api: &'static Api,
    playbin: *mut c_void,
    bus: *mut c_void,
    sink: Option<Object>,
    pub shared: Arc<Shared>,
    /// A local file: all of it is there to play.
    pub(crate) local: bool,
    /// Where playbin sends the selected text track.
    text_sink: Option<Object>,
    /// The colour put in place of the decoder's, when the bin sets one.
    colour: Option<ColorInfo>,
}

pub(crate) enum VideoHint {
    Mp4(gpui_av_remux::Mp4VideoInfo),
    MatroskaAvc(u32, u32, Duration),
}

/// Runtime policy is per source. Cargo features can still enable each
/// optimization independently for a whole application.
pub(crate) fn compact_file(source: &gpui_av::Source) -> bool {
    cfg!(target_os = "linux")
        && source.prefers_low_memory()
        && source.path().is_some()
        && !source.is_audio_only()
}

impl VideoHint {
    fn serial(&self) -> bool {
        match self {
            Self::Mp4(info) => small_avc(*info),
            Self::MatroskaAvc(w, h, period) => {
                (1..=720 * 576).contains(&(u64::from(*w) * u64::from(*h)))
                    && *period >= Duration::from_nanos(33_333_333)
            }
        }
    }
}

impl Pipeline {
    /// Builds the pipeline without starting it. Only the proxy handles credentials.
    /// `colorimetry` (GStreamer's text for it), when given, replaces what
    /// the decoder says, before the frames are converted.
    pub fn new(
        api: &'static Api,
        uri: &str,
        source: &gpui_av::Source,
        proxy: Option<&gpui_av_remux::HlsProxy>,
        hint: Option<VideoHint>,
        events: gpui_av::EventSink,
    ) -> Result<Self, Error> {
        let audio_only = source.is_audio_only();
        let uri = proxy.map_or(uri, |proxy| proxy.url());
        let serial_decode = hint.as_ref().is_some_and(VideoHint::serial);
        let video = match hint {
            Some(VideoHint::Mp4(info)) => Some(info),
            _ => None,
        };
        // E53: Matroska only needs the decoder limit for the memory
        // saving. Keep conversion, queue and color policy MP4-specific.
        let serial = serial_decode && video.is_some();
        // GStreamer 1.24 loses the MP4 full-range flag. Preserve the
        // existing caps correction from the same metadata scan.
        let colour_override = video
            .and_then(|v| v.colour)
            .filter(|c| c.full_range)
            .and_then(|c| ffi::colorimetry_from_iso(api, c.primaries, c.transfer, c.matrix, true));
        let colorimetry = colour_override.as_deref();
        let local = uri.starts_with("file:");
        let uri = c_string(uri)?;
        let gst = &api.gst;
        let gobject = &api.gobject;
        // SAFETY: plain GStreamer construction calls with valid strings; every
        // pointer is checked before use, and each reference has one owner.
        unsafe {
            let playbin = (gst.gst_element_factory_make)(c"playbin".as_ptr(), ptr::null());
            if playbin.is_null() {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "GStreamer has no playbin: install its base plugins",
                ));
            }
            let playbin = (gst.gst_object_ref_sink)(playbin);
            let playbin_ref = Object(playbin);
            // The E30 test process inherits a private PCM output fd.
            #[cfg(all(test, target_os = "linux"))]
            if let Ok(value) = std::env::var("GPUI_AV_PCM_FD") {
                let fd = value.parse::<c_int>().unwrap();
                assert!(fd >= 3);
                let description = c_string(&format!(
                    "audioconvert ! audioresample ! audio/x-raw,format=S16LE,rate=44100,channels=1 ! fdsink sync=true fd={fd}"
                ))?;
                let capture =
                    (gst.gst_parse_bin_from_description)(description.as_ptr(), 1, ptr::null_mut());
                assert!(!capture.is_null());
                (gobject.g_object_set)(
                    playbin,
                    c"audio-sink".as_ptr(),
                    capture,
                    ptr::null::<c_void>(),
                );
            }
            let stats = std::env::var_os("GPUI_AV_GSTREAMER_STATS").is_some();
            if stats {
                diagnostics::watch_decoders(api, playbin);
            }

            #[cfg(any(target_os = "linux", feature = "short-queue"))]
            if serial
                && local
                && !audio_only
                && (cfg!(feature = "short-queue") || compact_file(source))
            {
                queue::watch(api, playbin);
            }
            if serial_decode {
                (gobject.g_signal_connect_data)(
                    playbin,
                    c"element-setup".as_ptr(),
                    configure_small_avc as *mut c_void,
                    ptr::null_mut(),
                    None,
                    0,
                );
            }

            let (sink, colour) = if audio_only {
                // playbin otherwise probes display devices to discover what
                // compressed formats they accept, even with VIDEO disabled.
                let discard = (gst.gst_element_factory_make)(c"fakesink".as_ptr(), ptr::null());
                if discard.is_null() {
                    return Err(Error::new(
                        ErrorKind::Unsupported,
                        "GStreamer has no fakesink",
                    ));
                }
                (gobject.g_object_set)(
                    playbin,
                    c"video-sink".as_ptr(),
                    discard,
                    ptr::null::<c_void>(),
                );
                (gobject.g_signal_connect_data)(
                    playbin,
                    c"element-setup".as_ptr(),
                    configure_audio_only as *mut c_void,
                    ptr::null_mut(),
                    None,
                    0,
                );
                (None, None)
            } else {
                let mut error = ptr::null_mut();
                #[cfg(feature = "planar")]
                let planar = cfg!(all(target_os = "linux", target_pointer_width = "64"))
                    && serial
                    && api.video.is_some()
                    && video.and_then(|v| v.colour).is_none_or(planar_colour);
                #[cfg(not(feature = "planar"))]
                let planar = false;
                let sink_description = video_sink(serial, planar);
                // capssetter is in plugins-good; without it, the decoder's
                // colorimetry stands.
                let mut colour = None;
                let bin = colorimetry
                    .and_then(|colorimetry| {
                        let description = c_string(&format!(
                            "capssetter caps=\"video/x-raw,colorimetry=(string){colorimetry}\" ! {sink_description}"
                        ))
                        .ok()?;
                        let mut ignored = ptr::null_mut();
                        let bin = (gst.gst_parse_bin_from_description)(
                            description.as_ptr(),
                            1,
                            &mut ignored,
                        );
                        ffi::take_error(&api.glib, ignored);
                        colour = (!bin.is_null()).then(|| parse_colorimetry(colorimetry));
                        (!bin.is_null()).then_some(bin)
                    })
                    .unwrap_or(ptr::null_mut());
                let bin = if bin.is_null() {
                    let description = c_string(&sink_description)?;
                    (gst.gst_parse_bin_from_description)(description.as_ptr(), 1, &mut error)
                } else {
                    bin
                };
                if bin.is_null() {
                    let message = ffi::take_error(&api.glib, error)
                        .map(|(_, _, message)| message)
                        .unwrap_or_default();
                    return Err(Error::new(
                        ErrorKind::Unsupported,
                        format!("GStreamer cannot build the video branch: {message}"),
                    ));
                }
                let sink = Object((gst.gst_bin_get_by_name)(bin, c"sink".as_ptr()));
                if stats && !sink.0.is_null() {
                    diagnostics::watch_pad(
                        api,
                        sink.0,
                        c"sink",
                        if planar {
                            "appsink-i420-or-bgra"
                        } else {
                            "appsink-bgra"
                        },
                    );
                }
                // Takes the bin's floating reference.
                (gobject.g_object_set)(playbin, c"video-sink".as_ptr(), bin, ptr::null::<c_void>());
                (Some(sink), colour)
            };
            let mut flags: c_uint = 0;
            (gobject.g_object_get)(
                playbin,
                c"flags".as_ptr(),
                &mut flags,
                ptr::null::<c_void>(),
            );
            (gobject.g_object_set)(
                playbin,
                c"flags".as_ptr(),
                // Text goes to our own sink (below), never burned into
                // the picture; the session shows it only once chosen.
                if audio_only {
                    flags & !(ffi::GST_PLAY_FLAG_VIDEO | ffi::GST_PLAY_FLAG_TEXT)
                } else {
                    // We never adjust brightness, contrast, hue or saturation.
                    // Avoid playbin's extra converter and videobalance.
                    (flags & !ffi::GST_PLAY_FLAG_SOFT_COLORBALANCE)
                        | ffi::GST_PLAY_FLAG_NATIVE_VIDEO
                        | ffi::GST_PLAY_FLAG_TEXT
                },
                ptr::null::<c_void>(),
            );
            let text_sink = if audio_only {
                ptr::null_mut()
            } else {
                (gst.gst_element_factory_make)(c"appsink".as_ptr(), ptr::null())
            };
            let text_sink = (!text_sink.is_null()).then(|| {
                let text_sink = Object((gst.gst_object_ref_sink)(text_sink));
                // Keep only the latest few cues if nobody reads them.
                (gobject.g_object_set)(
                    text_sink.0,
                    c"max-buffers".as_ptr(),
                    CUE_LIMIT,
                    c"drop".as_ptr(),
                    1 as c_int,
                    ptr::null::<c_void>(),
                );
                (gobject.g_object_set)(
                    playbin,
                    c"text-sink".as_ptr(),
                    text_sink.0,
                    ptr::null::<c_void>(),
                );
                text_sink
            });
            (gobject.g_object_set)(
                playbin,
                c"uri".as_ptr(),
                uri.as_ptr(),
                ptr::null::<c_void>(),
            );

            if proxy.is_some() {
                let data = Box::into_raw(Box::new(uri.clone()));
                (gobject.g_signal_connect_data)(
                    playbin,
                    c"element-setup".as_ptr(),
                    on_source_setup as *mut c_void,
                    data as *mut c_void,
                    Some(release_setup),
                    0,
                );
            }

            let shared = Arc::new(Shared {
                events,
                latest: Mutex::default(),
                replacements: Replacements::default(),
                #[cfg(feature = "planar")]
                converter: Mutex::default(),
                mounts: AtomicUsize::new(0),
                copy_nanos: AtomicU64::new(0),
                copies: AtomicU64::new(0),
                last_pts: AtomicU64::new(0),
                video_ended: AtomicBool::new(false),
            });
            if let Some(sink) = &sink {
                let callbacks = ffi::GstAppSinkCallbacks {
                    eos: Some(on_eos),
                    new_preroll: Some(on_preroll),
                    new_sample: Some(on_sample),
                    reserved: [ptr::null_mut(); 4],
                };
                (api.app.gst_app_sink_set_callbacks)(
                    sink.0,
                    &callbacks,
                    Arc::into_raw(shared.clone()) as *mut c_void,
                    Some(release_shared),
                );
            }

            // Since 1.28 the selector commits the new pad on a streaming
            // thread. Get the confirmed choice on the regular bus even
            // when a local audio session has no timer. The element owns
            // the watches. Neither callback captures a Rust value.
            if api.version >= DEFERRED_SELECTION {
                for property in [c"current-audio", c"current-text"] {
                    (gst.gst_element_add_property_notify_watch)(playbin, property.as_ptr(), 0);
                }
            }
            let bus = (gst.gst_element_get_bus)(playbin);
            std::mem::forget(playbin_ref);
            Ok(Self {
                api,
                playbin,
                bus,
                sink,
                shared,
                local,
                text_sink,
                colour,
            })
        }
    }

    /// Asks for a state; returns false when GStreamer refused at once.
    pub fn set_state(&self, state: c_int) -> bool {
        // SAFETY: a valid element.
        let result = unsafe { (self.api.gst.gst_element_set_state)(self.playbin, state) };
        result != ffi::GST_STATE_CHANGE_FAILURE
    }

    pub fn seek(&self, position: Duration) -> bool {
        let nanos = i64::try_from(position.as_nanos()).unwrap_or(i64::MAX);
        // SAFETY: a valid element.
        unsafe {
            (self.api.gst.gst_element_seek_simple)(
                self.playbin,
                ffi::GST_FORMAT_TIME,
                ffi::GST_SEEK_FLAG_FLUSH | ffi::GST_SEEK_FLAG_ACCURATE,
                nanos,
            ) != 0
        }
    }

    pub fn position(&self) -> Option<Duration> {
        let mut nanos = 0i64;
        // SAFETY: a valid element and out parameter.
        let known = unsafe {
            (self.api.gst.gst_element_query_position)(
                self.playbin,
                ffi::GST_FORMAT_TIME,
                &mut nanos,
            )
        };
        (known != 0 && nanos >= 0).then(|| Duration::from_nanos(nanos as u64))
    }

    pub fn duration(&self) -> Option<Duration> {
        let mut nanos = 0i64;
        // SAFETY: a valid element and out parameter.
        let known = unsafe {
            (self.api.gst.gst_element_query_duration)(
                self.playbin,
                ffi::GST_FORMAT_TIME,
                &mut nanos,
            )
        };
        (known != 0 && nanos >= 0).then(|| Duration::from_nanos(nanos as u64))
    }

    /// The stretches that can play without waiting for the network: all
    /// of a local file, otherwise what playbin's buffering query reports
    /// (time ranges, or percentages of `duration`).
    pub fn buffered(&self, reported_duration: Option<Duration>) -> Vec<Range<Duration>> {
        if self.local {
            // A transport can ask on every paint. Avoid a synchronous query
            // through the graph when we already know the whole file range.
            return reported_duration
                .or_else(|| self.duration())
                .map(|end| vec![Duration::ZERO..end])
                .unwrap_or_default();
        }
        let Some(duration) = self.duration() else {
            return Vec::new();
        };
        let gst = &self.api.gst;
        // SAFETY: a new query we own and free; a valid element; plain out
        // parameters, read only for indices the query says it has.
        unsafe {
            let query = (gst.gst_query_new_buffering)(ffi::GST_FORMAT_PERCENT);
            if query.is_null() {
                return Vec::new();
            }
            let mut ranges = Vec::new();
            if (gst.gst_element_query)(self.playbin, query) != 0 {
                let mut format = 0;
                let (mut start, mut stop, mut total) = (0i64, 0i64, 0i64);
                (gst.gst_query_parse_buffering_range)(
                    query,
                    &mut format,
                    &mut start,
                    &mut stop,
                    &mut total,
                );
                for index in 0..(gst.gst_query_get_n_buffering_ranges)(query) {
                    let (mut start, mut stop) = (0i64, 0i64);
                    if (gst.gst_query_parse_nth_buffering_range)(
                        query, index, &mut start, &mut stop,
                    ) != 0
                        && let Some(range) = to_time(format, start, stop, duration)
                    {
                        ranges.push(range);
                    }
                }
                // An element that keeps one range reports it only here.
                if ranges.is_empty()
                    && let Some(range) = to_time(format, start, stop, duration)
                {
                    ranges.push(range);
                }
            }
            (gst.gst_mini_object_unref)(query);
            ranges
        }
    }

    pub fn set_volume(&self, volume: f32) {
        let volume = f64::from(volume.clamp(0.0, 1.0));
        // SAFETY: playbin's `volume` is a gdouble.
        unsafe {
            (self.api.gobject.g_object_set)(
                self.playbin,
                c"volume".as_ptr(),
                volume,
                ptr::null::<c_void>(),
            )
        };
    }

    pub fn set_muted(&self, muted: bool) {
        // SAFETY: playbin's `mute` is a gboolean.
        unsafe {
            (self.api.gobject.g_object_set)(
                self.playbin,
                c"mute".as_ptr(),
                c_int::from(muted),
                ptr::null::<c_void>(),
            )
        };
    }

    fn int_property(&self, name: &std::ffi::CStr) -> i32 {
        let mut value: c_int = 0;
        // SAFETY: `name` is an int property of playbin.
        unsafe {
            (self.api.gobject.g_object_get)(
                self.playbin,
                name.as_ptr(),
                &mut value,
                ptr::null::<c_void>(),
            )
        };
        value
    }

    pub fn video_streams(&self) -> i32 {
        if self.sink.is_some() {
            self.int_property(c"n-video")
        } else {
            0
        }
    }

    pub fn deferred_selection(&self) -> bool {
        self.api.version >= DEFERRED_SELECTION
    }

    pub fn audio_streams(&self) -> i32 {
        self.int_property(c"n-audio")
    }

    fn set_int_property(&self, name: &std::ffi::CStr, value: c_int) {
        // SAFETY: `name` is an int property of playbin.
        unsafe {
            (self.api.gobject.g_object_set)(
                self.playbin,
                name.as_ptr(),
                value,
                ptr::null::<c_void>(),
            )
        };
    }

    /// The audio and text tracks, with the language and title tags
    /// playbin collected for each.
    pub fn tracks(&self) -> Vec<Track> {
        let mut tracks = Vec::new();
        for (kind, count, signal) in [
            (TrackKind::Audio, c"n-audio", c"get-audio-tags"),
            (TrackKind::Text, c"n-text", c"get-text-tags"),
        ] {
            if kind == TrackKind::Text && self.sink.is_none() {
                continue;
            }
            for index in 0..self.int_property(count).max(0) {
                let mut track = Track::new(kind, index as usize);
                let mut list: *mut c_void = ptr::null_mut();
                // SAFETY: the signal returns a tag list we own, or null;
                // `tag` releases it.
                unsafe {
                    (self.api.gobject.g_signal_emit_by_name)(
                        self.playbin,
                        signal.as_ptr(),
                        index,
                        &mut list,
                    );
                    if !list.is_null() {
                        track.language = self.tag(list, c"language-code");
                        track.title = self.tag(list, c"title");
                        (self.api.gst.gst_mini_object_unref)(list);
                    }
                }
                tracks.push(track);
            }
        }
        tracks
    }

    /// # Safety
    /// `list` must be a valid tag list.
    unsafe fn tag(&self, list: *mut c_void, name: &std::ffi::CStr) -> Option<String> {
        // SAFETY: per the contract; the string is ours to free.
        unsafe {
            let mut value: *mut c_char = ptr::null_mut();
            let found =
                (self.api.gst.gst_tag_list_get_string)(list, name.as_ptr(), &mut value) != 0;
            let text = ffi::string(value);
            (self.api.glib.g_free)(value.cast());
            text.filter(|text| found && !text.is_empty())
        }
    }

    /// The audio track playing, when there is one.
    pub fn audio_track(&self) -> Option<usize> {
        usize::try_from(self.int_property(c"current-audio")).ok()
    }

    /// The text track playbin sends to the text sink.
    pub fn text_track(&self) -> Option<usize> {
        usize::try_from(self.int_property(c"current-text")).ok()
    }

    /// The next cue the text sink has, if any: its text (markup removed),
    /// start and end.
    pub fn take_cue(&self, preroll: bool) -> Option<(String, Option<Duration>, Option<Duration>)> {
        let sink = self.text_sink.as_ref()?;
        let gst = &self.api.gst;
        // SAFETY: a valid appsink; the sample and its buffer are ours until
        // unreferenced, and the mapped bytes are read only while mapped.
        unsafe {
            let sample = if preroll {
                (self.api.app.gst_app_sink_try_pull_preroll)(sink.0, 0)
            } else {
                (self.api.app.gst_app_sink_try_pull_sample)(sink.0, 0)
            };
            if sample.is_null() {
                return None;
            }
            let buffer = (gst.gst_sample_get_buffer)(sample);
            let mut cue = None;
            if !buffer.is_null() {
                let time = |value: u64| {
                    (value != ffi::GST_CLOCK_TIME_NONE).then(|| Duration::from_nanos(value))
                };
                let start = time((*buffer).pts);
                let end = start
                    .zip(time((*buffer).duration))
                    .map(|(start, length)| start + length);
                let mut map = std::mem::zeroed::<ffi::GstMapInfo>();
                if (gst.gst_buffer_map)(buffer, &mut map, ffi::GST_MAP_READ) != 0 {
                    let bytes = std::slice::from_raw_parts(map.data, map.size);
                    let text = strip_markup(&String::from_utf8_lossy(bytes));
                    (gst.gst_buffer_unmap)(buffer, &mut map);
                    cue = Some((text, start, end));
                }
            }
            (gst.gst_mini_object_unref)(sample);
            cue
        }
    }

    fn audio_pad(&self, index: usize) -> Option<Object> {
        let index = c_int::try_from(index).ok()?;
        let mut raw: *mut c_void = ptr::null_mut();
        // SAFETY: playbin's get-audio-pad returns a full reference or null.
        unsafe {
            (self.api.gobject.g_signal_emit_by_name)(
                self.playbin,
                c"get-audio-pad".as_ptr(),
                index,
                &mut raw,
            );
        }
        if raw.is_null() {
            None
        } else {
            Some(Object(raw))
        }
    }

    pub fn prepare_audio_switch(&self, index: usize) -> Option<AudioSwitch> {
        let current = self.audio_track()?;
        if current == index {
            return None;
        }
        let previous = self.audio_pad(current)?;
        let target = self.audio_pad(index)?;
        let parent = |pad: &Object| {
            // SAFETY: the pad is live and the returned parent is referenced.
            let raw = unsafe { (self.api.gst.gst_pad_get_parent_element)(pad.0) };
            if raw.is_null() {
                None
            } else {
                Some(Object(raw))
            }
        };
        let selector = parent(&target)?;
        // SAFETY: selector owns a live GObject reference.
        let name = unsafe { ffi::string((self.api.gobject.g_type_name_from_instance)(selector.0)) };
        if name.as_deref() != Some("GstInputSelector") || parent(&previous)?.0 != selector.0 {
            return None;
        }
        Some(AudioSwitch {
            selector,
            target: BlockedPad::new(self.api, target)?,
            _previous: BlockedPad::new(self.api, previous)?,
        })
    }

    pub fn has_text_track(&self, index: usize) -> bool {
        self.text_sink.is_some() && index < self.int_property(c"n-text").max(0) as usize
    }

    /// Reject unavailable tracks before changing the session's display state.
    pub fn select_track(&self, kind: TrackKind, index: usize) -> bool {
        let (count, current) = match kind {
            TrackKind::Audio => (c"n-audio", c"current-audio"),
            TrackKind::Text if self.text_sink.is_some() => (c"n-text", c"current-text"),
            _ => return false,
        };
        let Ok(index) = c_int::try_from(index) else {
            return false;
        };
        if index >= self.int_property(count) {
            return false;
        }
        if index != self.int_property(current) {
            self.set_int_property(current, index);
        }
        true
    }

    /// The size of the frames the sink gets (upright), with the pixel
    /// aspect ratio applied.
    pub fn display_size(&self) -> Option<(u32, u32)> {
        // SAFETY: a valid element; the pad and caps references are ours.
        unsafe {
            let caps = self.pad_caps(self.sink.as_ref()?.0, c"sink")?;
            self.caps_size(caps.raw)
        }
    }

    /// The decoder's colour description, from the caps playbin's first
    /// video stream arrives with.
    pub fn color(&self) -> ColorInfo {
        if let Some(colour) = self.colour {
            return colour;
        }
        // SAFETY: `get-video-pad` returns a pad reference we own (or null).
        unsafe {
            let mut pad: *mut c_void = ptr::null_mut();
            (self.api.gobject.g_signal_emit_by_name)(
                self.playbin,
                c"get-video-pad".as_ptr(),
                0 as c_int,
                &mut pad,
            );
            if pad.is_null() {
                return ColorInfo::default();
            }
            let pad = Object(pad);
            let caps = (self.api.gst.gst_pad_get_current_caps)(pad.0);
            if caps.is_null() {
                return ColorInfo::default();
            }
            let caps = Caps {
                api: self.api,
                raw: caps,
            };
            let structure = (self.api.gst.gst_caps_get_structure)(caps.raw, 0);
            let colorimetry = ffi::string((self.api.gst.gst_structure_get_string)(
                structure,
                c"colorimetry".as_ptr(),
            ));
            colorimetry
                .as_deref()
                .map(parse_colorimetry)
                .unwrap_or_default()
        }
    }

    /// The rotation tag of the first video stream, from the tags playbin
    /// collected for it.
    pub fn video_rotation(&self) -> Option<Rotation> {
        let mut list: *mut c_void = ptr::null_mut();
        // SAFETY: `get-video-tags` returns a tag list we own, or null.
        unsafe {
            (self.api.gobject.g_signal_emit_by_name)(
                self.playbin,
                c"get-video-tags".as_ptr(),
                0 as c_int,
                &mut list,
            );
            self.take_orientation(list)
        }
    }

    /// Reads the orientation tag from a tag list and releases the list.
    ///
    /// # Safety
    /// `list` must be null or a tag list the caller owns.
    unsafe fn take_orientation(&self, list: *mut c_void) -> Option<Rotation> {
        if list.is_null() {
            return None;
        }
        let api = self.api;
        // SAFETY: per the contract; the string is ours to free.
        unsafe {
            let mut value: *mut c_char = ptr::null_mut();
            let found =
                (api.gst.gst_tag_list_get_string)(list, c"image-orientation".as_ptr(), &mut value)
                    != 0;
            let orientation = ffi::string(value);
            (api.glib.g_free)(value.cast());
            (api.gst.gst_mini_object_unref)(list);
            orientation
                .filter(|_| found)
                .as_deref()
                .map(parse_orientation)
        }
    }

    /// # Safety
    /// `element` must be a valid element.
    unsafe fn pad_caps(&self, element: *mut c_void, name: &std::ffi::CStr) -> Option<Caps> {
        // SAFETY: per the contract; references are released by their owners.
        unsafe {
            let pad = (self.api.gst.gst_element_get_static_pad)(element, name.as_ptr());
            if pad.is_null() {
                return None;
            }
            let pad = Object(pad);
            let caps = (self.api.gst.gst_pad_get_current_caps)(pad.0);
            (!caps.is_null()).then(|| Caps {
                api: self.api,
                raw: caps,
            })
        }
    }

    /// # Safety
    /// `caps` must be valid caps.
    unsafe fn caps_size(&self, caps: *mut c_void) -> Option<(u32, u32)> {
        let gst = &self.api.gst;
        // SAFETY: per the contract.
        unsafe {
            let structure = (gst.gst_caps_get_structure)(caps, 0);
            let (mut width, mut height) = (0, 0);
            if (gst.gst_structure_get_int)(structure, c"width".as_ptr(), &mut width) == 0
                || (gst.gst_structure_get_int)(structure, c"height".as_ptr(), &mut height) == 0
            {
                return None;
            }
            let (mut numerator, mut denominator) = (1, 1);
            (gst.gst_structure_get_fraction)(
                structure,
                c"pixel-aspect-ratio".as_ptr(),
                &mut numerator,
                &mut denominator,
            );
            Some(display_size(width, height, numerator, denominator))
        }
    }

    /// Local audio-only sessions have no caption or video callbacks
    /// that need to be checked independently of the bus.
    #[cfg(target_os = "linux")]
    pub fn local_audio_only(&self) -> bool {
        self.local && self.sink.is_none() && self.text_sink.is_none()
    }

    /// Watch readiness only. GStreamer owns the descriptor and drains
    /// notifications itself in gst_bus_pop. Never read or change its flags.
    #[cfg(target_os = "linux")]
    pub fn bus_signal(&self) -> Option<async_io::Async<std::os::fd::OwnedFd>> {
        use std::os::fd::BorrowedFd;
        let api = self.api.bus_poll.as_ref()?;
        let mut signal = ffi::GPollFD {
            fd: -1,
            events: 0,
            revents: 0,
        };
        // SAFETY: the pipeline retains its bus for the duration of this call.
        unsafe { (api.gst_bus_get_pollfd)(self.bus, &mut signal) };
        if signal.fd < 0 {
            return None;
        }
        // SAFETY: the bus outlives this borrow. The watcher owns a duplicate.
        let fd = unsafe { BorrowedFd::borrow_raw(signal.fd) }
            .try_clone_to_owned()
            .ok()?;
        async_io::Async::new_nonblocking(fd).ok()
    }

    /// The next message on the bus, if any.
    pub fn pop(&self) -> Option<Message<'static>> {
        // SAFETY: a valid bus; the message reference is ours.
        let raw = unsafe { (self.api.gst.gst_bus_pop)(self.bus) };
        (!raw.is_null()).then(|| Message { api: self.api, raw })
    }

    /// What a message means, for messages about this pipeline.
    pub fn read(&self, message: &Message) -> Event {
        let api = self.api;
        let gst = &api.gst;
        let raw = message.raw;
        // SAFETY: a valid message; every out value is released as GStreamer
        // documents.
        unsafe {
            let kind = (*raw).type_;
            let source = (*raw).src;
            match kind {
                ffi::GST_MESSAGE_EOS => Event::Eos,
                ffi::GST_MESSAGE_ERROR => {
                    let (mut error, mut debug) = (ptr::null_mut(), ptr::null_mut());
                    (gst.gst_message_parse_error)(raw, &mut error, &mut debug);
                    let debug_text = ffi::string(debug);
                    (api.glib.g_free)(debug.cast());
                    let (domain, code, text) = ffi::take_error(&api.glib, error)
                        .unwrap_or_else(|| (String::new(), 0, "GStreamer failed".into()));
                    Event::Error(crate::errors::map(
                        &domain,
                        code,
                        &text,
                        debug_text.as_deref(),
                    ))
                }
                ffi::GST_MESSAGE_TAG => {
                    let mut list = ptr::null_mut();
                    (gst.gst_message_parse_tag)(raw, &mut list);
                    match self.take_orientation(list) {
                        Some(rotation) => Event::Rotation(rotation),
                        None => Event::Other,
                    }
                }
                ffi::GST_MESSAGE_BUFFERING => {
                    let mut percent = 0;
                    (gst.gst_message_parse_buffering)(raw, &mut percent);
                    Event::Buffering(percent)
                }
                ffi::GST_MESSAGE_STATE_CHANGED if source == self.playbin => {
                    let (mut old, mut new, mut pending) = (0, 0, 0);
                    (gst.gst_message_parse_state_changed)(raw, &mut old, &mut new, &mut pending);
                    Event::State(new)
                }
                ffi::GST_MESSAGE_ASYNC_DONE if source == self.playbin => Event::AsyncDone,
                ffi::GST_MESSAGE_PROPERTY_NOTIFY if source == self.playbin => Event::TrackChanged,
                ffi::GST_MESSAGE_DURATION_CHANGED => Event::DurationChanged,
                ffi::GST_MESSAGE_CLOCK_LOST => Event::ClockLost,
                ffi::GST_MESSAGE_QOS if !source.is_null() && self.sink.is_some() => {
                    let (mut format, mut processed, mut dropped) = (0, 0u64, 0u64);
                    (gst.gst_message_parse_qos_stats)(
                        raw,
                        &mut format,
                        &mut processed,
                        &mut dropped,
                    );
                    if format != ffi::GST_FORMAT_BUFFERS || matches!(dropped, 0 | u64::MAX) {
                        return Event::Other;
                    }
                    if self.sink.as_ref().is_some_and(|s| source == s.0) {
                        return Event::VideoDropped(VideoStage::Sink, dropped);
                    }

                    // Never charge an inactive video track to playback. Only
                    // attribute upstream losses when one stream is known.
                    // The message owns its source, which need not be an element.
                    let is_a = |name: &std::ffi::CStr| {
                        let ty = (api.gobject.g_type_from_name)(name.as_ptr());
                        ty != 0 && (api.gobject.g_type_check_instance_is_a)(source, ty) != 0
                    };
                    let stage = if is_a(c"GstVideoDecoder") {
                        VideoStage::Decoder
                    } else if is_a(c"GstVideoFlip") {
                        VideoStage::Flip
                    } else if is_a(c"GstVideoConvert") {
                        VideoStage::Convert
                    } else {
                        return Event::Other;
                    };
                    if self.video_streams() == 1 {
                        Event::VideoDropped(stage, dropped)
                    } else {
                        Event::Other
                    }
                }
                ffi::GST_MESSAGE_ELEMENT => {
                    let structure = (gst.gst_message_get_structure)(raw);
                    if structure.is_null()
                        || ffi::string((gst.gst_structure_get_name)(structure)).as_deref()
                            != Some("missing-plugin")
                    {
                        return Event::Other;
                    }
                    let name =
                        ffi::string((gst.gst_structure_get_string)(structure, c"name".as_ptr()))
                            .unwrap_or_else(|| "a GStreamer plugin".into());
                    // The missing piece's caps are a GstCaps field; its
                    // text form is enough to tell a picture or sound
                    // decoder from a subtitle one.
                    let text = (gst.gst_structure_to_string)(structure);
                    let described = ffi::string(text).unwrap_or_default();
                    if !text.is_null() {
                        (api.glib.g_free)(text.cast());
                    }
                    Event::MissingPlugin {
                        name,
                        essential: missing_is_essential(&described, self.sink.is_some()),
                    }
                }
                _ => Event::Other,
            }
        }
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        #[cfg(all(target_os = "linux", feature = "deferred-stop"))]
        let deferred = stop::defer(self);
        #[cfg(not(all(target_os = "linux", feature = "deferred-stop")))]
        let deferred = false;

        // SAFETY: we own both references. Either join streaming threads
        // now or leave a separate reference with the stop callback.
        unsafe {
            if !deferred {
                (self.api.gst.gst_element_set_state)(self.playbin, ffi::GST_STATE_NULL);
            }
            (self.api.gst.gst_object_unref)(self.bus);
            (self.api.gst.gst_object_unref)(self.playbin);
        }
    }
}

/// Caps, released on drop.
struct Caps {
    api: &'static Api,
    raw: *mut c_void,
}

impl Drop for Caps {
    fn drop(&mut self) {
        // SAFETY: we own one reference.
        unsafe { (self.api.gst.gst_mini_object_unref)(self.raw) };
    }
}

fn c_string(value: &str) -> Result<CString, Error> {
    CString::new(value).map_err(|_| Error::new(ErrorKind::Unsupported, "a NUL byte in the source"))
}

/// The size a picture of `width` by `height` stored pixels shows at, given
/// its pixel aspect ratio.
pub(crate) fn display_size(
    width: i32,
    height: i32,
    numerator: i32,
    denominator: i32,
) -> (u32, u32) {
    let width = width.max(0) as u64;
    let height = height.max(0) as u64;
    if numerator <= 0 || denominator <= 0 || numerator == denominator {
        return (width as u32, height as u32);
    }
    let shown = (width * numerator as u64 + denominator as u64 / 2) / denominator as u64;
    (shown as u32, height as u32)
}

/// Reads GStreamer's `image-orientation` tag. A mirrored picture is
/// reported by its rotation alone.
pub(crate) fn parse_orientation(tag: &str) -> Rotation {
    match tag.trim_start_matches("flip-") {
        "rotate-90" => Rotation::Cw90,
        "rotate-180" => Rotation::Cw180,
        "rotate-270" => Rotation::Cw270,
        _ => Rotation::None,
    }
}

/// Whether a `missing-plugin` message, as text, is for a decoder of the
/// picture or the sound (playbin then plays the rest without it, silently),
/// not for subtitles or anything else.
pub(crate) fn missing_is_essential(described: &str, want_video: bool) -> bool {
    described.contains("type=(string)decoder")
        && described
            .split_once("detail=(GstCaps)")
            .is_some_and(|(_, caps)| {
                // Quoted when the caps hold a comma.
                let caps = caps.trim_start_matches('"');
                (want_video && caps.starts_with("video/")) || caps.starts_with("audio/")
            })
}

/// Reads GStreamer's `colorimetry` caps field: one of its names, or
/// `range:matrix:transfer:primaries` as numbers.
pub(crate) fn parse_colorimetry(text: &str) -> ColorInfo {
    use ColorMatrix::*;
    use TransferFunction::*;
    let limited = Some(ColorRange::Limited);
    match text {
        "bt601" => ColorInfo {
            range: limited,
            matrix: Some(Bt601),
            transfer: Some(Sdr),
        },
        "bt709" => ColorInfo {
            range: limited,
            matrix: Some(Bt709),
            transfer: Some(Sdr),
        },
        "bt2020" | "bt2020-10" => ColorInfo {
            range: limited,
            matrix: Some(Bt2020),
            transfer: Some(Sdr),
        },
        "bt2100-pq" => ColorInfo {
            range: limited,
            matrix: Some(Bt2020),
            transfer: Some(Pq),
        },
        "bt2100-hlg" => ColorInfo {
            range: limited,
            matrix: Some(Bt2020),
            transfer: Some(Hlg),
        },
        "smpte240m" => ColorInfo {
            range: limited,
            matrix: None,
            transfer: Some(Sdr),
        },
        "sRGB" => ColorInfo {
            range: Some(ColorRange::Full),
            matrix: None,
            transfer: Some(Sdr),
        },
        _ => {
            let numbers: Vec<Option<u32>> = text.split(':').map(|part| part.parse().ok()).collect();
            let [range, matrix, transfer, ..] = numbers[..] else {
                return ColorInfo::default();
            };
            ColorInfo {
                // GstVideoColorRange
                range: match range {
                    Some(1) => Some(ColorRange::Full),
                    Some(2) => Some(ColorRange::Limited),
                    _ => None,
                },
                // GstVideoColorMatrix
                matrix: match matrix {
                    Some(3) => Some(Bt709),
                    Some(4) => Some(Bt601),
                    Some(6) => Some(Bt2020),
                    _ => None,
                },
                // GstVideoTransferFunction: 14 is SMPTE 2084, 15 ARIB STD-B67.
                transfer: match transfer {
                    None | Some(0) => None,
                    Some(14) => Some(Pq),
                    Some(15) => Some(Hlg),
                    Some(_) => Some(Sdr),
                },
            }
        }
    }
}

/// Never ask for limited I420 when the container declares another range,
/// an HDR transfer or a different matrix. Missing metadata leaves the
/// final choice to the decoder and the sink's caps.
#[cfg(feature = "planar")]
fn planar_colour(c: gpui_av_remux::Mp4Colour) -> bool {
    !c.full_range && matches!(c.transfer, 1 | 6) && matches!(c.matrix, 1 | 5 | 6)
}

// Frame-threaded libav holds extra decoded pictures for every worker.
// For SD H.264, decode serially instead of allocating a worker per CPU.
// Leave hardware decoders, unknown sizes and larger streams alone.
fn small_avc(info: gpui_av_remux::Mp4VideoInfo) -> bool {
    let pixels = u32::from(info.width) * u32::from(info.height);
    matches!(&info.format, b"avc1" | b"avc3") && (1..=720 * 576).contains(&pixels)
}

// Stop decodebin at compressed video caps. The disabled playbin
// video branch can discard the resulting stream without decoding it.
unsafe extern "C" fn configure_audio_only(_: *mut c_void, element: *mut c_void, _: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: the signal belongs to the live decodebin, with no user data.
    unsafe {
        let name = (api.gobject.g_type_name_from_instance)(element);
        if ffi::string(name).as_deref() == Some("GstDecodeBin") {
            (api.gobject.g_signal_connect_data)(
                element,
                c"autoplug-select".as_ptr(),
                continue_audio as *mut c_void,
                ptr::null_mut(),
                None,
                0,
            );
        }
    }
}

unsafe extern "C" fn continue_audio(
    _: *mut c_void,
    _: *mut c_void,
    _: *const c_void,
    factory: *mut c_void,
    _: *mut c_void,
) -> c_int {
    // GstAutoplugSelectResult. Expose the compressed pad to playbin
    // instead of constructing its decoder. Demuxers still run normally.
    const TRY: c_int = 0;
    const EXPOSE: c_int = 1;
    let Ok(api) = ffi::api() else { return TRY };
    // SAFETY: decodebin owns the candidate factory and its metadata
    // for the duration of this callback.
    let class = unsafe {
        ffi::string((api.gst.gst_element_factory_get_metadata)(
            factory,
            c"klass".as_ptr(),
        ))
    }
    .unwrap_or_default();
    if class.split('/').any(|s| s == "Decoder")
        && class.split('/').any(|s| matches!(s, "Video" | "Image"))
    {
        EXPOSE
    } else {
        TRY
    }
}

unsafe extern "C" fn configure_small_avc(
    _playbin: *mut c_void,
    element: *mut c_void,
    _data: *mut c_void,
) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: playbin supplies a live element. Only avdec_h264 has
    // its signed integer max-threads property set, before negotiation.
    unsafe {
        let name = (api.gobject.g_type_name_from_instance)(element);
        if ffi::string(name).as_deref() == Some("avdec_h264") {
            (api.gobject.g_object_set)(
                element,
                c"max-threads".as_ptr(),
                1 as c_int,
                ptr::null::<c_void>(),
            );
        }
    }
}

unsafe extern "C" fn on_source_setup(
    _playbin: *mut c_void,
    source: *mut c_void,
    data: *mut c_void,
) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: `data` is the source setup this handler was connected with,
    // alive until `release_setup`; `source` is a valid element.
    unsafe {
        // HLS creates additional sources for its segments. They may
        // receive a location either before or after element-setup.
        let name = (api.gobject.g_type_name_from_instance)(source);
        if ffi::string(name).as_deref() != Some("GstSoupHTTPSrc") {
            return;
        }
        let owned = Box::new((*data.cast::<CString>()).clone());
        (api.gobject.g_signal_connect_data)(
            source,
            c"notify::location".as_ptr(),
            on_location as *mut c_void,
            Box::into_raw(owned).cast(),
            Some(release_setup),
            0,
        );
        on_location(source, ptr::null_mut(), data);
    }
}

unsafe extern "C" fn on_location(source: *mut c_void, _property: *mut c_void, data: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: the signal keeps the CString alive. Both properties on
    // GstSoupHTTPSrc are strings. g_object_get returns an owned copy.
    unsafe {
        let uri = &*data.cast::<CString>();
        let mut location: *mut c_char = ptr::null_mut();
        (api.gobject.g_object_get)(
            source,
            c"location".as_ptr(),
            &mut location,
            ptr::null::<c_void>(),
        );
        if location.is_null() {
            return;
        }
        // souphttpsrc ignores no_proxy for a fixed http_proxy. Bypass it
        // only for our loopback port and this proxy's unguessable path.
        // The upstream fetcher's proxy configuration stays unchanged.
        let local = proxy_location(
            uri.as_bytes(),
            std::ffi::CStr::from_ptr(location).to_bytes(),
        );
        (api.glib.g_free)(location.cast());
        if local {
            (api.gobject.g_object_set)(
                source,
                c"proxy".as_ptr(),
                c"direct://".as_ptr(),
                ptr::null::<c_void>(),
            );
        }
    }
}

fn proxy_location(entry: &[u8], location: &[u8]) -> bool {
    // HlsProxy emits /<token>/<number>/<filename>.
    let Some((idx, _)) = entry
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, b)| **b == b'/')
        .nth(1)
    else {
        return false;
    };
    location.starts_with(&entry[..=idx])
}

unsafe extern "C" fn release_setup(data: *mut c_void, _closure: *mut c_void) {
    // SAFETY: the pointer came from `Box::into_raw` in `Pipeline::new`.
    drop(unsafe { Box::from_raw(data.cast::<CString>()) });
}

unsafe extern "C" fn release_shared(data: *mut c_void) {
    // SAFETY: the pointer came from `Arc::into_raw` in `Pipeline::new`.
    drop(unsafe { Arc::from_raw(data as *const Shared) });
}

unsafe extern "C" fn on_eos(_sink: *mut c_void, data: *mut c_void) {
    // SAFETY: called by appsink with the user data we gave it.
    let shared = unsafe { &*(data as *const Shared) };
    shared.video_ended.store(true, Ordering::Release);
}

unsafe extern "C" fn on_preroll(sink: *mut c_void, data: *mut c_void) -> ffi::GstFlowReturn {
    // SAFETY: called by appsink with the user data we gave it.
    unsafe { take_sample(sink, data, true) }
}

unsafe extern "C" fn on_sample(sink: *mut c_void, data: *mut c_void) -> ffi::GstFlowReturn {
    // SAFETY: called by appsink with the user data we gave it.
    unsafe { take_sample(sink, data, false) }
}

/// Prepare visible frames on the streaming thread. When hidden, retain
/// only the newest sample so a paused seek can still paint on remount.
///
/// # Safety
/// `sink` is our appsink and `data` our `Shared`.
unsafe fn take_sample(sink: *mut c_void, data: *mut c_void, preroll: bool) -> ffi::GstFlowReturn {
    let Ok(api) = ffi::api() else {
        return ffi::GST_FLOW_OK;
    };
    // SAFETY: per the contract; the sample reference is released below.
    unsafe {
        let shared = &*(data as *const Shared);
        let sample = if preroll {
            (api.app.gst_app_sink_pull_preroll)(sink)
        } else {
            (api.app.gst_app_sink_pull_sample)(sink)
        };
        if sample.is_null() {
            return ffi::GST_FLOW_OK;
        }
        let sample = Sample { api, raw: sample };
        let buffer = (api.gst.gst_sample_get_buffer)(sample.raw);
        if buffer.is_null() {
            return ffi::GST_FLOW_OK;
        }
        let pts = (*buffer).pts;
        // Appsink returns the preroll again on play. A seek can also
        // deliver additional samples clipped to that same timestamp.
        // Inner::take_frame already ignores those if the picture is
        // shown. Avoid the copy and wakeup only in that exact case.
        // A new preroll, a pending replacement or an unknown timestamp
        // must still go through the normal handoff.
        let mounted = shared.mounts.load(Ordering::Relaxed) != 0;
        if mounted
            && !preroll
            && pts != ffi::GST_CLOCK_TIME_NONE
            && shared.last_pts.load(Ordering::Relaxed) == pts + 1
            && shared
                .latest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .already_shown(Duration::from_nanos(pts))
        {
            return ffi::GST_FLOW_OK;
        }
        let picture = if !mounted {
            Picture::Deferred(sample)
        } else {
            let Some(image) = sample.copy(shared) else {
                shared
                    .replacements
                    .copy_failures
                    .fetch_add(1, Ordering::Relaxed);
                return ffi::GST_FLOW_OK;
            };
            Picture::Ready(image)
        };
        let frame = Frame {
            pts: (pts != ffi::GST_CLOCK_TIME_NONE).then(|| Duration::from_nanos(pts)),
            picture,
        };
        if let Some(pts) = frame.pts {
            shared
                .last_pts
                .store(pts.as_nanos() as u64 + 1, Ordering::Release);
        }
        let mut latest = shared
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pts = frame.pts;
        let deferred = matches!(frame.picture, Picture::Deferred(_));
        if let Some(old) = latest.pending.replace(frame) {
            // Keep transitions and sink lateness in the ordinary drop count.
            let hidden = deferred && matches!(old.picture, Picture::Deferred(_));
            shared.replacements.record(old.pts, pts, hidden);
            // Returning a sample to its pool may run external finalizers.
            drop(latest);
            drop(old);
        } else {
            // sync=true delivers the picture at its presentation time.
            // Only the empty-to-full transition needs a wakeup. A slow
            // or hidden view keeps just the newest picture and one wakeup.
            drop(latest);
            shared.events.frame_ready();
        }
        ffi::GST_FLOW_OK
    }
}

/// # Safety
/// `sample` must be a valid sample.
unsafe fn copy_frame(
    api: &'static Api,
    sample: *mut c_void,
    _shared: &Shared,
) -> Option<Arc<RenderImage>> {
    let gst = &api.gst;
    // SAFETY: per the contract; the buffer is unmapped before returning.
    unsafe {
        let caps = (gst.gst_sample_get_caps)(sample);
        let buffer = (gst.gst_sample_get_buffer)(sample);
        if caps.is_null() || buffer.is_null() {
            return None;
        }
        let structure = (gst.gst_caps_get_structure)(caps, 0);
        let (mut width, mut height) = (0, 0);
        (gst.gst_structure_get_int)(structure, c"width".as_ptr(), &mut width);
        (gst.gst_structure_get_int)(structure, c"height".as_ptr(), &mut height);
        let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        #[cfg(feature = "planar")]
        {
            let format = (gst.gst_structure_get_string)(structure, c"format".as_ptr());
            if !format.is_null() && std::ffi::CStr::from_ptr(format) == c"I420" {
                let mut slot = _shared.converter.lock().unwrap_or_else(|e| e.into_inner());
                if slot.as_ref().is_none_or(|c| !c.matches(caps)) {
                    *slot = Some(Box::new(crate::planar::Converter::new(api, caps)?));
                }
                return picture(width, height, slot.as_mut()?.convert(buffer)?);
            }
        }
        let row = width as usize * 4;
        let mut map = ffi::GstMapInfo::default();
        if (gst.gst_buffer_map)(buffer, &mut map, ffi::GST_MAP_READ) == 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(map.data, map.size);
        // The appsink takes no video meta, so rows are packed unless
        // GStreamer padded each to the same stride.
        let stride = if height > 0 {
            bytes.len() / height as usize
        } else {
            0
        };
        let pixels = if stride == row {
            bytes.get(..row * height as usize).map(<[u8]>::to_vec)
        } else if stride > row {
            let mut pixels = Vec::with_capacity(row * height as usize);
            for line in bytes.chunks_exact(stride).take(height as usize) {
                pixels.extend_from_slice(&line[..row]);
            }
            Some(pixels)
        } else {
            None
        };
        (gst.gst_buffer_unmap)(buffer, &mut map);
        picture(width, height, pixels?)
    }
}

fn picture(width: u32, height: u32, pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    let image = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new([ImageFrame::new(image)])))
}

/// A buffering range from a query, as times; `None` for a format this
/// cannot turn into time, or an empty range.
fn to_time(format: c_int, start: i64, stop: i64, duration: Duration) -> Option<Range<Duration>> {
    if start < 0 || stop <= start {
        return None;
    }
    let (start, stop) = match format {
        ffi::GST_FORMAT_TIME => (
            Duration::from_nanos(start as u64),
            Duration::from_nanos(stop as u64),
        ),
        ffi::GST_FORMAT_PERCENT => {
            let part = |value: i64| {
                duration.mul_f64(
                    value.min(ffi::GST_FORMAT_PERCENT_MAX) as f64
                        / ffi::GST_FORMAT_PERCENT_MAX as f64,
                )
            };
            (part(start), part(stop))
        }
        _ => return None,
    };
    let stop = stop.min(duration);
    (start < stop).then_some(start..stop)
}

/// Removes Pango markup (`<i>`, `<span ...>`) and its entities from a cue.
fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for char in text.chars() {
        match char {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(char),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .trim_end_matches(['\n', '\0'])
        .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn direct_connection_is_scoped_to_one_playlist_proxy() {
        use super::proxy_location;
        let entry = b"http://127.0.0.1:8010/token/0/list.m3u8";
        assert!(proxy_location(entry, entry));
        assert!(proxy_location(
            entry,
            b"http://127.0.0.1:8010/token/1/file.ts"
        ));
        assert!(!proxy_location(
            entry,
            b"http://127.0.0.1:8010/token2/1/file.ts"
        ));
        assert!(!proxy_location(
            entry,
            b"http://127.0.0.1:8011/token/1/file.ts"
        ));
        assert!(!proxy_location(
            entry,
            b"https://example.test/token/1/file.ts"
        ));
    }

    #[test]
    fn a_missing_picture_or_sound_decoder_is_essential() {
        let av1 = r#"missing-plugin, type=(string)decoder, detail=(GstCaps)"video/x-av1\,\ interlace-mode\=\(string\)progressive", name=(string)"AV1\ decoder";"#;
        assert!(super::missing_is_essential(av1, true));
        let opus = r#"missing-plugin, type=(string)decoder, detail=(GstCaps)"audio/x-opus", name=(string)"Opus\ decoder";"#;
        assert!(super::missing_is_essential(opus, true));
        assert!(super::missing_is_essential(opus, false));
        assert!(!super::missing_is_essential(av1, false));
        let bare = r#"missing-plugin, type=(string)decoder, detail=(GstCaps)video/x-av1, name=(string)"AV1\ decoder";"#;
        assert!(super::missing_is_essential(bare, true));
        let subtitles = r#"missing-plugin, type=(string)decoder, detail=(GstCaps)"application/x-ssa", name=(string)"SSA\ decoder";"#;
        assert!(!super::missing_is_essential(subtitles, true));
    }

    use super::*;

    #[test]
    fn picture_moves_the_owned_pixel_buffer_into_gpui() {
        let pixels = vec![3, 5, 7, 255, 11, 13, 17, 128];
        let original = pixels.as_ptr();
        let image = picture(2, 1, pixels).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(bytes, [3, 5, 7, 255, 11, 13, 17, 128]);
        assert_eq!(image.frame_count(), 1);
        assert_eq!(bytes.as_ptr(), original, "pixel allocation was copied");
    }

    #[test]
    fn duplicate_filter_requires_an_accepted_picture_and_no_pending_frame() {
        let mut inbox = Inbox::default();
        let ready = |pts| Frame {
            pts,
            picture: Picture::Ready(picture(1, 1, vec![0; 4]).unwrap()),
        };
        let zero = Duration::ZERO;
        let later = Duration::from_millis(42);
        assert!(!inbox.already_shown(zero));
        inbox.pending = Some(ready(Some(zero)));
        assert!(!inbox.already_shown(zero));
        inbox.take().unwrap();
        assert!(inbox.already_shown(zero));
        assert!(!inbox.already_shown(later));
        assert!(inbox.take().is_none());
        assert!(inbox.already_shown(zero));
        inbox.pending = Some(ready(Some(later)));
        assert!(!inbox.already_shown(zero));
        assert!(!inbox.already_shown(later));
        inbox.take().unwrap();
        assert!(inbox.already_shown(later));
        inbox.pending = Some(ready(None));
        inbox.take().unwrap();
        assert!(!inbox.already_shown(later));
    }

    #[test]
    fn unmounted_replacements_do_not_inflate_drops_on_return() {
        let counts = Replacements::default();
        let first = Some(Duration::ZERO);
        let second = Some(Duration::from_millis(40));
        counts.record(first, first, false);
        counts.record(first, first, true);
        assert_eq!(counts.dropped.load(Ordering::Relaxed), 0);
        assert_eq!(counts.unmounted.load(Ordering::Relaxed), 0);
        counts.record(first, second, true);
        counts.record(second, first, true);
        counts.record(first, second, false);
        assert_eq!(counts.dropped.load(Ordering::Relaxed), 1);
        assert_eq!(counts.unmounted.load(Ordering::Relaxed), 2);
        // Two unknown timestamps cannot establish a duplicate.
        counts.record(None, None, false);
        assert_eq!(counts.dropped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn conversion_threads_do_not_change_sink_policy() {
        let serial = video_sink(true, false);
        assert!(serial.contains("videoconvert n-threads=1 "));
        assert_eq!(
            serial.replace("n-threads=1", "n-threads=0"),
            video_sink(false, false)
        );
    }

    #[cfg(feature = "planar")]
    #[test]
    fn planar_rejects_known_hdr_and_full_range() {
        let mut c = gpui_av_remux::Mp4Colour {
            primaries: 1,
            transfer: 1,
            matrix: 1,
            full_range: false,
        };
        assert!(planar_colour(c));
        c.full_range = true;
        assert!(!planar_colour(c));
        c.full_range = false;
        for transfer in [16, 18] {
            c.transfer = transfer;
            assert!(!planar_colour(c));
        }
        c.transfer = 1;
        c.matrix = 9;
        assert!(!planar_colour(c));
    }

    #[test]
    fn planar_negotiation_preserves_backpressure_and_fallback() {
        let stock = video_sink(true, false);
        let planar = video_sink(true, true);
        assert!(!stock.contains("I420"));
        assert!(planar.contains("format=I420,interlace-mode=progressive"));
        assert!(planar.contains("format=BGRA"));
        assert_eq!(
            stock.split_once(" sync=").unwrap().1,
            planar.split_once(" sync=").unwrap().1
        );
    }

    #[test]
    fn matroska_workers_require_small_frames_at_most_30_fps() {
        let hint =
            |w, h, period| VideoHint::MatroskaAvc(w, h, Duration::from_nanos(period)).serial();
        assert!(hint(720, 576, 33_333_333));
        assert!(!hint(640, 360, 16_666_667));
        assert!(!hint(1920, 1080, 41_666_667));
        assert!(!hint(u32::MAX, u32::MAX, 41_666_667));
        assert!(!hint(0, 360, 41_666_667));
    }

    #[test]
    fn compact_policy_only_applies_to_requested_local_video() {
        use gpui_av::Source;
        let ordinary = Source::file("clip.mp4");
        let compact = ordinary.clone().prefer_low_memory();
        assert_eq!(compact_file(&compact), cfg!(target_os = "linux"));
        assert!(!compact_file(&ordinary));
        assert!(!compact_file(&compact.audio_only()));
        assert!(!compact_file(
            &Source::url("https://example.org/a.mp4").prefer_low_memory()
        ));
    }

    #[test]
    fn serial_decode_only_for_known_sd_avc() {
        let mut info = gpui_av_remux::Mp4VideoInfo {
            format: *b"avc1",
            width: 720,
            height: 576,
            colour: None,
        };
        assert!(small_avc(info));
        info.width = 0;
        assert!(!small_avc(info));
        info.width = 1280;
        info.height = 720;
        assert!(!small_avc(info));
        info.width = 320;
        info.height = 240;
        info.format = *b"hvc1";
        assert!(!small_avc(info));
    }

    #[test]
    fn colorimetry_names_and_numbers() {
        let bt709 = parse_colorimetry("bt709");
        assert_eq!(bt709.range, Some(ColorRange::Limited));
        assert_eq!(bt709.matrix, Some(ColorMatrix::Bt709));
        assert_eq!(bt709.transfer, Some(TransferFunction::Sdr));
        assert_eq!(
            parse_colorimetry("bt2100-pq").transfer,
            Some(TransferFunction::Pq)
        );
        let full601 = parse_colorimetry("1:4:16:2");
        assert_eq!(full601.range, Some(ColorRange::Full));
        assert_eq!(full601.matrix, Some(ColorMatrix::Bt601));
        assert_eq!(
            parse_colorimetry("2:6:15:9").transfer,
            Some(TransferFunction::Hlg)
        );
        assert_eq!(parse_colorimetry("0:0:0:0"), ColorInfo::default());
        assert_eq!(parse_colorimetry("nonsense"), ColorInfo::default());
    }

    #[test]
    fn orientation_tags() {
        assert_eq!(parse_orientation("rotate-90"), Rotation::Cw90);
        assert_eq!(parse_orientation("flip-rotate-270"), Rotation::Cw270);
        assert_eq!(parse_orientation("rotate-0"), Rotation::None);
    }

    #[test]
    fn pixel_aspect_ratio_widens_the_picture() {
        assert_eq!(display_size(720, 576, 16, 15), (768, 576));
        assert_eq!(display_size(1920, 1080, 1, 1), (1920, 1080));
        assert_eq!(display_size(1920, 1080, 0, 1), (1920, 1080));
    }

    #[test]
    fn buffering_ranges_become_times() {
        let duration = Duration::from_secs(100);
        let half = ffi::GST_FORMAT_PERCENT_MAX / 2;
        assert_eq!(
            to_time(ffi::GST_FORMAT_PERCENT, 0, half, duration),
            Some(Duration::ZERO..Duration::from_secs(50))
        );
        assert_eq!(
            to_time(
                ffi::GST_FORMAT_TIME,
                1_000_000_000,
                200_000_000_000,
                duration
            ),
            Some(Duration::from_secs(1)..duration)
        );
        assert_eq!(to_time(ffi::GST_FORMAT_PERCENT, half, half, duration), None);
        assert_eq!(to_time(2, 0, 10, duration), None);
    }

    #[test]
    fn cue_markup_is_removed() {
        assert_eq!(
            strip_markup("<i>Hello</i> &amp; <span foreground=\"red\">bye</span>\n"),
            "Hello & bye"
        );
    }
}
