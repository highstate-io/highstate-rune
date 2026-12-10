//! The Highstate shell: splash, native window controls, and packaged updates.

use std::sync::LazyLock;

use highstate_kernel::{Feature, KernelBuilder, Slot};
use rune::{AppSpec, Color, Cx, El, LiveRegion, Pixels, el};

use crate::{App, appearance, shortcuts, tabs, windows};

static SPLASH: LazyLock<Option<Pixels>> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../../assets/branding/highstate-splash.png");
    let image = match image::load_from_memory_with_format(bytes, image::ImageFormat::Png) {
        Ok(image) => image.into_rgba8(),
        Err(error) => {
            eprintln!("Could not decode the bundled Highstate splash: {error}");
            return None;
        }
    };
    let pixels = Pixels::new();
    pixels.set(image.width(), image.height(), image.into_raw());
    Some(pixels)
});

// Linear sRGB equivalents of the HTML splash's #080808 and #fafafa.
const DARK_BACKGROUND: Color = Color { r: 0.002_428_216, g: 0.002_428_216, b: 0.002_428_216, a: 1.0 };
const LIGHT_BACKGROUND: Color = Color { r: 0.955_973_3, g: 0.955_973_3, b: 0.955_973_3, a: 1.0 };

static ANNOUNCEMENTS: Slot<Vec<crate::speech::Say>> = Slot::new();

#[cfg(target_os = "macos")]
static MENU: Slot<Menu> = Slot::new();

#[cfg(target_os = "macos")]
#[derive(Default, PartialEq, Eq)]
enum Menu {
    #[default]
    BeforeLocalization,
    Localized { update_enabled: bool },
}

pub(crate) struct WindowServices;

impl Feature<App> for WindowServices {
    fn id(&self) -> &'static str { "standalone.window-services" }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&ANNOUNCEMENTS);
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::tick::stage;

            builder.schedule(stage::INGEST_LOCAL, "standalone.window-frame", |s, _, _| {
                windows::store::poll_standalone_restore();
                s.poll_window_frame();
                false
            });
            builder.schedule(stage::INGEST_LOCAL, "standalone.launch-trace", |_, _, tx| {
                super::trace::poll_standalone(tx);
                false
            });
            builder.schedule(stage::REACT_STATUS, "standalone.storage-notice", |s, _, _| s.tell_storage_notice());
            builder.schedule(stage::REACT_STATUS, "standalone.announce", |s, _, tx| {
                if !s.kernel.slots.get(&ANNOUNCEMENTS).is_empty() {
                    for say in s.kernel.slots.get_mut(&ANNOUNCEMENTS).drain(..) {
                        tx.announce(say.words, say.how);
                    }
                }
                false
            }).after("standalone.storage-notice");
            builder.schedule(stage::REACT_STATUS, "standalone.toast", crate::status_toast::poll)
                .after("standalone.announce");
            builder.register_overlay(
                highstate_kernel::OverlayRegistration::<App>::new("overlay.status_toast")
                    .with_render(crate::overlays::layer::TOAST, |s, cx| {
                        let width = cx.layout_with("zoom", |rect| rect[2]).unwrap_or_default();
                        highstate_ui::toast::view_at_width(s, crate::palette::pal(s.dark(cx)), width).into_iter().collect()
                    }),
            );
            #[cfg(target_os = "macos")]
            {
                builder.register_slot(&MENU);
                builder.schedule(stage::PERSIST_FLUSH, "standalone.update-menu", |s, _, _| {
                    let enabled = crate::updater::manual_check_available(s);
                    let menu = Menu::Localized { update_enabled: enabled };
                    if *s.kernel.slots.get(&MENU) != menu
                        && let Some(app) = s.app_handle()
                        && app.set_menu(menu_items(enabled)).is_ok()
                    {
                        *s.kernel.slots.get_mut(&MENU) = menu;
                    }
                    false
                }).after("updater.standalone-dialog");
            }
        }
    }
}

