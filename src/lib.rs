use std::sync::LazyLock;

use rune::{Color, Cx, El, Pixels, SurfaceFit, el};

#[cfg(not(target_arch = "wasm32"))]
mod desktop;

const TITLE: &str = "Highstate";
const DEFAULT_SIZE: (f32, f32) = (1280.0, 800.0);
const MAX_WIDTH: u32 = 720;

fn decode(max_width: u32) -> Pixels {
    let bytes = include_bytes!("../assets/branding/highstate-splash.png");
    let (width, height, rgba) =
        rune::raster_rgba_contain(bytes, max_width, u32::MAX, rune::ImageLimits::default())
            .expect("bundled Highstate logo must be a valid PNG");
    Pixels::from_rgba(width, height, rgba)
}

// Downsample during decoding so fine lettering survives on 1x displays.
// Only decode the resolutions the open windows actually use.
fn logo(scale: f32) -> &'static Pixels {
    static ONE: LazyLock<Pixels> = LazyLock::new(|| decode(MAX_WIDTH));
    static TWO: LazyLock<Pixels> = LazyLock::new(|| decode(2 * MAX_WIDTH));
    static ORIGINAL: LazyLock<Pixels> = LazyLock::new(|| decode(u32::MAX));
    if scale <= 1.0 {
        &ONE
    } else if scale <= 2.0 {
        &TWO
    } else {
        &ORIGINAL
    }
}

fn splash<S>(_: &S, cx: &mut Cx<S>) -> El {
    let image = logo(cx.env().scale);
    let (width, height) = image.size();
    let [top, right, bottom, left] = cx.safe_area();
    let background = if cx.system_dark() { 0x080808 } else { 0xfafafa };
    el().w_full()
        .h_full()
        .fill(Color::srgb(background))
        .pt(top + 24.0)
        .pr(right + 24.0)
        .pb(bottom + 24.0)
        .pl(left + 24.0)
        .center()
        .child(
            el().key("logo")
                .role("img")
                .label_static(TITLE)
                .max_w(MAX_WIDTH as f32)
                .aspect_fit(width as f32 / height as f32)
                .pixels_fit(image, SurfaceFit::Fit),
        )
}

#[cfg(any(test, not(target_arch = "wasm32")))]
fn init_rune() {
    // This Rune revision puts the MinGW paint initializer in .init_array.
    // The Windows CRT does not run it, so register the hooks before any Runtime.
    #[cfg(all(windows, not(target_env = "msvc")))]
    rune::ensure_el_hooks();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() {
    init_rune();
    desktop::run();
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    rune::run(rune::AppSpec::new(TITLE, DEFAULT_SIZE, || (), splash));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn image_is_centered_and_fits_the_content_area() {
        init_rune();
        assert_eq!(logo(3.0).size(), (2169, 725));
        assert_eq!(logo(1.0).size().0, 720);
        assert_eq!(logo(2.0).size().0, 1440);
        for (width, height) in [DEFAULT_SIZE, (360.0, 780.0), (850.0, 170.0)] {
            for (system_dark, scale) in [(false, 1.0), (true, 2.0), (false, 3.0)] {
                let env = Env { system_dark, scale };
                let mut rt = Runtime::new((), splash, (width, height), env);
                rt.frame(0.0);
                assert!(
                    rt.instances()
                        .iter()
                        .any(|i| i.kind() == Some(rune::render::Kind::Image)),
                    "Rune emitted no image for the splash"
                );
                let [x, y, w, h] = rt.presented("logo").unwrap().0;
                let expected = 720.0_f32
                    .min(width - 48.0)
                    .min((height - 48.0) * 2169.0 / 725.0);
                assert!((w - expected).abs() <= 1.0, "{w} vs {expected}");
                assert!((h - w * 725.0 / 2169.0).abs() <= 1.0);
                assert!((x + w / 2.0 - width / 2.0).abs() <= 1.0);
                assert!((y + h / 2.0 - height / 2.0).abs() <= 1.0);
            }
        }
    }
}
