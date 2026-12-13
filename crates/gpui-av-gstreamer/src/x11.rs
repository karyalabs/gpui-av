//! Local X11 only. A child with an empty input shape leaves pointer
//! events with GPUI. Its background pixmap also restores paused frames
//! on expose without needing an event loop on this connection.

use gpui::{RenderImage, Window};
use gpui_av::Placement;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::render::{self, ConnectionExt as _, PictOp, Transform};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{self, ConnectionExt as _, ImageFormat, WindowClass};
use x11rb::rust_connection::RustConnection;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rectangle {
    x: i16,
    y: i16,
    width: u16,
    height: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    parent: u32,
    source: (u16, u16),
    size: (u16, u16),
    visible: Rectangle,
    offset: (i16, i16),
}

fn dimension(value: i32) -> Option<u16> {
    (1..=i16::MAX as i32)
        .contains(&value)
        .then_some(value as u16)
}

impl Layout {
    fn new(parent: u32, source: (u16, u16), placement: Placement, scale: f32) -> Option<Self> {
        let full = placement.bounds;
        let clip = full.intersect(&placement.clip);
        if clip.is_empty() {
            return None;
        }
        // Match Window::paint_image at half-pixel letterbox edges.
        let px = |value: gpui::Pixels| {
            let scaled = f32::from(value) * scale;
            (scaled.abs() - 0.5).ceil().copysign(scaled) as i32
        };
        let left = px(full.origin.x);
        let top = px(full.origin.y);
        let x = px(clip.origin.x);
        let y = px(clip.origin.y);
        Some(Self {
            parent,
            source,
            size: (
                dimension(px(full.right()).checked_sub(left)?)?,
                dimension(px(full.bottom()).checked_sub(top)?)?,
            ),
            visible: Rectangle {
                x: x.try_into().ok()?,
                y: y.try_into().ok()?,
                width: dimension(px(clip.right()).checked_sub(x)?)?,
                height: dimension(px(clip.bottom()).checked_sub(y)?)?,
            },
            offset: (
                x.checked_sub(left)?.try_into().ok()?,
                y.checked_sub(top)?.try_into().ok()?,
            ),
        })
    }
}

/// One connection per mounted overlay. Dropping it frees the window,
/// pixmaps, GC and Render pictures together, even on partial setup.
pub(super) struct Overlay {
    conn: RustConnection,
    layout: Layout,
    child: u32,
    pixels: u32,
    gc: u32,
    scale: Option<(u32, u32)>,
    last: Option<u64>,
}

