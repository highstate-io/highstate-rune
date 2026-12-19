//! The Highstate skin and reusable controls. Builders stay unbound until the
//! caller supplies the window's edit lens, command or selection handler.

pub mod feedback;
pub mod icons;
mod theme;

use rune::{Cx, El, Icon, TextEdit, col, icon, row, text};
use rune_kit::{
    Button, ButtonSkin, ButtonVariant, ControlSize, Dialog, IconButton, IconButtonVariant, Kit,
    Menu, SegmentedControl, Select, SelectAppearance, Switch, TextInput, TooltipAppearance,
    TooltipStyle,
};

pub use theme::*;

pub fn configure<S>(cx: &mut Cx<S>, k: &Kit) {
    // Keep Rune's modal focus order: a menu opens on its first enabled item.
    cx.press_on_return();
    cx.tab_into_view();
    cx.focus_into_popovers();
    cx.focus_ring(2.0, 2.0, k.c.border_focus);
    cx.help_look(TooltipStyle::from_kit(k, TooltipAppearance::Compact).help_look());
}

pub fn flow() -> El {
    row().w_full().gap(space::SM).center_y().flex_wrap()
}

pub fn panel(k: &Kit) -> El {
    k.elevate(
        col()
            .fill(k.c.bg_base)
            .border(1.0, k.c.border_weak)
            .radius(k.radius.xl)
            .gap(space::LG),
        &k.elevation.raised,
    )
}

pub fn interactive(k: &Kit, el: El, name: impl Into<String>) -> El {
    k.interactive(el.role("button").label(name).focusable(true))
        .focus_ring(2.0, 1.0, k.c.border_focus)
}

pub fn button(k: &Kit, label: impl Into<String>, variant: ButtonVariant) -> Button {
    let button = Button::new(label)
        .variant(variant)
        .control_size(ControlSize::Large);
    if k.dark && variant == ButtonVariant::Submit {
        button.skin(ButtonSkin::for_variant(k, variant).ring(Some((1.0, k.c.border_active))))
    } else {
        button
    }
}

pub fn tool(glyph: &'static Icon, label: &'static str) -> IconButton {
    IconButton::new(glyph)
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .help(label)
        .control_size(ControlSize::Large)
}

pub fn input(k: &Kit, label: &str, value: &TextEdit) -> TextInput {
    TextInput::new(value)
        .label(label)
        .text_style(BODY.lh(24.0))
        .height(target_size(k, 30.0))
}

pub fn field(k: &Kit, label: &str, control: El, error: Option<&str>) -> El {
    let mut field = col()
        .w_full()
        .gap(space::XS)
        .child(text(label).font(k.ty.small_medium).color(k.c.text_muted))
        .child(control);
    if let Some(error) = error {
        field = field.child(
            row()
                .w_full()
                .center_y()
                .gap(space::XS)
                .child(
                    icon(&icons::CIRCLE_X, 14.0)
                        .color(k.c.danger.fg)
                        .a11y_hidden(),
                )
                .child(
                    text(error)
                        .shrink()
                        .wrap()
                        .font(CAPTION)
                        .color(k.c.danger.fg),
                ),
        );
    }
    field
}

pub fn select(key: &str, label: &str, options: &[&str], value: &str) -> Select {
    Select::new(key, options)
        .label(label)
        .appearance(SelectAppearance::Field)
        .fill()
        .current(Some(value))
        .press_on_return(true)
        .popup_autofocus(true)
        .modal_wheel_outside(true)
        .boundary("viewport")
}

pub fn switch(label: &str, checked: bool) -> Switch {
    Switch::new(checked).label(label).flat()
}

pub fn appearance(k: &Kit, mode: Appearance) -> SegmentedControl {
    SegmentedControl::icons_only(
        &[
            ("System", &icons::SYSTEM),
            ("Light", &icons::SUN),
            ("Dark", &icons::MOON),
        ],
        Some(mode as usize),
    )
    .label("Appearance")
    .segment_size(target_size(k, 32.0), target_size(k, 28.0))
    .icon_size(16.0)
    .segment_key(0, "system")
    .segment_key(1, "light")
    .segment_key(2, "dark")
    .help(0, "Follow system appearance")
    .help(1, "Light theme")
    .help(2, "Dark theme")
}

pub fn menu(key: &str, label: &str, trigger: El) -> Menu {
    let button = format!("{key}-button");
    Menu::new(key)
        .label(label)
        .trigger(trigger.key(&button).focusable(true))
        .focus_return(button)
        .min_width(176.0)
        .modal_wheel_outside(true)
        .boundary("viewport")
}

pub fn dialog(key: &str, title: &str, trigger: &str, width: f32) -> Dialog {
    Dialog::new(key, title)
        .open(true)
        .focus_return(trigger)
        .width((width - space::XXL).clamp(200.0, 396.0))
        .layer_margin(space::SM)
        .fit()
        .body_scrollable(true)
}
