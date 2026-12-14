use std::any::Any;

use gpui::{
    App, Bounds, ContentMask, DevicePixels, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, LayoutId, ObjectFit, Pixels, Refineable, Size, Style, StyleRefinement,
    Styled, Window, size,
};

use crate::{Placement, VideoPlayer};

/// Draws a [`VideoPlayer`]'s picture. Size it like any other element:
///
/// ```no_run
/// # use gpui::{Entity, IntoElement, Styled};
/// # use gpui_av::{ObjectFit, VideoPlayer, video};
/// # fn render(player: &Entity<VideoPlayer>) -> impl IntoElement {
/// video(player).object_fit(ObjectFit::Contain).size_full()
/// # }
/// ```
pub fn video(player: &Entity<VideoPlayer>) -> Video {
    Video {
        player: player.clone(),
        object_fit: ObjectFit::Contain,
        overlay: false,
        letterbox: None,
        style: StyleRefinement::default(),
    }
}

/// The element [`video()`] returns.
pub struct Video {
    player: Entity<VideoPlayer>,
    object_fit: ObjectFit,
    overlay: bool,
    letterbox: Option<gpui::Hsla>,
    style: StyleRefinement,
}

impl Video {
    /// Fill the unused area around the picture, or the whole element
    /// while its dimensions are unknown. A transparent video still shows
    /// the parent through its pixels. Use a parent background to back it.
    pub fn letterbox_color(mut self, color: impl Into<gpui::Hsla>) -> Self {
        self.letterbox = Some(color.into());
        self
    }

    /// Permit a native child window above GPUI for lower CPU use on
    /// local X11. Use only for a single rectangular view without GPUI
    /// overlays, rounded corners or opacity. Other platforms and active
    /// subtitles keep the usual presenter.
    pub fn prefer_native_overlay(mut self, enabled: bool) -> Self {
        self.overlay = enabled;
        self
    }

    /// How the picture fits the element's bounds. The default is
    /// [`ObjectFit::Contain`]: the whole picture, letterboxed.
    pub fn object_fit(mut self, object_fit: ObjectFit) -> Self {
        self.object_fit = object_fit;
        self
    }
}

/// Where a picture of `natural_size` goes inside `bounds`.
fn fit(object_fit: &ObjectFit, bounds: Bounds<Pixels>, natural_size: Size<u32>) -> Bounds<Pixels> {
    let to_device = |pixels: u32| DevicePixels(i32::try_from(pixels).unwrap_or(i32::MAX));
    object_fit.get_bounds(
        bounds,
        size(
            to_device(natural_size.width),
            to_device(natural_size.height),
        ),
    )
}

/// A visible letterbox strip alone does not need a video presenter.
fn visible_picture(fitted: Bounds<Pixels>, clip: Bounds<Pixels>) -> bool {
    !clip.is_empty() && !fitted.intersect(&clip).is_empty()
}

// The two horizontal strips span the element. The vertical strips
// only span the picture's height, so the four rectangles never overlap.
fn bars(bounds: Bounds<Pixels>, picture: Bounds<Pixels>) -> [Bounds<Pixels>; 4] {
    let visible = bounds.intersect(&picture);
    let rect = |l, t, r, b| Bounds::from_corners(gpui::point(l, t), gpui::point(r, b));
    [
        rect(bounds.left(), bounds.top(), bounds.right(), visible.top()),
        rect(
            bounds.left(),
            visible.bottom(),
            bounds.right(),
            bounds.bottom(),
        ),
        rect(
            bounds.left(),
            visible.top(),
            visible.left(),
            visible.bottom(),
        ),
        rect(
            visible.right(),
            visible.top(),
            bounds.right(),
            visible.bottom(),
        ),
    ]
}

impl Element for Video {
    type RequestLayoutState = ();
    type PrepaintState = ();

