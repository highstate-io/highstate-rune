//! Every dialog uses one of four sizes; none sets its own width or height (`scripts/dialog-size.sh`).
//!
//! - `Normal`: 480 wide, 368 tall, for confirmations, sign-ins and small forms.
//! - `Tall`: 480 × 600, for a short form that reveals a list under a choice.
//! - `Large`: 680 × 600, for palettes, pickers and lists.
//! - `XLarge`: 880 × 680, for long documents and settings-like panels.
//!
//! Each preset clamps to the window. A content-fitting, unanchored `Normal` dialog can grow
//! beyond 368 points, leaving 32 points for window margins. Anchored dialogs and larger presets
//! stop at their clamped preset height and keep the same top edge as their content changes.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    #[default]
    Normal,
    Tall,
    Large,
    XLarge,
}

impl DialogSize {
    /// Preset width, reduced if necessary to leave 16 points on each side.
    pub fn width(self, win_w: f32) -> f32 {
        let w = match self {
            DialogSize::Normal | DialogSize::Tall => 480.0,
            DialogSize::Large => 680.0,
            DialogSize::XLarge => 880.0,
        };
        (win_w - 32.0).min(w).max(0.0)
    }

    /// Preset height clamped to the available window height.
    pub fn height(self, win_h: f32) -> f32 {
        match self {
            DialogSize::Normal => (win_h - 32.0).min(368.0),
            DialogSize::Tall | DialogSize::Large => (win_h - 96.0).min(600.0),
            DialogSize::XLarge => (win_h - 96.0).min(680.0),
        }
        .max(0.0)
    }

    /// The most a fitting dialog grows to: its height when it keeps its top edge, else the
    /// window less 32 points.
    pub fn max_height(self, win_h: f32, anchored: bool) -> f32 {
        if anchored || self != DialogSize::Normal { self.height(win_h) } else { (win_h - 32.0).max(0.0) }
    }

    /// Top edge when the full-height dialog is centred in the window.
    pub fn top(self, win_h: f32) -> f32 {
        ((win_h - self.height(win_h)) / 2.0).max(0.0)
    }
}
