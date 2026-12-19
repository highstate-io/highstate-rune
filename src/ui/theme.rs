//! Shared design tokens for Highstate controls and surfaces.

use std::rc::Rc;

use rune::{Color, Cx, Shadow, TextStyle};
use rune_kit::{
    BySize, CheckboxColors, Kit, KitEnv, KitTheme, PaletteFocus, PaletteSeed, Radius, StateColors,
    SwitchLook, SwitchMetrics,
};

pub const CAPTION: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
pub const LABEL: TextStyle = TextStyle::new(13.0, 530.0).lh(18.0).tracking(-0.04);
pub const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0).tracking(-0.04);
pub const HEADING: TextStyle = TextStyle::new(15.0, 600.0).lh(21.0).tracking(-0.24);
pub const TITLE: TextStyle = TextStyle::new(23.0, 620.0).lh(30.0).tracking(-0.65);
pub const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(17.0);

pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn resolve(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    pub fn kit<S>(self, cx: &Cx<S>) -> Rc<Kit> {
        let mut env = KitEnv::of(cx);
        env.dark = self.resolve(env.dark);
        theme(&env)
    }
}

pub fn theme(env: &KitEnv) -> Rc<Kit> {
    // KitTheme caches each window environment and follows its input device.
    thread_local! {
        static THEME: KitTheme = KitTheme::new(|env| {
            let kit = palette(env.dark);
            if env.increased_contrast { kit.increased_contrast() } else { kit }
        });
    }
    THEME.with(|theme| theme.kit(env))
}

pub fn target_size(k: &Kit, desktop: f32) -> f32 {
    if k.touch_controls() {
        desktop.max(44.0)
    } else {
        desktop
    }
}

fn palette(dark: bool) -> Kit {
    let pair = |light, night| Color::srgb(if dark { night } else { light });
    let seed = PaletteSeed {
        bg: pair(0xffffff, 0x141414),
        fg: pair(0x20201f, 0xeeeeec),
        accent: Color::BLACK,
    };
    // Keep solid fills black in both themes. Ink and focus sit on the page
    // instead, so they need to reverse on dark surfaces.
    let ink = if dark { Color::WHITE } else { seed.accent };
    let mut k = Kit::from_palette_focus(seed, PaletteFocus::Custom(ink)).with_fill_fields(true);
    k.radius = Radius {
        xs: 3.0,
        sm: 5.0,
        md: 7.0,
        lg: 9.0,
        xl: 12.0,
    };
    k.ty.ui = BODY;
    k.ty.ui_medium = LABEL;
    k.ty.ui_compact = BODY.lh(16.0);
    k.ty.small = CAPTION;
    k.ty.small_medium = TextStyle::new(12.0, 530.0).lh(16.0);
    k.ty.mono = CODE;
    k.popover_escape = true;

    let c = &mut k.c;
    c.bg_deep = pair(0xf8f8f7, 0x0e0e0e);
    c.bg_base = pair(0xffffff, 0x1b1b1b);
    c.bg_button_neutral = pair(0xffffff, 0x292929);
    c.text_muted = pair(0x646461, 0xb2b2ae);
    c.icon_muted = c.text_muted;
    c.text_weak = c.text_muted;
    c.text_faint = c.text_muted;
    c.border_weak = pair(0xe5e5e2, 0x313131);
    c.border_base = pair(0xd7d7d4, 0x414141);
    c.text_accent = ink;
    c.icon_accent = ink;
    c.border_active = pair(0x000000, 0x888888);
    c.bg_icon_button_contrast = c.bg_accent;
    c.submit_fg = Color::WHITE;
    c.submit_icon = c.submit_fg;
    c.submit_highlight = Color::TRANSPARENT;
    c.submit_hover = Color::WHITE.alpha(0.14);
    c.contrast_hover = c.submit_hover;
    c.contrast_pressed = Color::WHITE.alpha(0.24);
    c.knob = c.text_muted;
    c.knob_on = c.submit_fg;
    c.scrim = Color::BLACK.alpha(if dark { 0.62 } else { 0.28 });

    let status = |bg, fg, icon| StateColors {
        bg,
        fg,
        icon,
        border: rune_kit::over(fg.alpha(0.24), bg),
    };
    c.success = status(
        pair(0xe7f7ee, 0x142d21),
        pair(0x18663e, 0x85e2a8),
        pair(0x229358, 0x55cc86),
    );
    c.info = status(
        pair(0xeaf2ff, 0x182940),
        pair(0x2456a1, 0x93bdff),
        pair(0x3574d4, 0x76aafa),
    );
    c.warning = status(
        pair(0xfff3d9, 0x352a14),
        pair(0x825009, 0xf0c46d),
        pair(0xc1801a, 0xe9aa43),
    );
    c.danger = status(
        pair(0xffeded, 0x391d20),
        pair(0xb22f3d, 0xff9aa0),
        pair(0xd44651, 0xff727f),
    );
    let edge = pair(0x898985, 0x7d7d79);
    k.metrics.switch = Some(BySize {
        mini: SwitchMetrics {
            track_width: 30.0,
            track_height: 18.0,
            knob_width: 12.0,
            knob_height: 12.0,
            inset: 3.0,
        },
        ..SwitchMetrics::NS_SWITCH
    });
    k.metrics.switch_look = Some(SwitchLook {
        track_border: 1.0,
        track_border_off: edge,
        track_border_on: k.c.border_active,
        ..SwitchLook::flat(&k)
    });
    k.metrics.checkbox = Some(CheckboxColors {
        fill: k.c.bg_accent,
        border: k.c.border_active,
        mark: k.c.submit_fg,
        unchecked_border: Some(edge),
        radius: 4.0,
        ..CheckboxColors::kit(&k)
    });

    let drop = |y, blur, opacity| Shadow {
        y,
        blur,
        color: Color::BLACK.alpha(opacity),
        ..Shadow::default()
    };
    k.elevation.raised = vec![drop(1.0, 3.0, if dark { 0.16 } else { 0.045 })];
    k.elevation.floating = vec![
        drop(1.0, 3.0, 0.10),
        drop(6.0, 18.0, if dark { 0.45 } else { 0.12 }),
    ];
    k.elevation.overlay = vec![drop(12.0, 48.0, if dark { 0.65 } else { 0.20 })];
    k
}
