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
    if !no_plugins && !disabled {
        sections.push(view(app, p));
    }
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
