//! Compact tooltip typography and semantic text colors. Compact text uses 11 pt medium type
//! with tabular numerals and a 16 pt line height. [`TooltipTextVariant`] lets spans within a
//! tooltip use different tones.

use rune::{Color, El, TextStyle, text};

use crate::palette::Pal;

/// Compact tooltip padding: `padding: 4px 6px`.
pub const COMPACT_PADDING: (f32, f32) = (6.0, 4.0);

/// Compact tooltip line height in points.
pub const COMPACT_LINE_HEIGHT: f32 = 16.0;

/// Color tone for `TooltipText`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipTextVariant {
    #[default]
    Base,
    Muted,
    Faint,
    Accent,
    Warning,
}

impl TooltipTextVariant {
    /// Returns the palette color for this tooltip tone.
    pub fn color(self, p: &Pal) -> Color {
        match self {
            TooltipTextVariant::Base => p.text,
            TooltipTextVariant::Muted => p.muted,
            TooltipTextVariant::Faint => p.faint,
            TooltipTextVariant::Accent => p.accent,
            TooltipTextVariant::Warning => p.warning,
        }
    }
}

/// Applies the compact tooltip line height to the supplied text style.
pub fn compact_text_style(base: TextStyle) -> TextStyle {
    base.lh(COMPACT_LINE_HEIGHT)
}

/// Renders one `TooltipText` span in `variant`'s color.
pub fn tooltip_text(p: &Pal, variant: TooltipTextVariant, label: impl Into<String>) -> El {
    let style = TextStyle::new(11.0, 530.0)
        .lh(COMPACT_LINE_HEIGHT)
        .tracking(0.05)
        .features("'tnum' 1");
    text(label).font(style).color(variant.color(p))
}
