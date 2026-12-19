use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{ButtonVariant as Variant, Checkbox, ControlSize, Kit, MenuItem, State};

use super::{Confirm, Gallery, Page, note, section, stack};
use crate::{
    Window,
    ui::{self, BODY, CAPTION, CODE, feedback::Tone, icons as ic, space},
};

const ENVIRONMENTS: &[&str] = &["Development", "Staging", "Production"];
const TONES: [(Tone, &str); 4] = [
    (Tone::Success, "Ready"),
    (Tone::Info, "Running"),
    (Tone::Warning, "Pending"),
    (Tone::Error, "Failed"),
];

fn name_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name.")
    } else if name.len() > 32 {
        Some("Use at most 32 characters.")
    } else if !name
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        Some("Use lowercase letters, digits and hyphens.")
    } else {
        None
    }
}

fn increment(s: &mut Window, tx: &mut Tx) {
    let d = &mut s.gallery.demo;
    d.items = d.items.saturating_add(1);
    s.gallery.notice.show(
        Tone::Success,
        format!("Example added · {} total", d.items),
        tx,
    );
}

fn notify(s: &mut Window, tx: &mut Tx) {
    s.gallery
        .notice
        .show(Tone::Success, "This is a sample notification.", tx);
}

impl Gallery {
    pub(super) fn buttons(&self, k: &Kit) -> El {
        let d = &self.demo;
        let actions = ui::flow()
            .child(
                ui::button(k, "Add", Variant::Submit)
                    .icon(&ic::PLUS)
                    .on_press(increment)
                    .build(k)
                    .key("add"),
            )
            .child(
                ui::button(k, "Duplicate", Variant::Neutral)
                    .icon(&ic::COPY)
                    .disabled(d.items == 0)
                    .on_press(increment)
                    .build(k)
                    .key("duplicate"),
            )
            .child(
                ui::button(k, "Delete", Variant::Danger)
                    .disabled(d.items == 0)
                    .on_press(|s: &mut Window| {
                        s.gallery.confirm = Some((Confirm::Delete, "delete"))
                    })
                    .build(k)
                    .key("delete"),
            );
        let zoom = row()
            .center_y()
            .gap(space::XS)
            .child(
                ui::tool(&ic::MINUS, "Zoom out")
                    .disabled(d.zoom <= 25)
                    .on_press(|s: &mut Window| s.gallery.demo.zoom -= 25)
                    .build(k)
                    .key("zoom-out"),
            )
            .child(
                el().w(42.0)
                    .center()
                    .child(text(format!("{}%", d.zoom)).font(CODE).color(k.c.text_base)),
            )
            .child(
                ui::tool(&ic::PLUS, "Zoom in")
                    .disabled(d.zoom >= 200)
                    .on_press(|s: &mut Window| s.gallery.demo.zoom += 25)
                    .build(k)
                    .key("zoom-in"),
            )
            .child(el().w(1.0).h(16.0).fill(k.c.border_weak))
            .child(
                ui::tool(&ic::FIT, "Reset zoom")
                    .disabled(d.zoom == 100)
                    .on_press(|s: &mut Window| s.gallery.demo.zoom = 100)
                    .build(k)
                    .key("zoom-reset"),
            );
        let noun = if d.items == 1 { "item" } else { "items" };
        let caption = row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text("Actions")
                    .font(k.ty.small_medium)
                    .color(k.c.text_muted),
            )
            .child(
                text(format!("{} {noun}", d.items))
                    .font(CAPTION)
                    .color(k.c.text_muted),
            );
        stack()
            .grow(1.0)
            .justify_between()
            .gap(space::MD)
            .child(col().w_full().gap(space::XS).child(caption).child(actions))
            .child(ui::field(k, "Zoom", zoom, None))
    }

    pub(super) fn fields(&self, k: &Kit, layers: &mut Vec<El>) -> El {
        let error = name_error(&self.demo.name.text);
        let input = ui::input(k, "Name", &self.demo.name)
            .autocapitalize(rune::Autocapitalize::None)
            .autocorrect(false)
            .placeholder("service-name")
            .leading_icon(&ic::BOX)
            .invalid(error.is_some())
            .description(error.unwrap_or("Use lowercase letters, digits and hyphens."))
            .on_edit(|s: &mut Window| &mut s.gallery.demo.name)
            .on_submit(|s: &mut Window, tx| {
                if let Some(error) = name_error(&s.gallery.demo.name.text) {
                    s.gallery.notice.show(Tone::Error, error, tx);
                } else {
                    s.gallery.notice.show(Tone::Success, "Name is valid.", tx);
                }
            })
            .build(k)
            .key("name");
        let select = ui::select(
            "environment",
            "Environment",
            ENVIRONMENTS,
            &self.demo.environment,
        )
        .open_state(&self.picker, |s: &mut Window| &mut s.gallery.picker)
        .on_choose(|s: &mut Window, value, _| s.gallery.demo.environment = value.to_owned())
        .build(k, layers);
        col()
            .w_full()
            .gap(space::MD)
            .child(ui::field(k, "Name", input, error))
            .child(ui::field(k, "Environment", select, None))
    }

    pub(super) fn selection(&self, k: &Kit) -> El {
        let d = &self.demo;
        let switch = |key, label, on, toggle: fn(&mut Window)| {
            ui::switch(label, on)
                .key(key)
                .on_toggle(toggle)
                .build(k)
                .w_full()
                .min_h(ui::target_size(k, 24.0))
                .justify_between()
        };
        stack()
            .grow(1.0)
            .gap(space::SM)
            .justify_between()
            .child(switch("grid", "Show grid", d.grid, |s| {
                s.gallery.demo.grid ^= true
            }))
            .child(switch("snap", "Snap to grid", d.snap, |s| {
                s.gallery.demo.snap ^= true
            }))
            .child(el().w_full().h(1.0).fill(k.c.border_weak).a11y_hidden())
            .child(
                ui::flow()
                    .gap(space::XL)
                    .child(
                        Checkbox::new(d.inputs)
                            .label("Inputs")
                            .on_toggle(|s: &mut Window| s.gallery.demo.inputs ^= true)
                            .build(k)
                            .min_h(ui::target_size(k, 24.0))
                            .key("inputs"),
                    )
                    .child(
                        Checkbox::new(d.outputs)
                            .label("Outputs")
                            .on_toggle(|s: &mut Window| s.gallery.demo.outputs ^= true)
                            .build(k)
                            .min_h(ui::target_size(k, 24.0))
                            .key("outputs"),
                    ),
            )
    }

    pub(super) fn overlays(&self, k: &Kit, layers: &mut Vec<El>) -> El {
        let trigger = ui::button(k, "Menu", Variant::Neutral)
            .icon(&ic::MORE)
            .expanded(self.actions.is_open())
            .build(k)
            .on_secondary_press(|s: &mut Window, point, _| {
                s.gallery.context = Some(point);
                s.gallery.actions.open();
            });
        let mut menu = ui::menu("actions", "Example actions", trigger)
            .open_state(&self.actions, |s: &mut Window| &mut s.gallery.actions)
            .on_toggle(|s: &mut Window| s.gallery.context = None)
            .on_close(|s: &mut Window| s.gallery.context = None)
            .item(
                MenuItem::new("Show grid")
                    .checked(self.demo.grid)
                    .on_select(|s: &mut Window| s.gallery.demo.grid ^= true),
            )
            .item(
                MenuItem::new("Snap to grid")
                    .checked(self.demo.snap)
                    .on_select(|s: &mut Window| s.gallery.demo.snap ^= true),
            )
            .separator()
            .item(
                MenuItem::new("Duplicate")
                    .icon(&ic::COPY)
                    .disabled(self.demo.items == 0)
                    .on_select_tx(increment),
            )
            .item(
                MenuItem::new("Delete")
                    .icon(&ic::TRASH)
                    .danger(true)
                    .disabled(self.demo.items == 0)
                    .on_select(|s: &mut Window| {
                        s.gallery.confirm = Some((Confirm::Delete, "actions-button"))
                    }),
            );
        // Choosing an item closes MenuState without calling on_close. A closed
        // menu must use its normal trigger so the next primary press works.
        if self.actions.is_open()
            && let Some(point) = self.context
        {
            menu = menu.at(point.x, point.y);
        }
        let actions = ui::flow()
            .child(menu.build(k, layers))
            .child(
                ui::button(k, "Dialog", Variant::Neutral)
                    .icon(&ic::DIALOG)
                    .on_press(|s: &mut Window| s.gallery.confirm = Some((Confirm::Reset, "dialog")))
                    .build(k)
                    .key("dialog"),
            )
            .child(
                ui::button(k, "Notify", Variant::Neutral)
                    .icon(&ic::BELL)
                    .on_press(notify)
                    .build(k)
                    .key("notify"),
            );
        let statuses = TONES.into_iter().fold(ui::flow(), |line, (tone, label)| {
            line.child(tone.badge(k, label))
        });
        stack()
            .grow(1.0)
            .justify_between()
            .child(ui::field(k, "Triggers", actions, None))
            .child(ui::field(k, "Status badges", statuses, None))
    }

    pub(super) fn states(&self, k: &Kit, page: Page, width: f32) -> El {
        match page {
            Page::Buttons => {
                let mut sizes = ui::flow();
                for (title, size) in [
                    ("Small", ControlSize::Small),
                    ("Regular", ControlSize::Regular),
                    ("Large", ControlSize::Large),
                    ("Extra large", ControlSize::ExtraLarge),
                ] {
                    sizes = sizes.child(
                        ui::button(k, title, Variant::Neutral)
                            .control_size(size)
                            .on_press(move |s: &mut Window, tx: &mut Tx| {
                                s.gallery.notice.show(
                                    Tone::Info,
                                    format!("{title} button pressed"),
                                    tx,
                                )
                            })
                            .build(k)
                            .min_h(24.0),
                    );
                }
                stack()
                    .child(section(k, "Sizes", width).child(sizes))
                    .child(state_table(k, page, width))
            }
            Page::Fields => {
                let error = name_error(&self.demo.slug.text);
                let editable = ui::input(k, "Identifier", &self.demo.slug)
                    .autocapitalize(rune::Autocapitalize::None)
                    .autocorrect(false)
                    .invalid(error.is_some())
                    .description(error.unwrap_or("Valid identifier"))
                    .on_edit(|s: &mut Window| &mut s.gallery.demo.slug)
                    .build(k)
                    .key("identifier");
                let locked = ui::input(k, "Workspace", &TextEdit::new("Managed by workspace"))
                    .disabled(true)
                    .leading_icon(&ic::LOCK)
                    .build(k);
                let empty = ui::input(k, "Search", &TextEdit::default())
                    .placeholder("Search components")
                    .leading_icon(&ic::SEARCH)
                    .disabled(true)
                    .build(k);
                section(k, "Validation and disabled fields", width)
                    .child(ui::field(k, "Identifier", editable, error))
                    .child(ui::field(k, "Workspace", locked, None))
                    .child(ui::field(k, "Search", empty, None))
            }
            Page::Selection => state_table(k, page, width),
            Page::Overlays => {
                let mut line = ui::flow();
                for (tone, label) in TONES {
                    line = line.child(
                        ui::button(k, label, Variant::Neutral)
                            .on_press(move |s: &mut Window, tx: &mut Tx| {
                                s.gallery
                                    .notice
                                    .show(tone, format!("Example status: {label}"), tx)
                            })
                            .build(k),
                    );
                }
                stack()
                    .child(section(k, "Notifications", width)
                        .child(line)
                        .child(note(k, "Notifications pause while hovered or focused.")))
                    .child(section(k, "Tooltips and menus", width)
                        .child(note(k, "Hover over the eye for a tooltip. Right-click Menu above to open it at the pointer."))
                        .child(ui::flow().child(
                            ui::tool(if self.demo.grid { &ic::EYE } else { &ic::EYE_OFF },
                                if self.demo.grid { "Hide grid" } else { "Show grid" })
                                .pressed(self.demo.grid)
                                .on_press(|s: &mut Window| s.gallery.demo.grid ^= true)
                                .build(k).key("eye"),
                        )))
            }
            _ => unreachable!("only control pages show states"),
        }
    }
}