    // The element keeps state from frame to frame (what the session
    // returned from `mount`), so it needs an identity: its player's.
    fn id(&self) -> Option<ElementId> {
        Some(ElementId::View(self.player.entity_id()))
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.refine(&self.style);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (natural_size, wants_frames) = {
            let player = self.player.read(cx);
            let size = player
                .natural_size()
                .filter(|_| player.state() != &crate::PlaybackState::Closed);
            (size, player.wants_frames())
        };
        // A scrolling parent can hide a non-empty element, or expose only
        // its bars. Keep layout and playback alive in either case.
        let clip = bounds.intersect(&window.content_mask().bounds);
        let fitted = natural_size
            .filter(|size| size.width > 0 && size.height > 0 && !clip.is_empty())
            .map(|size| fit(&self.object_fit, bounds, size));
        let picture = fitted.filter(|rect| visible_picture(*rect, clip));
        // Update the guard even when completely clipped. Dropping it
        // also unregisters this view from frame-ready notifications.
        if let Some(global_id) = global_id {
            window.with_element_state(global_id, |mounted: Option<Mounted>, window| {
                let guard = match (mounted, picture) {
                    (Some(Mounted(Some(guard))), Some(_)) => Some(guard),
                    (_, Some(_)) => Some(
                        self.player
                            .update(cx, |player, _| player.mount(window.current_view())),
                    ),
                    (_, None) => None,
                };
                ((), Mounted(guard))
            });
        }
        let Some(fitted) = picture else {
            if let Some(color) = self.letterbox
                && !clip.is_empty()
            {
                window.paint_quad(gpui::fill(bounds, color));
            }
            return;
        };
        if let Some(color) = self.letterbox {
            for bar in bars(bounds, fitted) {
                if !bar.is_empty() {
                    window.paint_quad(gpui::fill(bar, color));
                }
            }
        }
        let placement = Placement {
            bounds: fitted,
            clip,
        };
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.player.update(cx, |player, cx| {
                player.paint(placement, self.overlay, window, cx);
            });
        });
        if wants_frames {
            window.request_animation_frame();
        }
    }
}

/// What a session returned from `mount`, held while the element shows the
/// picture.
struct Mounted(Option<Box<dyn Any>>);

impl Styled for Video {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::*;

    fn square(side: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(side), px(side)),
        }
    }

    #[test]
    fn bars_fill_only_pixels_outside_the_picture() {
        let bounds = Bounds::new(point(px(8.), px(20.)), size(px(320.), px(240.)));
        for dimensions in [size(640, 360), size(360, 640), size(320, 240)] {
            for fit_mode in [ObjectFit::Contain, ObjectFit::Cover] {
                let picture = fit(&fit_mode, bounds, dimensions);
                let area = |b: Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
                let mut painted = area(bounds.intersect(&picture));
                for bar in bars(bounds, picture) {
                    assert!(bar.intersect(&picture).is_empty());
                    painted += area(bar);
                }
                assert_eq!(painted, area(bounds));
            }
        }
    }

    #[test]
    fn contain_letterboxes_a_wide_picture() {
        let placed = fit(&ObjectFit::Contain, square(200.), size(1920, 1080));
        assert_eq!(placed.size, size(px(200.), px(112.5)));
        assert_eq!(placed.origin, point(px(0.), px(43.75)));
    }

    #[test]
    fn a_clip_touching_only_the_bars_hides_the_picture() {
        let bounds = square(200.);
        let fitted = fit(&ObjectFit::Contain, bounds, size(1920, 1080));
        let strip = |bottom| Bounds::new(point(px(0.), px(0.)), size(px(200.), px(bottom)));
        assert!(!visible_picture(fitted, strip(43.75)));
        assert!(visible_picture(fitted, strip(44.)));
        assert!(!visible_picture(fitted, strip(0.)));
    }

    #[test]
    fn cover_respects_the_element_clip_even_when_the_picture_extends_outside() {
        let bounds = square(90.);
        let fitted = fit(&ObjectFit::Cover, bounds, size(1920, 1080));
        let mask = |x| Bounds::new(point(px(x), px(0.)), size(px(90.), px(90.)));
        assert!(!visible_picture(fitted, bounds.intersect(&mask(90.))));
        assert!(!visible_picture(fitted, bounds.intersect(&mask(-100.))));
        assert!(visible_picture(fitted, bounds.intersect(&mask(-89.))));
    }

    #[test]
    fn cover_overflows_the_bounds() {
        let placed = fit(&ObjectFit::Cover, square(90.), size(1920, 1080));
        assert_eq!(placed.size, size(px(160.), px(90.)));
        assert_eq!(placed.origin, point(px(-35.), px(0.)));
    }
}
