//! Escape closes the topmost layer and nothing else. With no layer open, Escape does nothing: it
//! never leaves a session or takes focus out of the composer.
//!
//! Menus, pickers, the palette and Rune modals take Escape in their own keys first; dismissible
//! page layers register themselves into `highstate_kernel::OverlayDispatcher` with explicit
//! priorities from each feature's `Feature::register` (and `kernel.rs` for core shell layers).

use rune::{KeyEvent, Tx};

use crate::App;

/// Escape in the window: true when an overlay or registered page layer took it.
pub(crate) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.kernel.overlays.top().is_some_and(|top| top.dismiss_on_escape) {
        let effects = s.kernel.step_overlay(highstate_kernel::OverlayEvent::Escape);
        if !effects.is_empty() {
            let dispatcher = s.kernel.overlay_dispatcher.clone();
            dispatcher.apply_effects(&effects, s, tx);
            return true;
        }
    }
    let dispatcher = s.kernel.overlay_dispatcher.clone();
    if dispatcher.handle_escape(s, ev, tx) {
        return true;
    }
    false
}