impl Overlay {
    pub(super) fn place(
        slot: &mut Option<Self>,
        window: &Window,
        placement: Placement,
        image: &RenderImage,
        serial: u64,
    ) -> Result<bool> {
        let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)
            .map_err(|_| "no native window handle")?
            .as_raw()
        else {
            return Ok(false);
        };
        let size = image.size(0);
        let source = (
            dimension(size.width.0).ok_or("width")?,
            dimension(size.height.0).ok_or("height")?,
        );
        let Some(layout) = Layout::new(
            handle.window.get(),
            source,
            placement,
            window.scale_factor(),
        ) else {
            return Ok(false);
        };
        if let Some(current) = slot {
            // Scrolling an unclipped picture only moves the child.
            let mut moved = current.layout;
            moved.visible.x = layout.visible.x;
            moved.visible.y = layout.visible.y;
            if moved == layout {
                if layout != current.layout {
                    current
                        .conn
                        .configure_window(
                            current.child,
                            &xproto::ConfigureWindowAux::new()
                                .x(i32::from(layout.visible.x))
                                .y(i32::from(layout.visible.y)),
                        )?
                        .check()?;
                    current.layout = layout;
                }
                current.draw(image, serial)?;
                return Ok(true);
            }
        }
        let mut next = Self::open(layout)?;
        next.draw(image, serial)?;
        next.conn.map_window(next.child)?.check()?;
        *slot = Some(next);
        Ok(true)
    }

    fn open(layout: Layout) -> Result<Self> {
        // No full-frame uploads over a remote display connection.
        let display = std::env::var("DISPLAY")?;
        if !display.starts_with(':') {
            return Err("not a local display".into());
        }
        let (conn, screen) = x11rb::connect(Some(&display))?;
        let setup = conn.setup();
        let root = &setup.roots[screen];
        let depth = root
            .allowed_depths
            .iter()
            .find(|d| d.depth == 24)
            .ok_or("depth")?;
        if setup.image_byte_order != xproto::ImageOrder::LSB_FIRST
            || !setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == 24 && f.bits_per_pixel == 32)
            || !depth.visuals.iter().any(|v| {
                v.visual_id == root.root_visual
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            })
        {
            return Err("unsupported X11 pixel format".into());
        }
        let shape = conn.shape_query_version()?.reply()?;
        if (shape.major_version, shape.minor_version) < (1, 1) {
            return Err("no input shape".into());
        }
        let child = conn.generate_id()?;
        let pixels = conn.generate_id()?;
        let gc = conn.generate_id()?;
        let (w, h) = layout.source;
        let area = layout.visible;
        conn.create_pixmap(24, pixels, root.root, w, h)?.check()?;
        conn.create_gc(gc, pixels, &Default::default())?.check()?;
        // At native size the upload pixmap is already the background.
        let (background, scale) =
            if layout.source == layout.size && (area.width, area.height) == layout.size {
                (pixels, None)
            } else {
                let dst = conn.generate_id()?;
                conn.create_pixmap(24, dst, root.root, area.width, area.height)?
                    .check()?;
                conn.render_query_version(0, 11)?.reply()?;
                let formats = conn.render_query_pict_formats()?.reply()?;
                let format = formats
                    .screens
                    .get(screen)
                    .ok_or("screen")?
                    .depths
                    .iter()
                    .flat_map(|d| &d.visuals)
                    .find(|v| v.visual == root.root_visual)
                    .ok_or("visual")?
                    .format;
                let src_pic = conn.generate_id()?;
                let dst_pic = conn.generate_id()?;
                conn.render_create_picture(
                    src_pic,
                    pixels,
                    format,
                    &render::CreatePictureAux::new().repeat(render::Repeat::PAD),
                )?
                .check()?;
                conn.render_create_picture(dst_pic, dst, format, &Default::default())?
                    .check()?;
                let ratio =
                    |src: u16, dst: u16| (f64::from(src) * 65536.0 / f64::from(dst)).round() as i32;
                conn.render_set_picture_transform(
                    src_pic,
                    Transform {
                        matrix11: ratio(w, layout.size.0),
                        matrix22: ratio(h, layout.size.1),
                        matrix33: 65536,
                        ..Default::default()
                    },
                )?
                .check()?;
                conn.render_set_picture_filter(src_pic, b"bilinear", &[])?
                    .check()?;
                (dst, Some((src_pic, dst_pic)))
            };
        let attrs = xproto::CreateWindowAux::new()
            .background_pixmap(background)
            .border_pixel(0)
            .colormap(root.default_colormap);
        conn.create_window(
            24,
            child,
            layout.parent,
            area.x,
            area.y,
            area.width,
            area.height,
            0,
            WindowClass::INPUT_OUTPUT,
            root.root_visual,
            &attrs,
        )?
        .check()?;
        conn.shape_rectangles(
            SO::SET,
            SK::INPUT,
            xproto::ClipOrdering::UNSORTED,
            child,
            0,
            0,
            &[],
        )?
        .check()?;
        Ok(Self {
            conn,
            layout,
            child,
            pixels,
            gc,
            scale,
            last: None,
        })
    }

    pub(super) fn draw(&mut self, image: &RenderImage, serial: u64) -> Result<()> {
        if self.last == Some(serial) {
            return Ok(());
        }
        let (w, h) = self.layout.source;
        let size = image.size(0);
        if (size.width.0, size.height.0) != (i32::from(w), i32::from(h)) {
            return Err("size changed".into());
        }
        let data = image.as_bytes(0).ok_or("missing frame")?;
        let stride = usize::from(w) * 4;
        let rows = self.conn.maximum_request_bytes().saturating_sub(32) / stride;
        if rows == 0 || data.len() != stride * usize::from(h) {
            return Err("invalid frame".into());
        }
        // Issue one batch, then check the replies in reverse order so
        // the final round trip covers the entire frame.
        let mut requests = Vec::new();
        for (i, bytes) in data.chunks(rows * stride).enumerate() {
            requests.push(self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.pixels,
                self.gc,
                w,
                (bytes.len() / stride) as u16,
                0,
                (i * rows) as i16,
                0,
                24,
                bytes,
            )?);
        }
        if let Some((src, dst)) = self.scale {
            let area = self.layout.visible;
            let (x, y) = self.layout.offset;
            requests.push(self.conn.render_composite(
                PictOp::SRC,
                src,
                x11rb::NONE,
                dst,
                x,
                y,
                0,
                0,
                0,
                0,
                area.width,
                area.height,
            )?);
        }
        self.conn
            .clear_area(false, self.child, 0, 0, 0, 0)?
            .check()?;
        for request in requests.into_iter().rev() {
            request.check()?;
        }
        self.last = Some(serial);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, point, px, size};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<gpui::Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn half_pixels_snap_toward_zero_like_gpui() {
        let bounds = rect(0., 0.5, 640., 360.);
        let layout = Layout::new(
            1,
            (640, 360),
            Placement {
                bounds,
                clip: bounds,
            },
            1.,
        )
        .unwrap();
        assert_eq!(
            layout.visible,
            Rectangle {
                x: 0,
                y: 0,
                width: 640,
                height: 360
            }
        );
        assert_eq!(layout.offset, (0, 0));
    }

    #[test]
    fn cover_and_scroll_crop_the_scaled_picture() {
        let place = Placement {
            bounds: rect(-20., -10., 100., 80.),
            clip: rect(10., 5., 40., 75.),
        };
        let layout = Layout::new(1, (640, 360), place, 2.).unwrap();
        assert_eq!(layout.size, (200, 160));
        assert_eq!(
            layout.visible,
            Rectangle {
                x: 20,
                y: 10,
                width: 80,
                height: 130
            }
        );
        assert_eq!(layout.offset, (60, 30));
    }

    #[test]
    fn invisible_or_out_of_range_bounds_do_not_wrap() {
        let bounds = rect(0., 0., 640., 360.);
        for clip in [rect(641., 0., 1., 1.), rect(1., 1., 0.1, 0.1)] {
            assert!(Layout::new(1, (640, 360), Placement { bounds, clip }, 1.).is_none());
        }
        let bounds = rect(40_000., 0., 10., 10.);
        assert!(
            Layout::new(
                1,
                (10, 10),
                Placement {
                    bounds,
                    clip: bounds
                },
                1.
            )
            .is_none()
        );
    }

    #[test]
    #[ignore = "needs a local 24-bit X11 display with Shape and Render"]
    fn child_is_input_transparent_and_displays_the_clipped_pixels() {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let parent = conn.generate_id().unwrap();
        conn.create_window(
            0,
            parent,
            root,
            0,
            0,
            10,
            10,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &Default::default(),
        )
        .unwrap()
        .check()
        .unwrap();
        conn.map_window(parent).unwrap().check().unwrap();
        let place = Placement {
            bounds: rect(-2., 0., 4., 2.),
            clip: rect(0., 0., 2., 2.),
        };
        let layout = Layout::new(parent, (4, 2), place, 1.).unwrap();
        let mut overlay = Overlay::open(layout).unwrap();
        let image =
            image::RgbaImage::from_fn(4, 2, |x, y| image::Rgba([x as u8, y as u8, 200, 255]));
        let picture = RenderImage::new(vec![image::Frame::new(image)]);
        overlay.draw(&picture, 1).unwrap();
        conn.map_window(overlay.child).unwrap().check().unwrap();
        let input = conn
            .shape_get_rectangles(overlay.child, SK::INPUT)
            .unwrap()
            .reply()
            .unwrap();
        assert!(input.rectangles.is_empty());
        let data = conn
            .get_image(ImageFormat::Z_PIXMAP, overlay.child, 0, 0, 2, 2, u32::MAX)
            .unwrap()
            .reply()
            .unwrap()
            .data;
        assert_eq!(&data[..3], &[2, 0, 200]);
        assert_eq!(&data[12..15], &[3, 1, 200]);
        drop(overlay);
    }
}
