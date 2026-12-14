//! The GStreamer, GObject and GLib functions this backend calls, loaded
//! from the system's shared libraries at run time.
//!
//! Only the handful of functions and struct prefixes the backend needs are
//! declared here, by hand, from the GStreamer 1.x headers. Every struct
//! below is part of GStreamer's stable 1.x ABI.

#![allow(non_camel_case_types, missing_docs)]

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::sync::OnceLock;

use libloading::Library;

pub type gboolean = c_int;
pub type GQuark = u32;
pub type GstClockTime = u64;
pub type GstFlowReturn = c_int;

pub const GST_CLOCK_TIME_NONE: GstClockTime = u64::MAX;
pub const GST_FLOW_OK: GstFlowReturn = 0;
pub const GST_FORMAT_TIME: c_int = 3;
pub const GST_FORMAT_BUFFERS: c_int = 4;
pub const GST_FORMAT_PERCENT: c_int = 5;
/// What 100% is in `GST_FORMAT_PERCENT` values.
pub const GST_FORMAT_PERCENT_MAX: i64 = 1_000_000;
pub const GST_MAP_READ: c_int = 1;

pub const GST_STATE_NULL: c_int = 1;
pub const GST_STATE_PAUSED: c_int = 3;
pub const GST_STATE_PLAYING: c_int = 4;
#[cfg(all(target_os = "linux", feature = "deferred-stop"))]
pub const GST_STATE_CHANGE_SUCCESS: c_int = 1;
pub const GST_STATE_CHANGE_FAILURE: c_int = 0;

pub const GST_SEEK_FLAG_FLUSH: c_int = 1 << 0;
pub const GST_SEEK_FLAG_ACCURATE: c_int = 1 << 1;

pub const GST_MESSAGE_EOS: c_int = 1 << 0;
pub const GST_MESSAGE_ERROR: c_int = 1 << 1;
pub const GST_MESSAGE_TAG: c_int = 1 << 4;
pub const GST_MESSAGE_BUFFERING: c_int = 1 << 5;
pub const GST_MESSAGE_STATE_CHANGED: c_int = 1 << 6;
pub const GST_MESSAGE_CLOCK_LOST: c_int = 1 << 10;
pub const GST_MESSAGE_ELEMENT: c_int = 1 << 15;
pub const GST_MESSAGE_DURATION_CHANGED: c_int = 1 << 18;
pub const GST_MESSAGE_ASYNC_DONE: c_int = 1 << 21;
pub const GST_MESSAGE_QOS: c_int = 1 << 24;

/// playbin's `flags`: let the video sink take the decoder's format, since
/// our own sink bin converts.
/// playbin shows (burns in) the selected text track.
pub const GST_PLAY_FLAG_VIDEO: c_uint = 1;
pub const GST_PLAY_FLAG_TEXT: c_uint = 1 << 2;
pub const GST_PLAY_FLAG_NATIVE_VIDEO: c_uint = 1 << 6;
pub const GST_PLAY_FLAG_SOFT_COLORBALANCE: c_uint = 1 << 10;

#[repr(C)]
pub struct GError {
    pub domain: GQuark,
    pub code: c_int,
    pub message: *mut c_char,
}

#[repr(C)]
pub struct GstMiniObject {
    pub type_: usize,
    pub refcount: c_int,
    pub lockstate: c_int,
    pub flags: c_uint,
    pub copy: *mut c_void,
    pub dispose: *mut c_void,
    pub free: *mut c_void,
    pub priv_uint: c_uint,
    pub priv_pointer: *mut c_void,
}

/// The public head of `GstMessage`; only read through a pointer.
#[repr(C)]
pub struct GstMessage {
    pub mini_object: GstMiniObject,
    pub type_: c_int,
    pub timestamp: u64,
    pub src: *mut c_void,
    pub seqnum: u32,
}

/// The public head of `GstBuffer`; only read through a pointer.
#[repr(C)]
pub struct GstBuffer {
    pub mini_object: GstMiniObject,
    pub pool: *mut c_void,
    pub pts: GstClockTime,
    pub dts: GstClockTime,
    pub duration: GstClockTime,
    pub offset: u64,
    pub offset_end: u64,
}

