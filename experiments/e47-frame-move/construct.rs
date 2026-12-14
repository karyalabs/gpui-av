//! Build as a lab example at d12713d to compare with the old direct dependency.
use cpu_time::ProcessTime;
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use serde_json::json;
use smallvec::SmallVec;
use std::{
    hint::black_box,
    io::{self, Read},
    sync::Arc,
    time::Instant,
};

fn picture(width: u32, height: u32, source: &[u8], legacy: bool) -> Arc<RenderImage> {
    // Both paths still need to copy out of a borrowed decoder mapping.
    let pixels = source.to_vec();
    let original = pixels.as_ptr();
    let frame = Frame::new(RgbaImage::from_raw(width, height, pixels).unwrap());
    let image = if legacy {
        RenderImage::new(SmallVec::from_elem(frame, 1))
    } else {
        RenderImage::new([frame])
    };
    assert_eq!(image.as_bytes(0).unwrap().as_ptr() == original, !legacy);
    Arc::new(image)
}

fn main() {
    let mut source = Vec::new();
    io::stdin().read_to_end(&mut source).unwrap();
    let (width, height, frames) = [(640, 360, 240), (1920, 1080, 48), (3840, 2160, 12)]
        .into_iter()
        .find(|&(w, h, _)| source.len() == (w * h * 4) as usize)
        .expect("expected one packed BGRA frame at a supported size");
    for legacy in [true, false, false, true].repeat(2) {
        let mut previous = picture(width, height, &source, legacy);
        assert_eq!(previous.as_bytes(0).unwrap(), source);
        let cpu = ProcessTime::now();
        let start = Instant::now();
        for _ in 0..frames {
            previous = black_box(picture(width, height, black_box(&source), legacy));
        }
        let elapsed_ns = start.elapsed().as_nanos();
        let cpu_ns = cpu.elapsed().as_nanos();
        assert_eq!(previous.as_bytes(0).unwrap(), source);
        println!(
            "{}",
            json!({"width":width, "height":height, "frames":frames,
            "legacy":legacy, "elapsed_ns":elapsed_ns, "cpu_ns":cpu_ns})
        );
    }
}
