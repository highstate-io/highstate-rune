//! Middle-button gestures for tabs.
//!
//! - Closable tabs close on release over the tab or its close button. Pressing the middle
//!   button preserves selection and focus and starts neither a drag nor autoscroll.
//! - Non-closable session tabs consume the middle-button press so pinned and Recent rows do not start sidebar autoscroll.

use rune::{El, Tx};

/// Shared tab gesture helpers on [`El`], alongside [`crate::focus::FocusExt`].
pub trait TabExt {
    /// Closes the tab on a middle click (release over the tab or its close button) and suppresses
    /// middle-down autoscroll.
    fn closable_tab<S: 'static>(self, on_close: impl Fn(&mut S, &mut Tx) + 'static) -> Self;

    /// Consumes middle clicks as a no-op so non-closable session tabs inside scrollable sidebars
    /// never start middle-click autoscroll.
    fn non_closable_tab<S: 'static>(self) -> Self;
}

impl TabExt for El {
    fn closable_tab<S: 'static>(self, on_close: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_middle_press(on_close)
    }

    fn non_closable_tab<S: 'static>(self) -> Self {
        self.on_middle_press(|_: &mut S, tx: &mut Tx| tx.live_only())
    }
}
