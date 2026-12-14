//! The GStreamer backend for gpui-av, the default on Linux.
//!
//! It plays media with GStreamer's `playbin`, which picks the demuxers and
//! decoders installed on the machine (hardware ones included), and draws
//! each frame as a GPUI image: the decoder's frame is converted to BGRA,
//! copied once into the image, and uploaded by GPUI. Audio plays through
//! GStreamer's own sink, whose clock the picture follows.
//!
//! GStreamer is loaded from the system when the first source opens, not
//! linked, so an app with this backend builds and starts on machines
//! without it; there, [`GStreamerBackend::is_available`] is false and every
//! source fails as `Unsupported`. `unsafe` and GStreamer types stay inside
//! this crate.
//!
//! ```ignore
//! gpui_av::set_default_backend(Rc::new(GStreamerBackend::new()), cx);
//! ```
//!
//! While a local file is paused, seek requests before the next foreground
//! task runs share a single native seek to the last requested target.
//! Resuming flushes that request immediately. Playing and network seeks
//! continue to dispatch immediately.
//!
//! On Linux, [`gpui_av::Source::prefer_low_memory`] requests the
//! `short-queue` and `mkv-workers` policies for one source, without
//! changing conversion or requiring either Cargo feature.
//!
//! The experimental `mkv-workers` feature extends the local SD AVC MP4
//! worker limit to Matroska with one video track and a declared frame
//! period of at least 33,333,333 ns in the first 8 KiB. For Matroska
//! it limits avdec_h264 to one worker and leaves conversion automatic.
//! The optional planar and short-queue optimizations remain MP4-only.
//!
//! The experimental `planar` Cargo feature lets 64-bit Linux sessions
//! negotiate progressive 8-bit I420 for small local AVC files and defer
//! conversion until a display image is needed. The default remains BGRA.
//!
//! The experimental `short-queue` Cargo feature reduces decoded video
//! read-ahead from three frames to one on eligible local SD AVC streams
//! (system-memory I420 at up to 30 fps). This can save memory at the
//! cost of less scheduling slack. It leaves audio-only sessions and
//! network buffering alone. Enable stats to confirm queue changes.
//!
//! On Linux, experimental `deferred-stop` allows one playing file at a
//! time to finish teardown on a GStreamer worker after a confirmed pause.
//! With this feature, close and last-handle drop may return while the file,
//! decoder or audio output is still open. Leave it off when immediately
//! reusing exclusive devices or unloading the host. Other sessions still
//! stop synchronously. See experiments/e22-close for measurements.
//!
//! Set `GPUI_AV_GSTREAMER_STATS=1` before opening a session to log
//! decoder factories with static output pads, negotiated formats and
//! memory features, plus copy and paint counters at teardown. The caps
//! describe the pad contract and cannot prove zero-copy presentation.
//!
//! GStreamer runs on macOS and Windows too, so the crate builds there; it
//! is only tried on Linux so far. In a browser this crate is empty.