#[repr(C)]
pub struct GstMapInfo {
    pub memory: *mut c_void,
    pub flags: c_int,
    pub data: *mut u8,
    pub size: usize,
    pub maxsize: usize,
    pub user_data: [*mut c_void; 4],
    pub reserved: [*mut c_void; 4],
}

impl Default for GstMapInfo {
    fn default() -> Self {
        Self {
            memory: std::ptr::null_mut(),
            flags: 0,
            data: std::ptr::null_mut(),
            size: 0,
            maxsize: 0,
            user_data: [std::ptr::null_mut(); 4],
            reserved: [std::ptr::null_mut(); 4],
        }
    }
}

pub type AppSinkFlowCallback = unsafe extern "C" fn(*mut c_void, *mut c_void) -> GstFlowReturn;

/// `GstAppSinkCallbacks`: three callbacks, then four pointer-sized slots
/// that later 1.x releases filled with optional ones (left empty here).
#[repr(C)]
pub struct GstAppSinkCallbacks {
    pub eos: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub new_preroll: Option<AppSinkFlowCallback>,
    pub new_sample: Option<AppSinkFlowCallback>,
    pub reserved: [*mut c_void; 4],
}

pub type GDestroyNotify = unsafe extern "C" fn(*mut c_void);

macro_rules! library {
    ($name:ident { $($(#[$attribute:meta])* $function:ident: $signature:ty,)* }) => {
        pub struct $name {
            $($(#[$attribute])* pub $function: $signature,)*
        }

        impl $name {
            /// # Safety
            /// `library` must be the library these signatures describe.
            unsafe fn load(library: &Library) -> Result<Self, String> {
                Ok(Self {
                    $($(#[$attribute])* $function: unsafe {
                        *library
                            .get::<$signature>(concat!(stringify!($function), "\0").as_bytes())
                            .map_err(|error| format!("{}: {error}", stringify!($function)))?
                    },)*
                })
            }
        }
    };
}

library!(Glib {
    g_free: unsafe extern "C" fn(*mut c_void),
    g_error_free: unsafe extern "C" fn(*mut GError),
    g_quark_to_string: unsafe extern "C" fn(GQuark) -> *const c_char,
});

library!(GObject {
    g_type_from_name: unsafe extern "C" fn(*const c_char) -> usize,
    g_type_check_instance_is_a: unsafe extern "C" fn(*mut c_void, usize) -> gboolean,
    g_type_name_from_instance: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    g_object_set: unsafe extern "C" fn(*mut c_void, *const c_char, ...),
    g_object_get: unsafe extern "C" fn(*mut c_void, *const c_char, ...),
    g_object_class_find_property: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    g_signal_connect_data: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *mut c_void,
        *mut c_void,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        c_int,
    ) -> std::ffi::c_ulong,
    g_signal_emit_by_name: unsafe extern "C" fn(*mut c_void, *const c_char, ...),
});

library!(Soup {
    soup_session_new: unsafe extern "C" fn() -> *mut c_void,
    soup_session_remove_feature_by_type: unsafe extern "C" fn(*mut c_void, usize),
    soup_content_decoder_get_type: unsafe extern "C" fn() -> usize,
    soup_session_send: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void,
    soup_message_new: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void,
    soup_message_set_flags: unsafe extern "C" fn(*mut c_void, c_uint),
    soup_message_get_status: unsafe extern "C" fn(*mut c_void) -> c_uint,
    soup_message_get_request_headers: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    soup_message_get_response_headers: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    soup_message_headers_append: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    soup_message_headers_get_one: unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char,
});

library!(Gio {
    g_cancellable_new: unsafe extern "C" fn() -> *mut c_void,
    g_cancellable_cancel: unsafe extern "C" fn(*mut c_void),
    g_input_stream_read: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *mut *mut GError) -> isize,
    g_input_stream_close: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> gboolean,
});

library!(GObjectRef {
    g_object_unref: unsafe extern "C" fn(*mut c_void),
});

/// libsoup 3, for fetching with headers ourselves (see `soup`).
pub struct SoupApi {
    pub soup: Soup,
    pub gio: Gio,
    pub gobject: GObjectRef,
    pub glib: Glib,
    _libraries: Vec<Library>,
}

// SAFETY: function pointers into C libraries that are never unloaded;
// the `soup` module keeps each session on one thread.
unsafe impl Send for SoupApi {}
// SAFETY: as above; nothing in the table changes after loading.
unsafe impl Sync for SoupApi {}

#[cfg(target_os = "linux")]
const SOUP_NAMES: [&str; 4] = [
    "libsoup-3.0.so.0",
    "libgio-2.0.so.0",
    "libgobject-2.0.so.0",
    "libglib-2.0.so.0",
];
#[cfg(target_os = "macos")]
const SOUP_NAMES: [&str; 4] = [
    "libsoup-3.0.0.dylib",
    "libgio-2.0.0.dylib",
    "libgobject-2.0.0.dylib",
    "libglib-2.0.0.dylib",
];
#[cfg(target_os = "windows")]
const SOUP_NAMES: [&str; 4] = [
    "soup-3.0-0.dll",
    "gio-2.0-0.dll",
    "gobject-2.0-0.dll",
    "glib-2.0-0.dll",
];
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const SOUP_NAMES: [&str; 4] = [
    "libsoup-3.0.so",
    "libgio-2.0.so",
    "libgobject-2.0.so",
    "libglib-2.0.so",
];

/// Loads libsoup 3 once per process, after GStreamer (whose folders it
/// shares).
pub fn soup_api() -> Result<&'static SoupApi, &'static str> {
    static SOUP: OnceLock<Result<SoupApi, String>> = OnceLock::new();
    SOUP.get_or_init(|| {
        let mut libraries = Vec::with_capacity(SOUP_NAMES.len());
        for name in SOUP_NAMES {
            libraries
                .push(open(name).map_err(|error| format!("libsoup 3 is not installed ({error})"))?);
        }
        // SAFETY: each library is the one the table's signatures describe.
        unsafe {
            Ok(SoupApi {
                soup: Soup::load(&libraries[0])?,
                gio: Gio::load(&libraries[1])?,
                gobject: GObjectRef::load(&libraries[2])?,
                glib: Glib::load(&libraries[3])?,
                _libraries: libraries,
            })
        }
    })
    .as_ref()
    .map_err(String::as_str)
}

library!(Gst {
    gst_init_check: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char, *mut *mut GError) -> gboolean,
    gst_version: unsafe extern "C" fn(*mut c_uint, *mut c_uint, *mut c_uint, *mut c_uint),
    gst_element_get_factory: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_object_get_name: unsafe extern "C" fn(*mut c_void) -> *mut c_char,
    gst_caps_get_features: unsafe extern "C" fn(*const c_void, c_uint) -> *mut c_void,
    gst_caps_features_contains: unsafe extern "C" fn(*const c_void, *const c_char) -> gboolean,
    gst_caps_features_is_any: unsafe extern "C" fn(*const c_void) -> gboolean,
    gst_element_factory_get_metadata: unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char,
    gst_element_factory_make: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void,
    gst_parse_bin_from_description: unsafe extern "C" fn(*const c_char, gboolean, *mut *mut GError) -> *mut c_void,
    gst_bin_get_by_name: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    gst_object_unref: unsafe extern "C" fn(*mut c_void),
    gst_object_ref_sink: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    #[cfg(feature = "planar")]
    gst_mini_object_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_mini_object_unref: unsafe extern "C" fn(*mut c_void),
    #[cfg(all(target_os = "linux", feature = "deferred-stop"))]
    gst_element_get_state: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int, u64) -> c_int,
    #[cfg(all(target_os = "linux", feature = "deferred-stop"))]
    gst_element_call_async: unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void, *mut c_void), *mut c_void, unsafe extern "C" fn(*mut c_void)),
    gst_element_set_state: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    gst_element_get_bus: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_element_get_static_pad: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    gst_element_query_position: unsafe extern "C" fn(*mut c_void, c_int, *mut i64) -> gboolean,
    gst_element_query_duration: unsafe extern "C" fn(*mut c_void, c_int, *mut i64) -> gboolean,
    gst_element_seek_simple: unsafe extern "C" fn(*mut c_void, c_int, c_int, i64) -> gboolean,
    gst_element_query: unsafe extern "C" fn(*mut c_void, *mut c_void) -> gboolean,
    gst_query_new_buffering: unsafe extern "C" fn(c_int) -> *mut c_void,
    gst_query_parse_buffering_range: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut i64, *mut i64, *mut i64),
    gst_query_get_n_buffering_ranges: unsafe extern "C" fn(*mut c_void) -> c_uint,
    gst_query_parse_nth_buffering_range: unsafe extern "C" fn(*mut c_void, c_uint, *mut i64, *mut i64) -> gboolean,
    gst_bus_pop: unsafe extern "C" fn(*mut c_void) -> *mut GstMessage,
    gst_message_parse_error: unsafe extern "C" fn(*mut GstMessage, *mut *mut GError, *mut *mut c_char),
    gst_message_parse_state_changed: unsafe extern "C" fn(*mut GstMessage, *mut c_int, *mut c_int, *mut c_int),
    gst_message_parse_buffering: unsafe extern "C" fn(*mut GstMessage, *mut c_int),
    gst_message_parse_tag: unsafe extern "C" fn(*mut GstMessage, *mut *mut c_void),
    gst_message_parse_qos_stats: unsafe extern "C" fn(*mut GstMessage, *mut c_int, *mut u64, *mut u64),
    gst_message_get_structure: unsafe extern "C" fn(*mut GstMessage) -> *const c_void,
    gst_tag_list_get_string: unsafe extern "C" fn(*const c_void, *const c_char, *mut *mut c_char) -> gboolean,
    gst_pad_add_probe: unsafe extern "C" fn(*mut c_void, c_uint, unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> c_int, *mut c_void, Option<GDestroyNotify>) -> std::ffi::c_ulong,
    gst_pad_remove_probe: unsafe extern "C" fn(*mut c_void, std::ffi::c_ulong),
    gst_pad_get_parent_element: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_pad_get_current_caps: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    #[cfg(all(test, any(target_os = "linux", feature = "planar", feature = "short-queue")))]
    gst_caps_from_string: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    gst_caps_get_structure: unsafe extern "C" fn(*const c_void, c_uint) -> *const c_void,
    gst_structure_get_name: unsafe extern "C" fn(*const c_void) -> *const c_char,
    gst_structure_get_int: unsafe extern "C" fn(*const c_void, *const c_char, *mut c_int) -> gboolean,
    gst_structure_get_fraction: unsafe extern "C" fn(*const c_void, *const c_char, *mut c_int, *mut c_int) -> gboolean,
    gst_structure_get_string: unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_char,
    gst_structure_new_empty: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    gst_structure_set: unsafe extern "C" fn(*mut c_void, *const c_char, ...),
    gst_structure_free: unsafe extern "C" fn(*mut c_void),
    gst_structure_to_string: unsafe extern "C" fn(*const c_void) -> *mut c_char,
    gst_sample_get_buffer: unsafe extern "C" fn(*mut c_void) -> *mut GstBuffer,
    gst_sample_get_caps: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    #[cfg(feature = "planar")]
    gst_buffer_new_wrapped_full: unsafe extern "C" fn(c_uint, *mut c_void, usize, usize, usize, *mut c_void, Option<GDestroyNotify>) -> *mut GstBuffer,
    gst_buffer_map: unsafe extern "C" fn(*mut GstBuffer, *mut GstMapInfo, c_int) -> gboolean,
    gst_buffer_unmap: unsafe extern "C" fn(*mut GstBuffer, *mut GstMapInfo),
    gst_filename_to_uri: unsafe extern "C" fn(*const c_char, *mut *mut GError) -> *mut c_char,
});

