//! The right gpui-av backends for each platform, in one call.
//!
//! This crate re-exports the core playback API. No controls dependency is needed.
//!
//! ```no_run
//! use gpui_av_platform::{Source, media_player, audio_player};
//! # fn example(cx: &mut gpui::App, path: &std::path::Path, voice: bool) {
//! let source = Source::file(path);
//! let player = if voice { audio_player(source, cx) } else { media_player(source, cx) };
//! player.update(cx, |p, _| p.play());
//! // Keep the entity until playback should stop.
//! # }
//! ```
//!
//! Both helpers respect the backend registered by the host. Without one,
//! they construct the platform fallback for this player only.
//!
//! [`init`] sets a [`Fallback`] over [`backends`] as gpui-av's default
//! backend, so media the first backend refuses as unsupported is tried on
//! the next:
//!
//! | Target | Backends, in order |
//! |---|---|
//! | macOS | AVFoundation, then GStreamer where it is installed (for MKV, WebM and other media AVFoundation will not open) |
//! | Windows | Media Foundation, then GStreamer where it is installed |
//! | Linux and other desktops | GStreamer |
//! | wasm32 | the browser's `<video>` element, without request headers (see below) |
//!
//! Each backend is a cargo feature, on by default; turn one off to leave
//! it out. An app that wants another order, or backends of its own, builds
//! its own [`Fallback`] and passes it to [`gpui_av::set_default_backend`].
//!
//! In a browser a `<video>` element cannot send request headers, so
//! sources with headers fail as `Unsupported` here. An app that needs them
//! serves `gpui_av_web::SERVICE_WORKER_JS` next to its page and sets
//! `gpui_av_web::WebBackend::with_service_worker(url)` as the default
//! itself.

#![forbid(unsafe_code)]

use std::rc::Rc;

use gpui::{App, AppContext, Entity};
pub use gpui_av::*;

/// Open media using the host's configured backend or the platform defaults.
/// Keep the returned entity alive and call play when ready.
pub fn media_player(source: Source, cx: &mut App) -> Entity<VideoPlayer> {
    let backend = default_backend(cx).unwrap_or_else(|| Rc::new(backend()));
    cx.new(|cx| VideoPlayer::with_backend(source, backend, cx))
}

/// Open an audio session without creating any view or video element.
/// The shared transport supports seek, volume, mute, looping and observation.
pub fn audio_player(source: Source, cx: &mut App) -> Entity<VideoPlayer> {
    media_player(source.audio_only(), cx)
}

/// This platform's backends, the first choice first. Empty when every
/// backend that runs here is turned off.
pub fn backends() -> Vec<Rc<dyn Backend>> {
    configured_backends(true)
}

fn configured_backends(_preload: bool) -> Vec<Rc<dyn Backend>> {
    vec![
        #[cfg(all(feature = "avfoundation", target_os = "macos"))]
        Rc::new(gpui_av_avfoundation::AvFoundationBackend::new()),
        #[cfg(all(feature = "mediafoundation", windows))]
        Rc::new(gpui_av_mediafoundation::MediaFoundationBackend::new()),
        #[cfg(all(feature = "gstreamer", not(target_family = "wasm")))]
        Rc::new(if _preload {
            gpui_av_gstreamer::GStreamerBackend::new()
        } else {
            gpui_av_gstreamer::GStreamerBackend
        }),
        #[cfg(all(feature = "web", target_family = "wasm"))]
        Rc::new(gpui_av_web::WebBackend::new()),
    ]
}

/// [`backends`], tried in order.
pub fn backend() -> Fallback {
    Fallback::new(backends())
}

/// Makes [`backend`] the backend new players use.
pub fn init(cx: &mut App) {
    gpui_av::set_default_backend(Rc::new(backend()), cx);
}

/// Install the same playback chain as [`init`], delaying GStreamer loading
/// until a player actually tries it. Useful for hosts where playback is
/// rare or the system backend handles most media. The first GStreamer
/// open may take longer while the plugin registry initializes.
pub fn init_on_demand(cx: &mut App) {
    gpui_av::set_default_backend(Rc::new(Fallback::new(configured_backends(false))), cx);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_platform_with_a_default_feature_set_has_a_backend() {
        let names: Vec<_> = super::backends()
            .iter()
            .map(|backend| backend.name())
            .collect();
        let deferred: Vec<_> = super::configured_backends(false)
            .iter()
            .map(|backend| backend.name())
            .collect();
        assert_eq!(deferred, names);
        #[cfg(target_os = "macos")]
        assert_eq!(names, ["avfoundation", "gstreamer"]);
        #[cfg(windows)]
        assert_eq!(names, ["mediafoundation", "gstreamer"]);
        #[cfg(not(any(target_os = "macos", windows, target_family = "wasm")))]
        assert_eq!(names, ["gstreamer"]);
    }
}
