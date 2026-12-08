//! Browser bootstrap for the same standalone shell as desktop.

use highstate_desktop::web_api;
use wasm_bindgen::{JsCast, closure::Closure, prelude::wasm_bindgen};

/// Called once the module is loaded. JSPI lets Rune's background tasks wait without holding
/// the page.
#[wasm_bindgen(jspi)]
pub fn start() {
    rune::task::start_runners();
    let args = page_args();
    rune::tooling::Args::parse_from(args.clone());
    flush_on_pagehide();
    web_api::app().args(args).run();
}

/// Closing or reloading a tab never runs winit's `on_close`.
fn flush_on_pagehide() {
    let Some(window) = web_sys::window() else { return };
    let on_hide = Closure::<dyn FnMut()>::new(web_api::page_hidden);
    let _ = window.add_event_listener_with_callback("pagehide", on_hide.as_ref().unchecked_ref());
    on_hide.forget();
}

/// Only the appearance arguments used by the shell can come from the page URL.
fn page_args() -> Vec<String> {
    let Some(search) = web_sys::window().and_then(|w| w.location().search().ok()) else { return Vec::new() };
    let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search) else { return Vec::new() };
    let mut args = Vec::new();
    if let Some(value) = params.get("theme").filter(|value| matches!(value.as_str(), "light" | "dark")) {
        args.extend(["--scheme".to_owned(), value]);
    }
    if let Some(value) = params.get("zoom").filter(|value| value.parse::<f32>().is_ok_and(f32::is_finite)) {
        args.extend(["--zoom".to_owned(), value]);
    }
    if let Some(value) = params.get("ui-font").filter(|value| !value.is_empty()) {
        args.extend(["--ui-font".to_owned(), value]);
    }
    if let Some(value) = params.get("language").filter(|value| !value.is_empty()) {
        args.extend(["--language".to_owned(), value]);
    }
    args
}
