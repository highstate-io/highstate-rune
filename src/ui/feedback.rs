use rune::{El, Icon, Tx, icon, row, text};
use rune_kit::{Kit, StateColors, Toast, ToastRegion};

use super::{icons, space};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Info,
    Warning,
    Error,
}

impl Tone {
    pub fn colors(self, k: &Kit) -> StateColors {
        match self {
            Self::Success => k.c.success,
            Self::Info => k.c.info,
            Self::Warning => k.c.warning,
            Self::Error => k.c.danger,
        }
    }

    fn glyph(self) -> &'static Icon {
        match self {
            Self::Success => &icons::CIRCLE_CHECK,
            Self::Info => &icons::INFO,
            Self::Warning => &icons::WARNING,
            Self::Error => &icons::CIRCLE_X,
        }
    }

    pub fn badge(self, k: &Kit, label: &str) -> El {
        let c = self.colors(k);
        row()
            .center_y()
            .gap(space::XS)
            .px(space::SM)
            .h(24.0)
            .radius(k.radius.sm)
            .fill(c.bg)
            .child(icon(self.glyph(), 14.0).color(c.fg).a11y_hidden())
            .child(text(label).font(k.ty.small_medium).color(c.fg))
    }
}

/// One transient notification per window. A replacement gets a fresh deadline;
/// a wake scheduled by its predecessor cannot dismiss it.
#[derive(Default)]
pub struct Notice {
    message: Option<(Tone, String)>,
    until: f64,
    hovered: bool,
    focused: bool,
}

impl Notice {
    pub fn show(&mut self, tone: Tone, message: impl Into<String>, tx: &mut Tx) {
        self.message = Some((tone, message.into()));
        self.arm(tx);
    }

    fn arm(&mut self, tx: &mut Tx) {
        self.until = tx.clock() + 4.0;
        if !self.hovered && !self.focused {
            tx.wake_at(self.until);
        }
    }

    pub fn poll(&mut self, now: f64) -> bool {
        if self.message.is_some() && !self.hovered && !self.focused && now >= self.until {
            *self = Self::default();
            return true;
        }
        false
    }

    pub fn layer<S: 'static>(
        &self,
        k: &Kit,
        width: f32,
        right: f32,
        bottom: f32,
        access: fn(&mut S) -> &mut Notice,
    ) -> Option<El> {
        let (tone, message) = self.message.as_ref()?;
        let toast = Toast::new("notice", message)
            .wrap_title(true)
            .width((width - space::XXL).clamp(180.0, 320.0))
            .lead(icon(tone.glyph(), 16.0).color(tone.colors(k).fg))
            .on_close(move |s: &mut S| *access(s) = Self::default())
            .on_hover_change(move |s: &mut S, hovered, tx| {
                let n = access(s);
                n.hovered = hovered;
                n.arm(tx);
            })
            .on_focus_within_change(move |s: &mut S, focused, tx| {
                let n = access(s);
                n.focused = focused;
                n.arm(tx);
            })
            .build(k);
        Some(
            ToastRegion::new()
                .pin(
                    None,
                    None,
                    Some(right + space::LG),
                    Some(bottom + space::LG),
                )
                .toast(toast)
                .build(k),
        )
    }
}