/// `GstVideoColorimetry`: range, matrix, transfer and primaries.
#[repr(C)]
pub struct GstVideoColorimetry {
    pub range: c_int,
    pub matrix: c_int,
    pub transfer: c_int,
    pub primaries: c_int,
}

// Public GStreamer 1.x ABI. Keep the reserved union and plane counts
// in sync with video-info.h and video-frame.h, including on 32-bit.
#[cfg(feature = "planar")]
#[repr(C)]
pub struct GstVideoInfo {
    pub format: *const c_void,
    pub interlace: c_int,
    pub flags: c_uint,
    pub width: c_int,
    pub height: c_int,
    pub size: usize,
    pub views: c_int,
    pub chroma_site: c_int,
    pub colour: GstVideoColorimetry,
    pub par_n: c_int,
    pub par_d: c_int,
    pub fps_n: c_int,
    pub fps_d: c_int,
    pub offsets: [usize; 4],
    pub strides: [c_int; 4],
    pub reserved: [*mut c_void; 4],
}

#[cfg(feature = "planar")]
#[repr(C)]
pub struct GstVideoFrame {
    pub info: GstVideoInfo,
    pub flags: c_uint,
    pub buffer: *mut GstBuffer,
    pub meta: *mut c_void,
    pub id: c_int,
    pub data: [*mut c_void; 4],
    pub maps: [GstMapInfo; 4],
    pub reserved: [*mut c_void; 4],
}

