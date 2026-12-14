//! Deterministic fixture for E19 and E24. No decoder or fonts.
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, RenderImage, Styled,
    StyledImage, Window, WindowBounds, WindowOptions, div, img, px, rgb, size,
};
use image::{Frame, Rgba, RgbaImage};
use std::{sync::Arc, time::Duration};

struct Strips(Vec<Arc<RenderImage>>);

impl Strips {
    fn new() -> Self {
        let mut strips = Vec::new();
        for row in 0..6 {
            let width = if row == 5 { 320 } else { 640 };
            let mut pixels = RgbaImage::from_pixel(width, width / 8, Rgba([40, 100, 240, 255]));
            match row {
                1 => {
                    for (x, _, p) in pixels.enumerate_pixels_mut() {
                        p[3] = (x * 255 / (width - 1)) as u8;
                    }
                }
                2 => pixels.get_pixel_mut(639, 79)[3] = 0,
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
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x142850))
            .children(self.0.iter().enumerate().map(|(row, image)| {
                img(image.clone())
                    .w(px(640.))
                    .h(px(80.))
                    .grayscale(gray && row == 5)
                    .opacity(if row == 3 { 0.5 } else { 1.0 })
                    .rounded(px(if row == 4 { 28. } else { 0. }))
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