#[cfg(not(target_family = "wasm"))]
mod errors;
#[cfg(not(target_family = "wasm"))]
mod ffi;
#[cfg(not(target_family = "wasm"))]
mod pipeline;
#[cfg(all(not(target_family = "wasm"), feature = "planar"))]
mod planar;
#[cfg(not(target_family = "wasm"))]
mod session;
#[cfg(not(target_family = "wasm"))]
mod soup;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(not(target_family = "wasm"))]
pub use native::GStreamerBackend;

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::ffi::{CString, c_void};
    use std::io::{BufRead, Seek};
    use std::path::Path;

    use gpui::App;
    use gpui_av::{Backend, Error, ErrorKind, EventSink, Location, Session, Source};

    use crate::ffi::{self, Api};
    use crate::pipeline::{Pipeline, VideoHint};
    use crate::session::GstSession;
    use crate::soup::SoupFetch;
    use gpui_av_remux::HlsProxy;

    /// Plays media with GStreamer's `playbin` and draws it as GPUI images.
    ///
    /// Sources: file paths, and URLs GStreamer can open (`http` and
    /// `https` through its `souphttpsrc`). Authenticated requests require
    /// libsoup 3 so that headers stay on the original origin, including
    /// after a redirect. Without it they fail as `Unsupported`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct GStreamerBackend;

    impl GStreamerBackend {
        /// The backend. It holds no state; one is enough for an app.
        ///
        /// GStreamer starts loading on a background thread here, so the
        /// first media it opens does not wait for it on the main thread:
        /// on a fresh install, GStreamer scans every plugin before its
        /// first use, which can take a minute.
        pub fn new() -> Self {
            Self::warm_up();
            Self
        }

        fn warm_up() -> &'static async_channel::Receiver<()> {
            // Closing the channel wakes every pending player, including
            // players registered between the check and the first poll.
            static LOADER: std::sync::OnceLock<async_channel::Receiver<()>> =
                std::sync::OnceLock::new();
            LOADER.get_or_init(|| {
                let (done, waiting) = async_channel::bounded(1);
                let spawned = std::thread::Builder::new()
                    .name("gstreamer-load".into())
                    .spawn(move || {
                        let started = std::env::var_os("GPUI_AV_GSTREAMER_STATS")
                            .map(|_| std::time::Instant::now());
                        let available = ffi::api().is_ok();
                        drop(done);
                        if let Some(started) = started {
                            use std::io::Write;
                            let _ = writeln!(
                                std::io::stderr(),
                                "gpui-av-gstreamer: loader finished in {:.2} ms, available={available}",
                                started.elapsed().as_secs_f64() * 1000.0
                            );
                        }
                    });
                if let Err(error) = spawned {
                    eprintln!(
                        "gpui-av-gstreamer: could not load GStreamer in the background: {error}"
                    );
                }
                waiting
            })
        }

        /// Whether GStreamer 1.x is installed and starts. Loads it on the
        /// first call.
        pub fn is_available() -> bool {
            ffi::api().is_ok()
        }

        /// The version of the GStreamer in use, once it has loaded.
        pub fn gstreamer_version() -> Option<(u32, u32, u32)> {
            ffi::api().ok().map(|api| api.version)
        }
    }

    impl Backend for GStreamerBackend {
        fn name(&self) -> &'static str {
            "gstreamer"
        }

        fn presenter(&self) -> &'static str {
            "image"
        }

        fn prepare(&self, cx: &mut App) -> Option<gpui::Task<()>> {
            let waiting = Self::warm_up();
            (!waiting.is_closed()).then(|| {
                cx.spawn(async move |_| {
                    let _ = waiting.recv().await;
                })
            })
        }

        fn open(
            &self,
            source: Source,
            events: EventSink,
            cx: &mut App,
        ) -> Result<Box<dyn Session>, Error> {
            // Direct users can bypass gpui-av-platform's fallback chain.
            // Reuse its delayed open and command replay only on a cold start.
            if !Self::warm_up().is_closed() {
                let backend: std::rc::Rc<dyn Backend> = std::rc::Rc::new(*self);
                return gpui_av::Fallback::new([backend]).open(source, events, cx);
            }
            let api = ffi::api().map_err(|error| Error::new(ErrorKind::Unsupported, error))?;
            let uri = match source.location() {
                Location::File(path) => file_uri(api, path)?,
                Location::Url(url) => url.clone(),
                _ => {
                    return Err(Error::new(
                        ErrorKind::Unsupported,
                        "the GStreamer backend takes file paths and URLs",
                    ));
                }
            };
            // With headers, GStreamer plays our loopback proxy, which sends
            // them to the source's origin only; souphttpsrc would send them
            // after a redirect to anywhere.
            let proxy = match source.location() {
                Location::Url(url) if !source.headers().is_empty() => {
                    let fetch = SoupFetch::new(url, source.headers()).ok_or_else(|| {
                        Error::new(ErrorKind::Unsupported,
                            "authenticated playback requires libsoup 3, an HTTP(S) URL and valid headers")
                    })?;
                    Some(HlsProxy::start(url, fetch).map_err(|error| {
                        Error::new(
                            ErrorKind::Network,
                            format!("cannot start the local proxy: {error}"),
                        )
                    })?)
                }
                _ => None,
            };
            let info = source
                .path()
                .filter(|_| !source.is_audio_only())
                .and_then(|path| {
                    let file = std::fs::File::open(path).ok()?;
                    let mut reader = std::io::BufReader::new(file);
                    if let Ok(Some(info)) = gpui_av_remux::mp4_video_info(&mut reader) {
                        return Some(VideoHint::Mp4(info));
                    }
                    if !cfg!(feature = "mkv-workers") && !crate::pipeline::compact_file(&source) {
                        return None;
                    }
                    reader.rewind().ok()?;
                    let (w, h, period) =
                        gpui_av_remux::matroska_avc_geometry(reader.fill_buf().ok()?)?;
                    Some(VideoHint::MatroskaAvc(w, h, period))
                });
            let pipeline = Pipeline::new(api, &uri, &source, proxy.as_ref(), info, events.clone())?;
            Ok(Box::new(GstSession::new(pipeline, proxy, events, cx)))
        }
    }

    pub(crate) fn file_uri(api: &Api, path: &Path) -> Result<String, Error> {
        let path = path.to_str().ok_or_else(|| {
            Error::new(ErrorKind::Unsupported, "the file's path is not valid UTF-8")
        })?;
        let path = CString::new(path)
            .map_err(|_| Error::new(ErrorKind::NotFound, "the file's path has a NUL byte"))?;
        let mut error = std::ptr::null_mut();
        // SAFETY: a valid string and error slot; the result is ours to free.
        unsafe {
            let uri = (api.gst.gst_filename_to_uri)(path.as_ptr(), &mut error);
            if uri.is_null() {
                let message = ffi::take_error(&api.glib, error)
                    .map(|(_, _, message)| message)
                    .unwrap_or_default();
                return Err(Error::new(ErrorKind::NotFound, message));
            }
            let text = ffi::string(uri).unwrap_or_default();
            (api.glib.g_free)(uri as *mut c_void);
            Ok(text)
        }
    }
}