#[cfg(feature = "planar")]
library!(Video {
    gst_video_info_from_caps: unsafe extern "C" fn(*mut GstVideoInfo, *const c_void) -> gboolean,
    gst_video_info_set_format: unsafe extern "C" fn(*mut GstVideoInfo, c_int, c_uint, c_uint) -> gboolean,
    gst_video_format_from_string: unsafe extern "C" fn(*const c_char) -> c_int,
    gst_video_converter_new: unsafe extern "C" fn(*const GstVideoInfo, *const GstVideoInfo, *mut c_void) -> *mut c_void,
    gst_video_converter_free: unsafe extern "C" fn(*mut c_void),
    gst_video_frame_map: unsafe extern "C" fn(*mut GstVideoFrame, *const GstVideoInfo, *mut GstBuffer, c_int) -> gboolean,
    gst_video_frame_unmap: unsafe extern "C" fn(*mut GstVideoFrame),
    gst_video_converter_frame: unsafe extern "C" fn(*mut c_void, *const GstVideoFrame, *mut GstVideoFrame),
});

library!(GstColour {
    gst_video_color_matrix_from_iso: unsafe extern "C" fn(c_uint) -> c_int,
    gst_video_transfer_function_from_iso: unsafe extern "C" fn(c_uint) -> c_int,
    gst_video_color_primaries_from_iso: unsafe extern "C" fn(c_uint) -> c_int,
    gst_video_colorimetry_to_string: unsafe extern "C" fn(*const GstVideoColorimetry) -> *mut c_char,
});

