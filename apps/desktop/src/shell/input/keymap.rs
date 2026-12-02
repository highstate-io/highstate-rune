//! Desktop host adapter for `highstate_ui::keymap` (`crates/highstate-ui`).

pub use highstate_ui::keymap::*;

impl KeymapHost for crate::App {
    fn default_command_chord(&self, id: &str) -> Option<Chord> {
        self.catalog()
            .into_iter()
            .find(|c| c.id == id)
            .and_then(|c| c.keys.and_then(Bind::chord).or(c.chord))
    }

    fn command_bind(&self, id: &str) -> Option<Bind> {
        self.catalog().into_iter().find(|c| c.id == id).and_then(|c| c.keys)
    }
}

/// Installs desktop's native menu bar refresh hook for keybind override updates.
pub fn init() {
    overrides::set_on_changed(crate::menubar::refresh);
}
