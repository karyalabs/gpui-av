//! Observe negotiation only on request. Never print complete caps, source
//! properties or tags, which can include private data or codec payloads.
use super::{Api, Caps, Object, ffi};
use std::ffi::{CStr, c_void};
use std::io::Write;
use std::ptr;

/// # Safety
/// The caller owns a live playbin.
pub(super) unsafe fn watch_decoders(api: &Api, playbin: *mut c_void) {
    // SAFETY: playbin owns this signal, which takes no user data.
    unsafe {
        (api.gobject.g_signal_connect_data)(
            playbin,
            c"element-setup".as_ptr(),
            on_element as *mut c_void,
            ptr::null_mut(),
            None,
            0,
        );
    }
}

fn media_decoder(class: &str) -> bool {
    class.split('/').any(|s| s == "Decoder")
        && class
            .split('/')
            .any(|s| matches!(s, "Video" | "Audio" | "Image"))
}

unsafe extern "C" fn on_element(_: *mut c_void, element: *mut c_void, _: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    // SAFETY: element-setup borrows the element. Its factory owns its
    // class string. gst_object_get_name returns a separate allocation.
    unsafe {
        let factory = (api.gst.gst_element_get_factory)(element);
        if factory.is_null() {
            return;
        }
        let class = (api.gst.gst_element_factory_get_metadata)(factory, c"klass".as_ptr());
        if !ffi::string(class).as_deref().is_some_and(media_decoder) {
            return;
        }
        let raw = (api.gst.gst_object_get_name)(factory);
        if let Some(name) = ffi::string(raw) {
            (api.glib.g_free)(raw.cast());
            watch_pad(api, element, c"src", &name);
        }
    }
}

/// # Safety
/// The element must be live during this call.
pub(super) unsafe fn watch_pad(api: &Api, element: *mut c_void, name: &CStr, label: &str) {
    // SAFETY: the returned pad is owned. Its signal owns just a label,
    // never a reference to the pad or decoder. No per-frame callbacks.
    unsafe {
        let raw = (api.gst.gst_element_get_static_pad)(element, name.as_ptr());
        if raw.is_null() {
            return;
        }
        let pad = Object(raw);
        (api.gobject.g_signal_connect_data)(
            pad.0,
            c"notify::caps".as_ptr(),
            negotiated as *mut c_void,
            Box::into_raw(Box::new(label.to_owned())).cast(),
            Some(release),
            0,
        );
    }
}

unsafe extern "C" fn release(data: *mut c_void, _: *mut c_void) {
    // SAFETY: the signal releases the label allocated in watch_pad once.
    drop(unsafe { Box::from_raw(data.cast::<String>()) });
}

// Only emit simple format names, even for a third-party plugin.
fn format_name(format: Option<&str>) -> &str {
    format
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 48
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        })
        .unwrap_or("unknown")
}

unsafe extern "C" fn negotiated(pad: *mut c_void, _: *mut c_void, data: *mut c_void) {
    let Ok(api) = ffi::api() else { return };
    let gst = &api.gst;
    // SAFETY: the signal borrows the pad and label for this callback.
    // The owned current caps keep features and format alive. Current
    // caps are fixed when negotiated, and null when the pad resets.
    unsafe {
        let label = &*data.cast::<String>();
        let raw = (gst.gst_pad_get_current_caps)(pad);
        if raw.is_null() {
            return;
        }
        let caps = Caps { api, raw };
        let structure = (gst.gst_caps_get_structure)(caps.raw, 0);
        if structure.is_null() {
            return;
        }
        let format = ffi::string((gst.gst_structure_get_string)(
            structure,
            c"format".as_ptr(),
        ));
        let features = (gst.gst_caps_get_features)(caps.raw, 0);
        let memory = if features.is_null() || (gst.gst_caps_features_is_any)(features) != 0 {
            "unknown"
        } else {
            [
                c"memory:DMABuf",
                c"memory:VAMemory",
                c"memory:VASurface",
                c"memory:CUDAMemory",
                c"memory:GLMemory",
                c"memory:D3D11Memory",
                c"memory:D3D12Memory",
                c"memory:VulkanImage",
                c"memory:SystemMemory",
            ]
            .into_iter()
            .find(|f| (gst.gst_caps_features_contains)(features, f.as_ptr()) != 0)
            .and_then(|f| f.to_str().ok())
            .unwrap_or("other")
        };
        let _ = writeln!(
            std::io::stderr(),
            "gpui-av-gstreamer: negotiated {label} format={} caps={memory}",
            format_name(format.as_deref())
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_simple_format_tokens_are_logged() {
        for format in ["P010_10LE", "DMA_DRM", "I420", "F32LE"] {
            assert_eq!(format_name(Some(format)), format);
        }
        for invalid in [
            None,
            Some(""),
            Some("format\naddress"),
            Some("https://private.example"),
        ] {
            assert_eq!(format_name(invalid), "unknown");
        }
    }

    #[test]
    fn watches_only_picture_and_sound_decoders() {
        for class in [
            "Codec/Decoder/Video/Hardware",
            "Codec/Decoder/Audio",
            "Codec/Decoder/Image",
        ] {
            assert!(media_decoder(class));
        }
        for class in [
            "Codec/Decoder",
            "Codec/Encoder/Video",
            "Codec/Decoder/Subtitle",
            "Sink/Audio",
            "Codec/Parser/Video",
        ] {
            assert!(!media_decoder(class));
        }
    }
}