pub(crate) fn announce(s: &mut App, words: String, how: LiveRegion) {
    s.kernel.slots.get_mut(&ANNOUNCEMENTS).push(crate::speech::Say { words, how });
}

pub(crate) fn announce_urgent(s: &mut App) {
    if let Some(say) = s.kernel.slots.get_mut(&ANNOUNCEMENTS).last_mut() {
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
        kernel: crate::kernel::build_standalone(),
        settings: crate::settings::load_read_only().into(),
        zoom: zoom.into(),
        ..App::default()
    };
    appearance::apply_args(&mut app);
    appearance::language::apply(&mut app);
    app
}

pub(crate) fn app() -> rune::App<App> {
    let spec: AppSpec<App> = AppSpec {
        fonts: crate::fonts(),
        families: appearance::standalone_families(),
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
        DARK_BACKGROUND
    } else {
        LIGHT_BACKGROUND
    };
    let [top, right, bottom, left] = cx.safe_area().map(|inset| inset / *s.zoom);
    let splash = SPLASH.as_ref().map(|pixels| {
        let (width, height) = pixels.size();
        el().role("img").label_static("Highstate")
            .max_w(720.0).aspect_fit(width as f32 / height as f32)
            .pixels_fit(pixels, rune::SurfaceFit::Fit)
    });
    let content = el().key("zoom").w_full().h_full().center().fill(background)
        .pt(top + 24.0).pr(right + 24.0).pb(bottom + 24.0).pl(left + 24.0)
        .children(splash);
    #[cfg(not(target_arch = "wasm32"))]
    let content = content.children(s.kernel.overlay_dispatcher.render_all(s, cx));
    content
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_window(s: &mut App, now: f64, tx: &mut rune::Tx) -> bool {
    *s.clock = now;
    s.kernel.scheduler.clone().run_all(s, now, tx)
}

#[cfg(not(target_arch = "wasm32"))]
fn window_keys(s: &mut App, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    use crate::keymap::Bind;

    if event.key == rune::Key::Escape && crate::shell::input::escape::key(s, event, tx) {
        return true;
    }
    crate::status_toast::hotkey(s, event, tx);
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
    let app = app.gpu_backend(rune::GpuBackend::Metal)
        .on_open_url(crate::deep_links::open_standalone)
        .resize_sync(rune::ResizeSync::On)
        .tab_visits_controls(true)
        .chrome(rune::Chrome { full_size_content: false, ..Default::default() });
    menu_items(false).into_iter().fold(app, |app, item| app.menu_item(item))
}

#[cfg(not(target_arch = "wasm32"))]
fn menu_items(update_enabled: bool) -> Vec<rune::MenuItem<App>> {
    use highstate_i18n::t;
    use rune::MenuItem;

    vec![
        with_shortcut(MenuItem::new(t!("desktop.menu.newWindow"), |s: &mut App, _| {
            if !s.reveal() {
                windows::new_window(s);
            }
        }).id("File/NewWindow").menu("File"), "mod+shift+n"),
        #[cfg(target_os = "macos")]
        with_shortcut(MenuItem::new(t!("desktop.menu.closeWindow"), App::close_window)
            .id("File/CloseWindow").menu("File"), "mod+shift+w"),
        #[cfg(target_os = "macos")]
        with_shortcut(MenuItem::new(t!("rune.menu.file.closeAll"), App::close_all_windows)
            .id("File/CloseAll").menu("File").alternate(), "mod+alt+shift+w"),
        MenuItem::new(t!("rune.updater.check"), crate::updater::standalone::check)
            .id("App/CheckForUpdates").enabled(update_enabled),
        MenuItem::new(t!("desktop.menu.restart"), |_, tx| tx.relaunch()).id("App/Restart"),
    ]
}

#[cfg(not(target_arch = "wasm32"))]
fn with_shortcut(item: rune::MenuItem<App>, chord: &str) -> rune::MenuItem<App> {
    match chord.parse() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(error) => {
            eprintln!("Could not register the Highstate menu shortcut {chord}: {error}");
            item
        }
    }
}