#[cfg(target_os = "linux")]
#[repr(C)]
pub struct GPollFD {
    pub fd: c_int,
    pub events: u16,
    pub revents: u16,
}

#[cfg(target_os = "linux")]
library!(BusPoll {
    gst_bus_get_pollfd: unsafe extern "C" fn(*mut c_void, *mut GPollFD),
});

library!(GstApp {
    gst_app_sink_set_callbacks: unsafe extern "C" fn(
        *mut c_void,
        *const GstAppSinkCallbacks,
        *mut c_void,
        Option<GDestroyNotify>,
    ),
    gst_app_sink_pull_sample: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_app_sink_pull_preroll: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gst_app_sink_try_pull_preroll: unsafe extern "C" fn(*mut c_void, GstClockTime) -> *mut c_void,
    gst_app_sink_try_pull_sample: unsafe extern "C" fn(*mut c_void, GstClockTime) -> *mut c_void,
});

/// Every library this backend uses, loaded and initialised.
pub struct Api {
    pub glib: Glib,
    pub gobject: GObject,
    pub gst: Gst,
    #[cfg(target_os = "linux")]
    pub bus_poll: Option<BusPoll>,
    pub app: GstApp,
    /// Colorimetry from ISO code points (GStreamer 1.18 and later).
    pub colour: Option<GstColour>,
    #[cfg(feature = "planar")]
    pub video: Option<Video>,
    /// GStreamer's version, for logs and the experiment's notes.
    pub version: (u32, u32, u32),
    // Unloading GStreamer while its threads run would crash; the libraries
    // stay loaded for the life of the process.
    _libraries: Vec<Library>,
}

// SAFETY: the table holds function pointers into thread-safe C libraries
// and the libraries themselves, which are never unloaded.
unsafe impl Send for Api {}
// SAFETY: as above; nothing in the table changes after loading.
unsafe impl Sync for Api {}

