//! [`rules`] classifies tool calls, [`events`] and [`event_row`] group and display ongoing work,
//! and [`label`] names activity groups.

pub mod event_row;
pub mod events;
pub mod label;
pub mod rules;

use rune::{El, row, text};

use crate::palette::Pal;

/// A status tag follows the row's words: "Failed", "Exit 1", "Stopped". It uses danger colours
/// when `danger` is set and neutral colours otherwise. Height 16, horizontal padding 4,
/// corner radius 2, border 0.5, text size 11 at weight 530.
pub fn tag(p: &Pal, label: &str, danger: bool) -> El {
    let (fill, border, ink) = if danger {
        (p.danger_bg, p.danger_border, p.danger)
    } else {
        (p.layer2, p.border, p.muted)
    };
    row()
        .key(format!("tag-{label}"))
        .h(16.0)
        .px(4.0)
        .center()
        .radius(2.0)
        .border(0.5, border)
        .border_layout()
        .fill(fill)
        // Shift the 11 pt text down one point in the 16 pt badge.
        .child(text(label.to_owned()).font(TAG).color(ink).offset(0.0, 1.0))
}

const TAG: rune::TextStyle = rune::TextStyle::new(11.0, 530.0).lh(11.0).tracking(0.05);