fn state_table(k: &Kit, page: Page, width: f32) -> El {
    let mut list = section(k, "Interaction states", width);
    for (state, label) in [
        (State::Rest, "Default"),
        (State::Hover, "Hover"),
        (State::Pressed, "Pressed"),
        (State::Focus, "Focus"),
        (State::Disabled, "Disabled"),
    ] {
        let mut line = if width < 440.0 {
            col().gap(space::SM)
        } else {
            row().center_y().gap(space::LG)
        };
        line = line
            .w_full()
            .child(text(label).w(80.0).font(BODY).color(k.c.text_muted));
        let mut samples = ui::flow().gap(space::MD).a11y_hidden();
        if page == Page::Buttons {
            for (variant, name) in [
                (Variant::Submit, "Primary"),
                (Variant::Neutral, "Neutral"),
                (Variant::Ghost, "Ghost"),
                (Variant::Danger, "Danger"),
            ] {
                samples = samples.child(ui::button(k, name, variant).state(state).build(k));
            }
        } else {
            samples = samples.gap(space::LG);
            for on in [false, true] {
                samples = samples
                    .child(ui::switch(label, on).hide_label().state(state).build(k))
                    .child(Checkbox::new(on).state(state).build(k));
            }
            samples = samples.child(
                Checkbox::new(false)
                    .indeterminate(true)
                    .state(state)
                    .build(k),
            );
        }
        list = list.child(line.child(samples.shrink().min_w(0.0)));
    }
    list
}