#[cfg(target_os = "linux")]
const NAMES: [&str; 5] = [
    "libglib-2.0.so.0",
    "libgobject-2.0.so.0",
    "libgstreamer-1.0.so.0",
    "libgstapp-1.0.so.0",
    // Unused symbols, but its presence means plugins-base is installed.
    "libgstvideo-1.0.so.0",
];
#[cfg(target_os = "macos")]
const NAMES: [&str; 5] = [
    "libglib-2.0.0.dylib",
    "libgobject-2.0.0.dylib",
    "libgstreamer-1.0.0.dylib",
    "libgstapp-1.0.0.dylib",
    "libgstvideo-1.0.0.dylib",
];
#[cfg(target_os = "windows")]
const NAMES: [&str; 5] = [
    "glib-2.0-0.dll",
    "gobject-2.0-0.dll",
    "gstreamer-1.0-0.dll",
    "gstapp-1.0-0.dll",
    "gstvideo-1.0-0.dll",
];
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const NAMES: [&str; 5] = [
    "libglib-2.0.so",
    "libgobject-2.0.so",
    "libgstreamer-1.0.so",
    "libgstapp-1.0.so",
    "libgstvideo-1.0.so",
];

/// Loads and initialises GStreamer once per process. The error says what
/// was missing, for a person.
pub fn api() -> Result<&'static Api, &'static str> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(load).as_ref().map_err(String::as_str)
}

/// Where GStreamer lives on macOS when it is not on the loader's own path:
/// Homebrew on Apple silicon, Homebrew on Intel and MacPorts, and the
/// official framework. The loader's default fallback path covers only
/// `/usr/local/lib` of these.
#[cfg(target_os = "macos")]
const DIRECTORIES: [&str; 4] = [
    "/opt/homebrew/lib",
    "/usr/local/lib",
    "/opt/local/lib",
    "/Library/Frameworks/GStreamer.framework/Versions/1.0/lib",
];
#[cfg(not(target_os = "macos"))]
const DIRECTORIES: [&str; 0] = [];

/// Lets Windows find libraries in `directory` for the rest of the
/// process: GStreamer loads its plugins later, and they need the libraries
/// beside GStreamer's own, which are not on `PATH`.
#[cfg(target_os = "windows")]
fn add_dll_directory(directory: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let wide: Vec<u16> = directory
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: kernel32 is loaded in every process, and
        // `SetDllDirectoryW` takes a null-terminated wide string that it
        // copies.
        let set = unsafe {
            Library::new("kernel32.dll").and_then(|kernel| {
                let set: libloading::Symbol<unsafe extern "system" fn(*const u16) -> i32> =
                    kernel.get(b"SetDllDirectoryW\0")?;
                Ok(set(wide.as_ptr()))
            })
        };
        if !matches!(set, Ok(result) if result != 0) {
            eprintln!(
                "gpui-av-gstreamer: could not add {} to the library search path",
                directory.display()
            );
        }
    });
}

/// Where the official GStreamer installer puts its libraries on Windows:
/// the folder its environment variable names, else the default one. The
/// installer does not add it to `PATH`.
#[cfg(target_os = "windows")]
fn windows_directories() -> Vec<std::path::PathBuf> {
    let mut directories = Vec::new();
    for variable in [
        "GSTREAMER_1_0_ROOT_MSVC_X86_64",
        "GSTREAMER_1_0_ROOT_X86_64",
    ] {
        if let Some(root) = std::env::var_os(variable) {
            directories.push(std::path::Path::new(&root).join("bin"));
        }
    }
    directories.push(std::path::PathBuf::from(
        r"C:\Program Files\gstreamer\1.0\msvc_x86_64\bin",
    ));
    directories
}

/// Loads `name` from the loader's own path, or else from the first of
/// [`DIRECTORIES`] that has it.
pub(crate) fn open(name: &str) -> Result<Library, String> {
    // SAFETY: these are the system's GLib and GStreamer libraries, whose
    // initialisers are safe to run on any thread.
    let first = unsafe { Library::new(name) };
    let error = match first {
        Ok(library) => return Ok(library),
        Err(error) => error,
    };
    for directory in DIRECTORIES {
        let path = std::path::Path::new(directory).join(name);
        if path.exists() {
            // SAFETY: as above.
            return unsafe { Library::new(&path) }
                .map_err(|error| format!("{}: {error}", path.display()));
        }
    }
    #[cfg(target_os = "windows")]
    for directory in windows_directories() {
        let path = directory.join(name);
        if path.exists() {
            add_dll_directory(&directory);
            // The libraries GStreamer's own need sit beside it, and Windows
            // only looks there for a library loaded by path when told to.
            const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
            // SAFETY: as above.
            return unsafe {
                libloading::os::windows::Library::load_with_flags(
                    &path,
                    LOAD_WITH_ALTERED_SEARCH_PATH,
                )
            }
            .map(Library::from)
            .map_err(|error| format!("{}: {error}", path.display()));
        }
    }
    Err(format!("{name}: {error}"))
}

