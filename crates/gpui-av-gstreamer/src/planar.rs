//! Convert a clocked I420 sample directly into a GPUI image allocation.
use crate::ffi::{Api, GST_MAP_READ, GstBuffer, GstVideoFrame, GstVideoInfo, Video};
use std::{ffi::c_void, ptr};

pub(crate) struct Converter {
    api: &'static Api,
    video: &'static Video,
    caps: *mut c_void,
    input: GstVideoInfo,
    output: GstVideoInfo,
    raw: *mut c_void,
}

// SAFETY: the session mutex serializes all calls, including deferred
// preroll on the UI thread. All owned data is independent of a calling
// thread and no buffer mapping or async converter work survives a call.
unsafe impl Send for Converter {}

impl Converter {
    /// # Safety
    /// The caller holds a reference to the sample with these fixed caps.
    pub(crate) unsafe fn new(api: &'static Api, caps: *mut c_void) -> Option<Self> {
        let video = api.video.as_ref()?;
        // SAFETY: C-initialized plain structs. Both infos and the caps
        // stay valid for the converter's full lifetime.
        unsafe {
            let mut input: GstVideoInfo = std::mem::zeroed();
            let mut output: GstVideoInfo = std::mem::zeroed();
            if (video.gst_video_info_from_caps)(&mut input, caps) == 0 {
                return None;
            }
            let format = (video.gst_video_format_from_string)(c"BGRA".as_ptr());
            let w = u32::try_from(input.width).ok()?;
            let h = u32::try_from(input.height).ok()?;
            if w == 0
                || h == 0
                || format == 0
                || (video.gst_video_info_set_format)(&mut output, format, w, h) == 0
            {
                return None;
            }
            output.fps_n = input.fps_n;
            output.fps_d = input.fps_d;
            output.par_n = input.par_n;
            output.par_d = input.par_d;
            let raw = (video.gst_video_converter_new)(&input, &output, ptr::null_mut());
            if raw.is_null() {
                return None;
            }
            let caps = (api.gst.gst_mini_object_ref)(caps);
            Some(Self {
                api,
                video,
                caps,
                input,
                output,
                raw,
            })
        }
    }

    pub(crate) fn matches(&self, caps: *mut c_void) -> bool {
        // Retaining the immutable caps also prevents address reuse.
        self.caps == caps
    }

    /// # Safety
    /// The sample must own this buffer and have our negotiated caps.
    pub(crate) unsafe fn convert(&mut self, buffer: *mut GstBuffer) -> Option<Vec<u8>> {
        let mut bytes = vec![0u8; self.output.size];
        let video = self.video;
        let gst = &self.api.gst;
        // SAFETY: wrap memory borrowed from bytes with no free callback.
        // Map using the actual plane strides. Conversion is synchronous,
        // and both maps and the wrapper are released before returning.
        unsafe {
            let mut src: GstVideoFrame = std::mem::zeroed();
            if (video.gst_video_frame_map)(&mut src, &self.input, buffer, GST_MAP_READ) == 0 {
                return None;
            }
            let out = (gst.gst_buffer_new_wrapped_full)(
                0,
                bytes.as_mut_ptr().cast(),
                bytes.len(),
                0,
                bytes.len(),
                ptr::null_mut(),
                None,
            );
            let mut dest: GstVideoFrame = std::mem::zeroed();
            const GST_MAP_WRITE: i32 = 2;
            let ready = !out.is_null()
                && (video.gst_video_frame_map)(&mut dest, &self.output, out, GST_MAP_WRITE) != 0;
            if ready {
                (video.gst_video_converter_frame)(self.raw, &src, &mut dest);
                (video.gst_video_frame_unmap)(&mut dest);
            }
            if !out.is_null() {
                (gst.gst_mini_object_unref)(out.cast());
            }
            (video.gst_video_frame_unmap)(&mut src);
            ready.then_some(bytes)
        }
    }
}
impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: both references belong to this converter.
        unsafe {
            (self.video.gst_video_converter_free)(self.raw);
            (self.api.gst.gst_mini_object_unref)(self.caps);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compare the exact same mapped samples against videoconvert.
    #[test]
    #[ignore = "needs GStreamer and GPUI_AV_PLANES fixtures"]
    fn matches_videoconvert() {
        use std::ffi::CString;
        use std::io::Read;
        use std::path::PathBuf;
        let dir = PathBuf::from(std::env::var_os("GPUI_AV_PLANES").expect("GPUI_AV_PLANES"));
        let api = crate::ffi::api().unwrap();
        let caps_text =
            CString::new(std::fs::read_to_string(dir.join("caps")).unwrap().trim()).unwrap();
        // SAFETY: the fixture describes fixed raw I420 caps. Converter
        // retains them, and each buffer borrows one complete input frame
        // only until it is unreffed after synchronous conversion.
        unsafe {
            let caps = (api.gst.gst_caps_from_string)(caps_text.as_ptr());
            assert!(!caps.is_null());
            let mut converter = Converter::new(api, caps).unwrap();
            (api.gst.gst_mini_object_unref)(caps);
            let mut input = std::fs::File::open(dir.join("i420")).unwrap();
            let mut expected = std::fs::File::open(dir.join("bgra")).unwrap();
            let mut frame = vec![0u8; converter.input.size];
            let mut reference = vec![0u8; converter.output.size];
            let count = input.metadata().unwrap().len() as usize / frame.len();
            assert!(count > 0);
            assert_eq!(
                input.metadata().unwrap().len() as usize,
                count * frame.len()
            );
            assert_eq!(
                expected.metadata().unwrap().len() as usize,
                count * reference.len()
            );
            for index in 0..count {
                input.read_exact(&mut frame).unwrap();
                expected.read_exact(&mut reference).unwrap();
                let buffer = (api.gst.gst_buffer_new_wrapped_full)(
                    0,
                    frame.as_mut_ptr().cast(),
                    frame.len(),
                    0,
                    frame.len(),
                    ptr::null_mut(),
                    None,
                );
                assert!(!buffer.is_null());
                let actual = converter.convert(buffer).unwrap();
                (api.gst.gst_mini_object_unref)(buffer.cast());
                assert_eq!(actual.len(), reference.len());
                let mismatches = actual
                    .iter()
                    .zip(&reference)
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(mismatches, 0, "frame {index}");
            }
            eprintln!("Matched {count} frames of {} bytes each", reference.len());
        }
    }
}
