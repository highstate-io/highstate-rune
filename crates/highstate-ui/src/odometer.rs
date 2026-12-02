//! Animates counts like SwiftUI's `.contentTransition(.numericText(value:))` in the iOS app. Only
//! changed digits roll: up for increases and down for decreases. The digits are tabular, the edges
//! are soft, and width changes ease into place.
//!
//! Use [`odometer`] for counts, including header context and cost, subagents, queued items,
//! question positions, and grouped tools. Key each count by the call, session, or form it belongs
//! to so switching to another one displays its value immediately. Run times update once per second
//! without rolling (`subagents::run_time`).

use rune::{Color, El, Spring, TextStyle};
use rune_kit::RollingText;

/// The roll and the width's ease: quick, with no overshoot, about SwiftUI's
/// `.snappy(duration: 0.25)` without its bounce.
pub const SPRING: Spring = Spring::new(0.3, 0.0);

/// `text`, showing the number `value`, keyed `key` (unique in the window and stable between
/// builds), in `font` with tabular digits. It widens to the right.
pub fn odometer(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text), value, font, color)
}

/// [`odometer`] for a number set against its right edge, so it widens to the left: new digits
/// roll in where they rest instead of sliding in with it.
pub fn odometer_end(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text).trailing(), value, font, color)
}

/// [`odometer`] with its digits rolling a moment apart, as Smooth timeline's counts do.
pub fn odometer_staggered(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text).stagger(0.01), value, font, color)
}

fn build(label: RollingText, value: f64, font: TextStyle, color: Color) -> El {
    label.value(value).font(font.features("\"tnum\"")).color(color).spring(SPRING).build(crate::palette::kit(crate::palette::pal(true)))
}
