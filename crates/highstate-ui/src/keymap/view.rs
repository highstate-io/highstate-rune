//! The table drawn: keycap chips for a command.

use rune::{El, TextStyle, row, text};
use crate::palette::Pal;

use super::Bind;

/// Keycap label style with tabular lining figures.
pub const LABEL: TextStyle = TextStyle::new(11.0, 530.0).lh(11.0).tracking(0.05).features("\"tnum\", \"lnum\"");

/// A command's chord as uppercase keycap chips: CTRL SHIFT T off macOS, ⇧ ⌘ T on macOS.
/// Empty when the command has no chord here.
pub fn keycaps(p: &Pal, bind: Bind) -> El {
    chips(p, bind.keycaps())
}

/// Renders uppercase keycap labels in neutral colours.
pub fn chips(p: &Pal, caps: Vec<String>) -> El {
    // A chord reads left to right in any window: Ctrl Shift P, never P Shift Ctrl.
    caps.iter().fold(row().key("keys").dir(rune::Direction::Ltr).gap(2.0).center_y(), |r, c| {
        r.child(row().h(14.0).min_w(14.0).px(4.0).center().radius(2.0).fill(p.layer3).child(text(c.to_uppercase()).font(LABEL).color(p.muted)))
    })
}
