//! Executable design cases, deliberately outside the public API.
//! Credits and source links in ../README.md (Alhazen, Plays, gpui-media, Jellybeam).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Route {
    // A decoder or filter guarantees display-ready SDR on this path.
    SdrImage,
    // The scene shader knows the transfer, range, primaries and matrix.
    Planes10,
    // Same guarantee, with import and lifetime support on a specific device.
    Import10(u64),
    // A separate native view cannot participate in arbitrary scene clipping.
    NativeView,
}

#[derive(Clone, Copy)]
struct Output {
    scene_required: bool,
    device: u64,
    // None if the compositor cannot actually output extended-range pixels.
    headroom: Option<f32>,
}

#[derive(Debug, PartialEq)]
enum Light {
    Sdr,
    MapToSdr,
    Extended(f32),
}

// Candidates are ordered by measured cost for this adapter. Each exact
// format must have been offered by the source AND accepted by the renderer.
// For HDR, prefer a working extended output, then the cheapest SDR route.
fn select(hdr: bool, output: Output, candidates: &[Route]) -> Option<(Route, Light)> {
    let mut fallback = None;
    for &route in candidates {
        match route {
            Route::NativeView if output.scene_required => continue,
            Route::Import10(id) if id != output.device => continue,
            _ => {}
        }
        if !hdr {
            return Some((route, Light::Sdr));
        }
        if route != Route::SdrImage
            && let Some(h) = output.headroom
            && h.is_finite()
            && h > 1.0
        {
            return Some((route, Light::Extended(h)));
        }
        fallback.get_or_insert((
            route,
            if route == Route::SdrImage {
                Light::Sdr
            } else {
                Light::MapToSdr
            },
        ));
    }
    fallback
}

const INLINE: Output = Output {
    scene_required: true,
    device: 2,
    headroom: Some(3.),
};

#[test]
fn inline_rejects_siblings_and_foreign_handles() {
    assert_eq!(
        select(true, INLINE, &[Route::NativeView, Route::Import10(1)]),
        None
    );
    assert_eq!(
        select(true, INLINE, &[Route::Import10(1), Route::Planes10]),
        Some((Route::Planes10, Light::Extended(3.)))
    );
}

#[test]
fn native_only_when_permitted() {
    let full = Output {
        scene_required: false,
        ..INLINE
    };
    assert_eq!(
        select(true, full, &[Route::NativeView]),
        Some((Route::NativeView, Light::Extended(3.)))
    );
}

#[test]
fn preserve_dynamic_range_when_available_and_replan_on_change() {
    let options = [Route::SdrImage, Route::Import10(2), Route::Planes10];
    assert_eq!(
        select(true, INLINE, &options),
        Some((Route::Import10(2), Light::Extended(3.)))
    );
    for headroom in [None, Some(1.), Some(f32::NAN), Some(f32::INFINITY)] {
        let moved = Output { headroom, ..INLINE };
        assert_eq!(
            select(true, moved, &options),
            Some((Route::SdrImage, Light::Sdr))
        );
        assert_eq!(
            select(true, moved, &[Route::Planes10]),
            Some((Route::Planes10, Light::MapToSdr))
        );
    }
}

#[test]
fn image_only_cannot_promise_hdr_and_sdr_never_expands() {
    assert_eq!(
        select(true, INLINE, &[Route::SdrImage]),
        Some((Route::SdrImage, Light::Sdr))
    );
    assert_eq!(
        select(false, INLINE, &[Route::Import10(2)]),
        Some((Route::Import10(2), Light::Sdr))
    );
}
