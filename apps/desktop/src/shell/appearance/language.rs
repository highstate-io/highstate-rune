//! Use the system’s preferred languages until the user selects a locale in Settings ›
//! Preferences › Language. The choice applies to every window; each rebuilds its cached rows on
//! its next poll.

use rune::Tx;

use crate::App;

/// The locale this window's view last built in.
#[derive(Debug, Default)]
pub struct Applied(Option<usize>);

/// Makes the saved language current, else `--language <id>`, else the system's; a headless run
/// with neither stays in English, so captures don't follow the machine they run on.
pub fn apply(s: &mut App) {
    if let Some(id) = crate::arg("--language") {
        s.settings.language = Some(id);
    }
    let id = match &s.settings.language {
        Some(id) => id.as_str(),
        None if crate::headless() => "en",
        None => highstate_i18n::detect(),
    };
    highstate_i18n::set_locale(id);
    s.appearance_state.language.0 = Some(highstate_i18n::I18N.locale());
    rune::set_labels(label);
    sync_runtime_locale();
}

/// Settings' Language row: saves `id` and switches to it, the macOS menu bar included.
pub fn set(s: &mut App, id: &str) {
    if highstate_i18n::locales().iter().all(|l| l.id() != id) {
        return;
    }
    let id = id.to_owned();
    if highstate_i18n::set_locale(&id) {
        sync_runtime_locale();
        crate::menubar::refresh();
    }
    s.change_settings(|x| x.language = Some(id));
}

fn sync_runtime_locale() {
    text_language();
    rune::labels::set_locale(highstate_i18n::t!("intl.names.locale"));
    // Rune's native menus (text fields', Windows' window menu, macOS's) read the language's way.
    rune::labels::set_direction(crate::view::ui_direction());
}

fn text_language() {
    rune::text::set_language(Some(highstate_i18n::locale().tag()));
}

/// Localize Rune’s text-editing, spellcheck, and macOS menu labels and supply display names for
/// dictionaries. Learn Spelling, No Guesses Found, and role items in the app and Window menus
/// retain their English defaults.
fn label(label: rune::Label<'_>) -> Option<String> {
    let key = match label {
        rune::Label::Language(tag) => return Some(highstate_i18n::names::language_name(tag)),
        rune::Label::Cut => highstate_i18n::key!("desktop.menu.cut"),
        rune::Label::Copy => highstate_i18n::key!("desktop.menu.copy"),
        rune::Label::Paste => highstate_i18n::key!("desktop.menu.paste"),
        rune::Label::SelectAll => highstate_i18n::key!("desktop.menu.selectAll"),
        rune::Label::Undo => highstate_i18n::key!("desktop.menu.undo"),
        rune::Label::Redo => highstate_i18n::key!("desktop.menu.redo"),
        rune::Label::Spellcheck => highstate_i18n::key!("desktop.contextMenu.spellcheck"),
        rune::Label::SpellcheckLanguages => highstate_i18n::key!("desktop.contextMenu.spellcheckLanguages"),
        rune::Label::Menu("File") => highstate_i18n::key!("desktop.menu.file"),
        rune::Label::Menu("Edit") => highstate_i18n::key!("desktop.menu.edit"),
        rune::Label::Menu("View") => highstate_i18n::key!("desktop.menu.view"),
        rune::Label::Menu("Go") => highstate_i18n::key!("desktop.menu.go"),
        rune::Label::Menu("Window") => highstate_i18n::key!("desktop.menu.window"),
        rune::Label::Menu("Help") => highstate_i18n::key!("desktop.menu.help"),
        _ => return None,
    };
    Some(highstate_i18n::I18N.text(key).to_owned())
}

/// A switch made in any window: rebuilds this window's memoized subtrees, which keep the strings
/// they were built with.
pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let now = highstate_i18n::I18N.locale();
    if s.appearance_state.language.0 == Some(now) {
        return false;
    }
    let first = s.appearance_state.language.0.is_none();
    s.appearance_state.language.0 = Some(now);
    if first {
        return false;
    }
    sync_runtime_locale();
    crate::menubar::refresh();
    tx.invalidate_memos_by_prefix("");
    crate::plugin_host::services::locale_changed(s);
    crate::plugin_host::dormant::locale_changed(s);
    true
}