pub(super) fn confirmation(
    k: &Kit,
    kind: Confirm,
    trigger: &str,
    width: f32,
    layers: &mut Vec<El>,
) {
    let (title, description, action, variant) = match kind {
        Confirm::Reset => (
            "Reset examples?",
            "Restore the sample values in this window.",
            "Reset",
            Variant::Submit,
        ),
        Confirm::Delete => (
            "Delete an item?",
            "Remove one sample item from this window.",
            "Delete",
            Variant::Danger,
        ),
    };
    let close = |s: &mut Window| s.gallery.confirm = None;
    let actions = row()
        .center_y()
        .gap(space::SM)
        .child(
            ui::button(k, "Cancel", Variant::Ghost)
                .on_press(close)
                .build(k)
                .key("cancel")
                .autofocus(),
        )
        .child(
            ui::button(k, action, variant)
                .on_press(move |s: &mut Window, tx: &mut Tx| {
                    let g = &mut s.gallery;
                    g.confirm = None;
                    match kind {
                        Confirm::Reset => {
                            g.demo = Default::default();
                            g.notice.show(Tone::Success, "Examples reset", tx);
                        }
                        Confirm::Delete => {
                            g.demo.items = g.demo.items.saturating_sub(1);
                            g.notice.show(Tone::Info, "Example deleted", tx);
                        }
                    }
                })
                .build(k)
                .key("confirm"),
        );
    ui::dialog("confirmation", title, trigger, width)
        .description(description)
        .on_close(close)
        .footer(actions)
        .build(k, layers);
}
