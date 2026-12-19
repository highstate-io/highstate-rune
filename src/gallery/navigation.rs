use std::sync::LazyLock;

use rune::{El, Pixels, ScrollSpec, SurfaceFit, Tx, col, el, icon, row, text};
use rune_kit::{ButtonVariant, Kit, MenuItem};

use super::{Confirm, Gallery, Page, SIDEBAR};
use crate::{
    Window,
    ui::{self, Appearance, BODY, HEADING, LABEL, icons as ic, space},
};

const BAR: f32 = 56.0;

fn brand(k: &Kit) -> El {
    static MARK: LazyLock<Pixels> = LazyLock::new(|| {
        let bytes = include_bytes!("../../assets/branding/icon-192.png");
        let (w, h, rgba) = rune::raster_rgba_contain(bytes, 96, 96, rune::ImageLimits::default())
            .expect("bundled Highstate icon");
        Pixels::from_rgba(w, h, rgba)
    });
    row()
        .h(BAR)
        .center_y()
        .px(space::LG)
        .gap(space::SM)
        .child(
            el().size(28.0, 28.0)
                .radius(k.radius.md)
                .pixels_fit(&MARK, SurfaceFit::Fit)
                .a11y_hidden(),
        )
        .child(text("Highstate").font(HEADING).color(k.c.text_base))
}

impl Gallery {
    pub(super) fn sidebar(&self, k: &Kit) -> El {
        let mut list = col().w_full().gap(2.0).padding(space::MD);
        for page in Page::ALL {
            let (label, glyph) = page.item();
            if matches!(page, Page::Buttons | Page::Colors) {
                let group = if page == Page::Buttons {
                    "Components"
                } else {
                    "Foundations"
                };
                list = list.child(
                    text(group)
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted)
                        .px(space::MD)
                        .pt(space::LG)
                        .pb(space::XS),
                );
            }
            let current = page == self.page;
            let ink = if current {
                k.c.text_accent
            } else {
                k.c.icon_muted
            };
            let mut item = row()
                .w_full()
                .h(ui::target_size(k, 34.0))
                .center_y()
                .radius(k.radius.md)
                .px(space::MD)
                .gap(10.0)
                .child(icon(glyph, 16.0).color(ink).a11y_hidden())
                .child(
                    text(label)
                        .font(if current { LABEL } else { BODY })
                        .color(if current { ink } else { k.c.text_base }),
                );
            if current {
                item = item
                    .fill(k.alpha(k.c.text_accent, 0.10))
                    .current(rune::Current::Page);
            }
            list = list.child(
                ui::interactive(k, item, label)
                    .key(format!("nav-{label}"))
                    .on_press(move |s: &mut Window, tx: &mut Tx| s.gallery.navigate(page, tx)),
            );
        }
        let nav = col()
            .key("navigation")
            .role("navigation")
            .label("Gallery sections")
            .w(SIDEBAR - 1.0)
            .h_full()
            .fill(k.c.bg_deep)
            .child(brand(k))
            .child(
                k.scroll_bar(
                    col()
                        .key("nav-scroll")
                        .grow(1.0)
                        .min_h(0.0)
                        .w_full()
                        .scroll(ScrollSpec::default())
                        .child(list),
                ),
            )
            .child(
                row().w_full().padding(space::MD).child(
                    ui::button(k, "Launch screen", ButtonVariant::GhostMuted)
                        .icon(&ic::CHEVRON_LEFT)
                        .on_press(Window::toggle_gallery)
                        .build(k)
                        .key("launch-screen"),
                ),
            );
        row()
            .w(SIDEBAR)
            .h_full()
            .child(nav)
            .child(el().w(1.0).h_full().fill(k.c.border_weak).a11y_hidden())
    }

    fn compact_navigation(&self, k: &Kit, layers: &mut Vec<El>) -> El {
        let trigger = ui::tool(&ic::MENU, "Gallery sections").build(k);
        let mut menu = ui::menu("sections", "Gallery sections", trigger)
            .open_state(&self.navigation, |s: &mut Window| &mut s.gallery.navigation);
        for page in Page::ALL {
            let (title, glyph) = page.item();
            menu = menu.item(
                MenuItem::new(title)
                    .icon(glyph)
                    .radio(self.page == page)
                    .on_select_tx(move |s: &mut Window, tx| s.gallery.navigate(page, tx)),
            );
        }
        menu.separator()
            .item(
                MenuItem::new("Launch screen")
                    .icon(&ic::CHEVRON_LEFT)
                    .on_select_tx(Window::toggle_gallery),
            )
            .build(k, layers)
    }

    pub(super) fn header(&self, k: &Kit, compact: bool, width: f32, layers: &mut Vec<El>) -> El {
        let crumb = row().min_w(0.0).grow(1.0).center_y().gap(space::SM);
        let crumb = if compact {
            crumb.child(self.compact_navigation(k, layers))
        } else {
            crumb
                .child(text("Design system").font(BODY).color(k.c.text_muted))
                .child(
                    icon(&ic::CHEVRON_RIGHT, 16.0)
                        .color(k.c.icon_muted)
                        .a11y_hidden(),
                )
        };
        let reset = |s: &mut Window| s.gallery.confirm = Some((Confirm::Reset, "reset"));
        let reset_button = if width >= 480.0 {
            ui::button(k, "Reset", ButtonVariant::GhostMuted)
                .icon(&ic::RESET)
                .help("Reset all examples")
                .on_press(reset)
                .build(k)
        } else {
            ui::tool(&ic::RESET, "Reset all examples")
                .on_press(reset)
                .build(k)
        };
        row()
            .key("header")
            .w_full()
            .h(BAR)
            .center_y()
            .px(if compact { space::MD } else { space::XL })
            .gap(space::SM)
            .child(
                crumb.child(
                    text(self.page.item().0)
                        .shrink()
                        .truncate()
                        .font(LABEL)
                        .color(k.c.text_base),
                ),
            )
            .child(reset_button.key("reset"))
            .child(
                ui::appearance(k, self.mode)
                    .on_pick(|s: &mut Window, i, _| s.gallery.mode = Appearance::ALL[i])
                    .build(k)
                    .key("appearance"),
            )
    }
}
