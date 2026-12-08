//! The Highstate shell: splash, native window controls, and packaged updates.

use std::sync::LazyLock;

use rune::{AppSpec, Cx, El, LiveRegion, Pixels, color::hex, el};

use crate::{App, appearance, shortcuts, tabs, windows};

static SPLASH: LazyLock<Pixels> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../../assets/branding/highstate-splash.png");
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("bundled Highstate splash must be a readable PNG")
        .into_rgba8();
    let pixels = Pixels::new();
    pixels.set(image.width(), image.height(), image.into_raw());
    pixels
});

static ANNOUNCEMENTS: highstate_kernel::Slot<Vec<crate::speech::Say>> = highstate_kernel::Slot::new();

pub(crate) fn announce(s: &mut App, words: String, how: LiveRegion) {
    s.kernel.slots.get_or_default(&ANNOUNCEMENTS).push(crate::speech::Say { words, how });
}

pub(crate) fn announce_urgent(s: &mut App) {
    if let Some(say) = s.kernel.slots.try_get_mut(&ANNOUNCEMENTS).and_then(|queue| queue.last_mut()) {
        say.how = LiveRegion::Assertive;
    }
}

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
    #[cfg(not(target_arch = "wasm32"))]
    app.kernel.slots.get_or_default(&crate::updater::UPDATER);
    app
}

pub(crate) fn app() -> rune::App<App> {
    let spec: AppSpec<App> = AppSpec {
        fonts: crate::fonts(),
        families: appearance::launch_families(),
        #[cfg(not(target_arch = "wasm32"))]
        setup: Some(|s, waker| {
            *s.waker = Some(waker.clone());
            crate::storage::on_ready(waker);
        }),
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
    let background = if let Some(contrast) = cx.system_contrast() {
        contrast.window
    } else if s.dark(cx) {
        hex("#080808").unwrap()
    } else {
        hex("#fafafa").unwrap()
    };
    let [top, right, bottom, left] = cx.safe_area().map(|inset| inset / *s.zoom);
    let (width, height) = SPLASH.size();
    let splash = el().role("img").label_static("Highstate")
        .max_w(720.0).aspect_fit(width as f32 / height as f32)
        .pixels_fit(&SPLASH, rune::SurfaceFit::Fit);
    let content = el().w_full().h_full().center().fill(background)
        .pt(top + 24.0).pr(right + 24.0).pb(bottom + 24.0).pl(left + 24.0)
        .child(splash);
    #[cfg(not(target_arch = "wasm32"))]
    let content = content.children(crate::status_toast::view(s, crate::palette::pal(s.dark(cx))));
    content
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_window(s: &mut App, now: f64, tx: &mut rune::Tx) -> bool {
    *s.clock = now;
    s.poll_window_frame();
    super::trace::poll_standalone(tx);
    crate::updater::poll_owed(s);
    let update_changed = crate::updater::poll_with_menu(s, tx);
    let noticed_storage = s.tell_storage_notice();
    if let Some(queue) = s.kernel.slots.try_get_mut(&ANNOUNCEMENTS) {
        for say in queue.drain(..) {
            tx.announce(say.words, say.how);
        }
    }
    crate::status_toast::poll(s, now, tx) || noticed_storage || update_changed
}

#[cfg(not(target_arch = "wasm32"))]
fn window_keys(s: &mut App, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    use crate::keymap::Bind;

    #[cfg(not(target_os = "macos"))]
    if highstate_feature_updater::platform::has_feed()
        && !highstate_feature_updater::is_suppressed()
        && "mod+shift+u".parse::<rune::Chord>().is_ok_and(|key| key.matches_tx(event, tx))
    {
        crate::updater::check_with_dialog(s);
        return true;
    }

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

    let update_label = crate::plugin_host::sources::builtin_message("updater", highstate_i18n::locale().id(), "menu.check")
        .unwrap_or("Check for Updates…");
    app.gpu_backend(rune::GpuBackend::Metal)
        .on_open_url(crate::deep_links::open_standalone)
        .resize_sync(rune::ResizeSync::On)
        .chrome(rune::Chrome { full_size_content: false, ..Default::default() })
        .menu_item(MenuItem::new(t!("desktop.menu.newWindow"), |s: &mut App, _| {
            if !s.reveal() {
                windows::new_window(s);
            }
        }).id("File/NewWindow").menu("File").key_equivalent("mod+shift+n".parse().unwrap()))
        .menu_item(MenuItem::new(update_label, |s: &mut App, _| crate::updater::check_with_dialog(s))
            .id("App/CheckForUpdates").enabled(highstate_feature_updater::platform::has_feed() && !highstate_feature_updater::is_suppressed()))
        .menu_item(MenuItem::new(t!("desktop.menu.restart"), |_, tx| tx.relaunch()).id("App/Restart"))
}
