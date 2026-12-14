//! Deterministic fixture for E19, E24, E33, E37 and E45. No decoder or fonts.
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, RenderImage, Styled,
    StyledImage, Window, WindowBounds, WindowOptions, div, img, px, rgb, rgba, size,
};
use image::{Frame, Rgba, RgbaImage};
use std::{sync::Arc, time::Duration};

struct Strips(Vec<Arc<RenderImage>>);

impl Strips {
    fn new() -> Self {
        let mut strips = Vec::new();
        let pattern = std::env::args_os().any(|arg| arg == "--pattern");
        let dedicated = std::env::args_os().any(|arg| arg == "--dedicated");
        for row in 0..6 {
            let width = match (pattern, row == 5) {
                (false, false) => 640,
                (false, true) => 320,
                // Scale by 1.25 like the 640×360 video in an 800×450 picture.
                // 512 still fits a shared atlas. E45 needs a dedicated texture.
                (true, false) if dedicated => 640,
                (true, false) => 512,
                (true, true) => 256,
            };
            let mut pixels = RgbaImage::from_pixel(width, width / 8, Rgba([40, 100, 240, 255]));
            if pattern {
                for (x, y, p) in pixels.enumerate_pixels_mut() {
                    p[0] = (x ^ y) as u8;
                    p[1] = (x * 71 + y * 43) as u8;
                    p[2] = (x * 3 + y * 251) as u8;
                }
            }
            match row {
                1 => {
                    for (x, _, p) in pixels.enumerate_pixels_mut() {
                        p[3] = (x * 255 / (width - 1)) as u8;
                    }
                }
                2 => pixels.get_pixel_mut(width - 1, width / 8 - 1)[3] = 0,
                _ => {}
            }
            strips.push(Arc::new(RenderImage::new(vec![Frame::new(pixels)])));
        }
        Self(strips)
    }
}

impl Render for Strips {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let gray = std::env::args_os().any(|arg| arg == "--grayscale");
        let dedicated = std::env::args_os().any(|arg| arg == "--dedicated");
        let layers = std::env::args_os().any(|arg| arg == "--layers");
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x142850))
            .children(self.0.iter().enumerate().map(|(row, image)| {
                img(image.clone())
                    // Keep the window fixed and crop the 1.25x image.
                    .w(px(if dedicated { 800. } else { 640. }))
                    .h(px(if dedicated { 100. } else { 80. }))
                    .flex_none()
                    .grayscale(gray && (row == 5 || (dedicated && row == 0)))
                    .opacity(if row == 3 { 0.5 } else { 1.0 })
                    .rounded(px(if row == 4 { 28. } else { 0. }))
            }))
            .children(layers.then(|| {
                // Cover the strips with a clipped opaque panel, place another
                // sprite over it, then cross both with two more rectangles.
                div()
                    .absolute()
                    .left(px(40.))
                    .top(px(50.))
                    .w(px(400.))
                    .h(px(300.))
                    .overflow_hidden()
                    .bg(rgb(0x28c85a))
                    .child(
                        img(self.0[1].clone())
                            .absolute()
                            .left(px(20.))
                            .top(px(60.))
                            .w(px(512.))
                            .h(px(64.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(80.))
                            .top(px(90.))
                            .w(px(200.))
                            .h(px(150.))
                            .bg(rgb(0x6739b5)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(160.))
                            .top(px(30.))
                            .w(px(300.))
                            .h(px(200.))
                            .bg(rgba(0xff800080)),
                    )
            }))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(480.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_, cx| cx.new(|_| Strips::new()),
        );
        cx.spawn(async move |cx| {
            let _window = window.await.expect("open fixture window");
            cx.background_executor().timer(Duration::from_secs(4)).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