fn load() -> Result<Api, String> {
    let mut libraries = Vec::with_capacity(NAMES.len());
    for name in NAMES {
        let library =
            open(name).map_err(|error| format!("GStreamer 1.x is not installed ({error})"))?;
        libraries.push(library);
    }
    // SAFETY: each library is the one the table's signatures describe.
    let (glib, gobject, gst, app) = unsafe {
        (
            Glib::load(&libraries[0])?,
            GObject::load(&libraries[1])?,
            Gst::load(&libraries[2])?,
            GstApp::load(&libraries[3])?,
        )
    };
    // SAFETY: libgstvideo, which the signatures describe.
    let colour = unsafe { GstColour::load(&libraries[4]) }.ok();
    let mut error = std::ptr::null_mut();
    // SAFETY: gst_init_check accepts null arguments and is safe to call
    // more than once; a failure fills `error`.
    if unsafe { (gst.gst_init_check)(std::ptr::null_mut(), std::ptr::null_mut(), &mut error) } == 0
    {
        // SAFETY: on failure `error` is a GError we own, or null.
        let message = unsafe { take_error(&glib, error) }
            .map(|(_, _, message)| message)
            .unwrap_or_default();
        return Err(format!("GStreamer did not start: {message}"));
    }
    let (mut major, mut minor, mut micro, mut nano) = (0, 0, 0, 0);
    // SAFETY: plain out parameters.
    unsafe { (gst.gst_version)(&mut major, &mut minor, &mut micro, &mut nano) };
    Ok(Api {
        glib,
        gobject,
        gst,
        app,
        colour,
        // SAFETY: libgstvideo from the same runtime. Keep BGRA if unavailable.
        #[cfg(feature = "planar")]
        video: unsafe { Video::load(&libraries[4]) }.ok(),
        #[cfg(target_os = "linux")]
        // SAFETY: the same libgstreamer used by Gst, optional since 1.14.
        bus_poll: unsafe { BusPoll::load(&libraries[2]) }.ok(),
        version: (major, minor, micro),
        _libraries: libraries,
    })
}

/// Reads and frees a GError: its domain's name, code and message.
///
/// # Safety
/// `error` must be null or a GError the caller owns.
pub unsafe fn take_error(glib: &Glib, error: *mut GError) -> Option<(String, c_int, String)> {
    if error.is_null() {
        return None;
    }
    // SAFETY: a valid GError, per the contract.
    unsafe {
        let domain = string((glib.g_quark_to_string)((*error).domain)).unwrap_or_default();
        let code = (*error).code;
        let message = string((*error).message).unwrap_or_default();
        (glib.g_error_free)(error);
        Some((domain, code, message))
    }
}

/// Copies a C string, if there is one.
///
/// # Safety
/// `pointer` must be null or a NUL-terminated string.
pub unsafe fn string(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: per the contract.
    Some(
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// GStreamer's colorimetry text (`1:3:5:1` and the like) for ISO/IEC
/// 23091-2 code points.
pub fn colorimetry_from_iso(
    api: &Api,
    primaries: u16,
    transfer: u16,
    matrix: u16,
    full_range: bool,
) -> Option<String> {
    let colour = api.colour.as_ref()?;
    // SAFETY: plain conversions, and a string we own and free.
    unsafe {
        let colorimetry = GstVideoColorimetry {
            // GST_VIDEO_COLOR_RANGE_0_255 or _16_235.
            range: if full_range { 1 } else { 2 },
            matrix: (colour.gst_video_color_matrix_from_iso)(c_uint::from(matrix)),
            transfer: (colour.gst_video_transfer_function_from_iso)(c_uint::from(transfer)),
            primaries: (colour.gst_video_color_primaries_from_iso)(c_uint::from(primaries)),
        };
        let text = (colour.gst_video_colorimetry_to_string)(&colorimetry);
        let owned = string(text);
        if !text.is_null() {
            (api.glib.g_free)(text as *mut c_void);
        }
        owned
    }
}
