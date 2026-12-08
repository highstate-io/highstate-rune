//! The Highstate shell. It owns the startup view and installs only window-local behavior.

use rune::{AppSpec, Cx, El, TextStyle, color::hex, el, text};

use crate::{App, appearance, shortcuts, tabs, windows};

pub(crate) fn init(window: windows::Window) -> App {
    let zoom = crate::arg("--zoom")
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite())
        .or_else(tabs::load_zoom)
        .unwrap_or(1.0)
        .clamp(shortcuts::ZOOM_MIN, shortcuts::ZOOM_MAX);
    let mut app = App {
        window: window.into(),
        settings: crate::settings::load().into(),
        zoom: zoom.into(),
        ..App::default()
    };
    appearance::apply_args(&mut app);
    appearance::language::apply(&mut app);
    app
}

pub(crate) fn app() -> rune::App<App> {
    let spec = AppSpec {
        fonts: crate::fonts(),
        families: appearance::launch_families(),
        #[cfg(not(target_arch = "wasm32"))]
        poll: Some(poll_window),
        #[cfg(not(target_arch = "wasm32"))]
        on_key: Some(window_keys),
        ..AppSpec::new(super::window_title(), (1280.0, 800.0), || init(windows::Window::for_standalone()), view)
    };
    let app = rune::App::new(spec);
    #[cfg(target_arch = "wasm32")]
    let app = app.on_ready(|_| crate::storage::presented());
    #[cfg(not(target_arch = "wasm32"))]
    let app = native_chrome(app);
    app
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    cx.zoom(*s.zoom);
    let (background, foreground) = if let Some(contrast) = cx.system_contrast() {
        (contrast.window, contrast.text)
    } else if s.dark(cx) {
        (hex("#080808").unwrap(), hex("#ececec").unwrap())
    } else {
        (hex("#fafafa").unwrap(), hex("#222222").unwrap())
    };
    let [top, right, bottom, left] = cx.safe_area().map(|inset| inset / *s.zoom);
    let content = el().w_full().h_full().center().fill(background)
        .pt(top).pr(right).pb(bottom).pl(left)
        .child(text("Highstate").font(TextStyle::new(24.0, 600.0).lh(32.0)).color(foreground));
    #[cfg(not(target_arch = "wasm32"))]
    let content = content.children(crate::status_toast::view(s, crate::palette::pal(s.dark(cx))));
    content
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_window(s: &mut App, now: f64, tx: &mut rune::Tx) -> bool {
    *s.clock = now;
    s.poll_window_frame();
    crate::status_toast::poll(s, now, tx)
}

#[cfg(not(target_arch = "wasm32"))]
fn window_keys(s: &mut App, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    use crate::keymap::Bind;

    for (bind, zoom) in [(Bind::ZoomIn, 1), (Bind::ZoomOut, -1), (Bind::ZoomReset, 0)] {
        if bind.matches_tx(event, tx) {
            s.zoom_by(zoom, tx);
            return true;
        }
    }
    shortcuts::run_window_accelerators(s, event, tx)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_chrome(app: rune::App<App>) -> rune::App<App> {
    use highstate_i18n::t;
    use rune::MenuItem;

    app.gpu_backend(rune::GpuBackend::Metal)
        .on_open_url(crate::deep_links::open_standalone)
        .resize_sync(rune::ResizeSync::On)
        .chrome(rune::Chrome { full_size_content: false, ..Default::default() })
        .menu_item(MenuItem::new(t!("desktop.menu.newWindow"), |s: &mut App, _| {
            if !s.reveal() {
                windows::new_window(s);
            }
        }).id("File/NewWindow").menu("File").key_equivalent("mod+shift+n".parse().unwrap()))
        .menu_item(MenuItem::new(t!("desktop.menu.restart"), |_, tx| tx.relaunch()).id("App/Restart"))
}
