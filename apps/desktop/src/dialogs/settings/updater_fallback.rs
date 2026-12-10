//! Settings › Preferences › Updates before the bundled updater plugin contributes its section.

use rune::El;

use crate::App;
use crate::palette::Pal;

/// Show the update owner before the bundled plugin produces its section.
pub(super) fn maybe_push(app: &App, p: &Pal, sections: &mut Vec<El>) {
    if crate::plugin_host::has_live_settings_section(app, "updater", "general") {
        return;
    }
    let no_plugins = crate::flag("--no-plugins");
    let disabled = app.plugins.is_disabled("updater");
    log_omission(app, no_plugins, disabled);
    if !no_plugins && !disabled {
        sections.push(view(app, p));
    }
}

fn log_omission(app: &App, no_plugins: bool, disabled: bool) {
    thread_local! {
        static LAST: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }
    let found = app.plugins.find("updater");
    let life = found.map(|i| app.plugins.list[i].life.label()).unwrap_or("absent");
    let why = found.and_then(|i| app.plugins.list[i].life.why()).unwrap_or("");
    let in_later = app.plugins.is_deferred("updater");
    let storage_ready = crate::storage::is_ready();
    let stores_ready = crate::plugin_host::stores::answers_for("updater");
    let phase = crate::updater::session_tools_phase().unwrap_or("none");
    let key = format!(
        "no_plugins={no_plugins} disabled={disabled} life={life} why={why:?} in_later={in_later} storage_ready={storage_ready} stores_ready={stores_ready} updater_phase={phase}"
    );
    LAST.with_borrow_mut(|last| {
        if *last != key {
            *last = key.clone();
            eprintln!("settings: updater section omitted by plugin_host ({key})");
        }
    });
}


fn view(app: &App, p: &Pal) -> El {
    let title = highstate_i18n::t!("rune.updater.check");
    let lang = highstate_i18n::locale().id();
    let msg = |key| crate::plugin_host::sources::builtin_message("updater", lang, key);
    let description = if cfg!(target_arch = "wasm32") {
        msg("check.unavailable").unwrap_or("Updates are unavailable in this build.")
    } else {
        highstate_i18n::t!("rune.updater.standaloneOnly")
    };
    let row = crate::settings::setting(p, "settings-check-updates", title, description, rune::col());
    let revealed = crate::settings::search::reveal_of(app, "settings-check-updates");
    let rows = vec![crate::settings::pages::revealed(p, revealed, 20.0, row)];
    let card = crate::settings::list(p, "settings-updates", rows);
    let section_title = msg("section.title").unwrap_or("Updates");
    rune::col()
        .key("plugin-page-updater.updates")
        .w_full()
        .child(crate::settings::pages::section(p, "plugin-section-updates", Some(section_title), card))
}
