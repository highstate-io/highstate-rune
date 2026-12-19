use rune::{Color, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::{Page, note, pad, section, stack};
use crate::{
    Window,
    ui::{self, BODY, CAPTION, CODE, HEADING, LABEL, TITLE, feedback::Tone, icons as ic, space},
};

fn copy(value: &str, tx: &mut Tx) {
    let value = value.to_owned();
    tx.copy_then(value.clone(), move |s: &mut Window, result, tx| {
        if result.is_ok() {
            s.gallery
                .notice
                .show(Tone::Success, format!("Copied {value}"), tx);
        } else {
            s.gallery
                .notice
                .show(Tone::Error, "Clipboard unavailable", tx);
        }
    });
}

fn grid(width: f32, count: usize, minimum: f32, gap: f32) -> (El, f32) {
    let columns = ((width + gap) / (minimum + gap))
        .floor()
        .clamp(1.0, count as f32);
    let cell = ((width + gap) / columns - gap).floor();
    (ui::flow().gap(gap), cell)
}

fn palette(k: &Kit, width: f32, items: &[(&str, Color)]) -> El {
    let (mut samples, cell) = grid(width, items.len(), 77.0, space::SM);
    for &(label, color) in items {
        let value = color.hex()[..7].to_uppercase();
        let swatch = col()
            .w(cell)
            .gap(space::XS)
            .radius(k.radius.md)
            .child(
                el().w_full()
                    .h(46.0)
                    .radius(k.radius.md)
                    .fill(color)
                    .border(1.0, k.c.border_muted)
                    .a11y_hidden(),
            )
            .child(text(label).pt(space::XS).font(LABEL).color(k.c.text_base))
            .child(text(value.clone()).font(CODE).color(k.c.text_muted));
        samples = samples.child(
            ui::interactive(k, swatch, format!("{label} {value}, copy color"))
                .key(format!("color-{label}"))
                .help(format!("Copy {value}"))
                .on_press(move |_: &mut Window, tx: &mut Tx| copy(&value, tx)),
        );
    }
    samples
}

pub(super) fn swatches(k: &Kit, width: f32) -> El {
    let c = &k.c;
    palette(
        k,
        width,
        &[
            ("Ink", c.text_base),
            ("Muted", c.text_muted),
            ("Accent", c.bg_accent),
            ("Success", c.success.icon),
            ("Info", c.info.icon),
            ("Warning", c.warning.icon),
            ("Danger", c.danger.icon),
        ],
    )
}

fn typography(k: &Kit, width: f32) -> El {
    let mut list = section(k, "Type scale", width);
    for (name, sample, style) in [
        ("Title", "Project settings", TITLE),
        ("Heading", "Component library", HEADING),
        ("Label", "Environment", LABEL),
        ("Body", "Select an input to connect.", BODY),
        ("Caption", "Updated just now", CAPTION),
        ("Code", "service.web-api", CODE),
    ] {
        let line = if width >= 520.0 {
            row().center_y().justify_between()
        } else {
            col()
        };
        list = list.child(
            line.w_full()
                .gap(space::SM)
                .child(
                    text(sample)
                        .font(style)
                        .color(k.c.text_base)
                        .shrink()
                        .wrap(),
                )
                .child(
                    text(format!(
                        "{name}  {} / {}  ·  {}",
                        style.size, style.line_height, style.weight
                    ))
                    .font(CODE)
                    .color(k.c.text_muted),
                ),
        );
    }
    list.child(note(
        k,
        "Size / line height in points, followed by font weight.",
    ))
}

fn layout(k: &Kit, width: f32) -> El {
    let mut spacing = ui::flow().gap(space::LG);
    for size in [
        space::XS,
        space::SM,
        space::MD,
        space::LG,
        space::XL,
        space::XXL,
    ] {
        spacing = spacing.child(
            col()
                .w(48.0)
                .items_center()
                .gap(space::SM)
                .child(el().w(size).h(32.0).radius(2.0).fill(k.c.icon_accent))
                .child(text(format!("{size}")).font(CODE).color(k.c.text_muted)),
        );
    }
    let r = k.radius;
    let mut corners = ui::flow().gap(space::LG);
    for radius in [r.xs, r.sm, r.md, r.lg, r.xl] {
        corners = corners.child(
            col()
                .w(48.0)
                .items_center()
                .gap(space::SM)
                .child(
                    el().size(48.0, 40.0)
                        .radius(radius)
                        .fill(k.alpha(k.c.icon_accent, 0.10))
                        .border(1.0, k.c.icon_accent),
                )
                .child(text(format!("{radius}")).font(CODE).color(k.c.text_muted)),
        );
    }
    let mut shadows = ui::flow().gap(space::XL).py(space::MD);
    for (label, layers) in [
        ("Raised", &k.elevation.raised),
        ("Floating", &k.elevation.floating),
        ("Overlay", &k.elevation.overlay),
    ] {
        let sample = el()
            .size(104.0, 64.0)
            .center()
            .fill(k.c.bg_base)
            .radius(r.lg)
            .border(1.0, k.c.border_weak)
            .child(text(label).font(LABEL).color(k.c.text_base));
        shadows = shadows.child(k.elevate(sample, layers));
    }
    stack()
        .child(section(k, "Spacing", width).child(spacing))
        .child(section(k, "Corner radii", width).child(corners))
        .child(section(k, "Shadows", width).child(shadows))
}

const ICONS: &[(&str, &Icon)] = &[
    ("Add", &ic::PLUS),
    ("Remove", &ic::MINUS),
    ("Check", &ic::CHECK),
    ("Close", &ic::CLOSE),
    ("Copy", &ic::COPY),
    ("Delete", &ic::TRASH),
    ("Reset", &ic::RESET),
    ("Fit", &ic::FIT),
    ("Box", &ic::BOX),
    ("Search", &ic::SEARCH),
    ("Lock", &ic::LOCK),
    ("Show", &ic::EYE),
    ("Hide", &ic::EYE_OFF),
    ("Menu", &ic::MENU),
    ("More", &ic::MORE),
    ("Dialog", &ic::DIALOG),
    ("Bell", &ic::BELL),
    ("Clock", &ic::CLOCK),
    ("Success", &ic::CIRCLE_CHECK),
    ("Info", &ic::INFO),
    ("Warning", &ic::WARNING),
    ("Error", &ic::CIRCLE_X),
    ("System", &ic::SYSTEM),
    ("Sun", &ic::SUN),
    ("Moon", &ic::MOON),
    ("Open", &ic::ARROW_UP_RIGHT),
    ("Back", &ic::CHEVRON_LEFT),
    ("Next", &ic::CHEVRON_RIGHT),
];

fn icons(k: &Kit, width: f32, inner: f32) -> El {
    let (mut samples, cell) = grid(inner, ICONS.len(), 88.0, space::SM);
    for (label, glyph) in ICONS.iter().copied().chain(Page::ALL.map(Page::item)) {
        let sample = col()
            .w(cell)
            .h(76.0)
            .center()
            .gap(space::SM)
            .fill(k.c.layer_01)
            .radius(k.radius.md)
            .child(icon(glyph, 18.0).color(k.c.text_base).a11y_hidden())
            .child(text(label).font(CAPTION).color(k.c.text_muted));
        samples = samples.child(
            ui::interactive(k, sample, format!("{label}, copy icon name"))
                .key(format!("icon-{label}"))
                .help(format!("Copy {}", glyph.name))
                .on_press(move |_: &mut Window, tx: &mut Tx| copy(glyph.name, tx)),
        );
    }
    section(k, "Interface icons", width)
        .child(note(k, "Select an icon to copy its name."))
        .child(samples)
}

pub(super) fn page(k: &Kit, page: Page, width: f32) -> El {
    let inner = width - 2.0 * (pad(width) + 1.0);
    match page {
        Page::Colors => stack()
            .child(
                section(k, "Text and status", width)
                    .child(swatches(k, inner))
                    .child(note(k, "Select a swatch to copy its hexadecimal value.")),
            )
            .child(section(k, "Surfaces and borders", width).child(palette(
                k,
                inner,
                &[
                    ("Page", k.c.page),
                    ("Sidebar", k.c.bg_deep),
                    ("Panel", k.c.bg_base),
                    ("Control", k.c.bg_button_neutral),
                    ("Divider", k.c.border_weak),
                    ("Border", k.c.border_base),
                    ("Focus", k.c.border_focus),
                ],
            ))),
        Page::Typography => typography(k, width),
        Page::Layout => layout(k, width),
        Page::Icons => icons(k, width, inner),
        _ => unreachable!("not a foundations page"),
    }
}
