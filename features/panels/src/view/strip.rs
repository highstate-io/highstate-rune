//! Pane tab strip (`tab_bar`), tab triggers, New tab triggers, close button, and strip width layout.

use std::rc::Rc;

use highstate_ui::keymap::Bind;
use rune::{Anim, Color, Drag, El, Icon, PointerPress, ScrollFade, TextStyle, Tx, WheelEvent, el, icon, row, text};
use rune_theme_opencode::icons as ic;
use highstate_ui::focus::FocusExt;
use highstate_ui::palette::Pal;
use highstate_ui::style::{UI, UI_SMALL};
use highstate_ui::tab::TabExt;

use crate::drag::{choose_side_new_tab, side_new_tab_gesture, side_tab_gesture};
use crate::host::PanelsHost;
use crate::state::{
    FocusMode, MouseClose, NewTabEntry, ResolvedEntry, SideMenu, StripScroll, WidthHoldEvent, close_side_tab,
    dismiss_side_new_tab, open_side_new_tab, promote_preview_tab, release_pane_width_hold, select_side_tab,
    toggle_bottom_region,
};
use crate::{CloseButtonMode, SessionPane, TERMINAL_PLUGIN};

use super::pane::pane_slug;

const INSTANT: Anim = Anim::INSTANT;
/// A strip's narrowest tab.
const TAB_MIN_W: f32 = 72.0;

/// Tab labels use `tnum` for tabular numerals. In Inter, enabling it also changes letter advances.
pub const TAB_UI: TextStyle = UI.features("\"tnum\"");
/// File tab filenames use 13 px text at weight 530, with a 21 px line height (14 px × 1.5), zero added letter
/// spacing and `tnum` enabled.
const FILE_TAB_UI: TextStyle = TextStyle::new(13.0, 530.0).lh(21.0).features("\"tnum\"");
const TAB_SMALL: TextStyle = UI_SMALL.features("\"tnum\"");

/// Space after a closable tab's label: 8 pt gap, 20 pt close button, and 4 pt end padding (`tabs-trigger-wrapper`).
const CLOSE_END: f32 = 8.0 + 20.0 + 4.0;

/// A tab key as an element key.
pub(crate) fn safe_id(key: &str) -> String {
    key.replace(':', "-").replace('/', "_")
}

pub(super) fn is_pane_focused(
    host: &dyn PanelsHost,
    pane: SessionPane,
    entries: &[&ResolvedEntry],
    pane_active: Option<&str>,
) -> bool {
    // While the chat or a menu has keyboard focus, the selected tab uses the strip's muted text color.
    // A focused plugin field in the selected tab (such as the browser's address field) counts as
    // focus inside the pane, even if the pane doesn't receive the press.
    let field_in_tab = entries
        .iter()
        .find(|e| pane_active == Some(e.key.as_str()))
        .is_some_and(|e| host.plugin_field_focused(e.plugin));
    // The composer's focus is the side region's input: reading the composer would rebuild the
    // region on every keystroke in it.
    let composing = host.composer_focused_untracked();
    let side = host.side();
    // A focused input inside `#review-panel` fires `focusin` there, lighting the tab even if the
    // region itself was unfocused.
    match side.focus.mode() {
        FocusMode::Quiet => false,
        FocusMode::Active => (side.active_pane_focus == pane || field_in_tab) && !composing && !host.popup_holds_focus(),
        FocusMode::Unfocused => field_in_tab && !composing && !host.popup_holds_focus(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn tab_bar<H: PanelsHost + 'static>(
    host: &H,
    p: &Pal,
    pane: SessionPane,
    (session_id, pane_w): (&str, f32),
    entries: &[&ResolvedEntry],
    pane_active: Option<&str>,
    _preview_key: Option<&str>,
    shown_new_id: Option<&str>,
    live_new: &[&NewTabEntry],
    reserve_toggle: bool,
) -> El {
    // The strip lays out 28-high tabs with 8-point gaps and a 12-point inset. Tabs share space up
    // to their content width and shrink to a 72-point minimum. On overflow, the tabs scroll while
    // `+` stays at the end; each edge fades by the distance hidden there, up to 24 points.
    let slug = pane_slug(pane);
    let controls = pane == SessionPane::Bottom || reserve_toggle;
    let room = pane_w - 24.0 - if controls { 36.0 } else { 0.0 } - 36.0;
    let new_natural = 10.0 + rune::text::measure(highstate_i18n::t!("session.tab.new"), &[], TAB_UI, None).0 + CLOSE_END;
    let focused = is_pane_focused(host, pane, entries, pane_active);
    let active_of = |e: &ResolvedEntry| shown_new_id.is_none() && pane_active == Some(e.key.as_str());
    // A panel's own label (`PanelTab.label`) takes the icon's and the title's place, dimmed when the pane is unfocused.
    let leads: Vec<Option<El>> = entries.iter().map(|e| e.provider.lead(host, p, &e.tab, active_of(e) && focused)).collect();
    let naturals: Vec<f32> = entries
        .iter()
        .zip(&leads)
        .map(|(e, l)| tab_natural(e, l.is_some()) + host.panel_tab_extra_w(e.plugin, &e.tab))
        .chain(live_new.iter().map(|_| new_natural))
        .collect();
    let total_tabs = naturals.len();
    let slot = pane as usize;
    let hold = host.side().width_holds[slot].active(session_id, pane_w, total_tabs);
    let gaps = 8.0 * total_tabs.saturating_sub(1) as f32;
    let computed = strip_widths(&naturals, (room - hold).max(0.0) - gaps);
    let total_drawn_w: f32 = computed.iter().sum::<f32>() + gaps;
    let overflowing = total_drawn_w > room + 0.5;
    let mut widths = computed.into_iter();
    let lead = entries.iter().find(|e| !e.tab.pinned).is_some_and(|e| e.tab.first);
    let scroll_key = format!("side-tab-scroll-{slug}");
    let at = host.side().strips.clone();
    let (wheel_at, laid_at) = (at.clone(), at.clone());
    let (wheel_key, laid_key) = (scroll_key.clone(), scroll_key.clone());
    let sid = session_id.to_owned();
    let mut list = row()
        .key(format!("side-tab-list-{slug}"))
        .gap(8.0)
        .center_y()
        // A strip that grows glides to its end, to show the new tab, or to its start when the
        // tab opened at its lead (`nextTabStripScrollLeft`); the first layout of a session's
        // strip only notes where it stands.
        .on_layout_tx(move |_: &mut H, [_, _, w, _]: [f32; 4], tx: &mut Tx| {
            on_strip_layout(&laid_at, slot, &sid, lead, &laid_key, w, tx);
        });

    let mut tab_idx = 0usize;
    for (entry, lead_el) in entries.iter().zip(leads) {
        let dragging = host.side().pane_drag.dragging() == Some(entry.key.as_str());
        let width = widths.next().unwrap_or(TAB_MIN_W);
        let close_meta = MouseClose {
            session_id: session_id.to_owned(),
            pane_w,
            closed_w: width,
            is_last: tab_idx + 1 == total_tabs,
            overflowing,
            remaining: total_tabs.saturating_sub(1),
            gap: 8.0,
        };
        list = list.child(tab_trigger::<H>(p, pane, entry, lead_el, width, active_of(entry), focused, dragging, close_meta));
        tab_idx += 1;
    }

    for nt in live_new {
        let width = widths.next().unwrap_or(TAB_MIN_W);
        let active = shown_new_id == Some(nt.id.as_str());
        let close_meta = MouseClose {
            session_id: session_id.to_owned(),
            pane_w,
            closed_w: width,
            is_last: tab_idx + 1 == total_tabs,
            overflowing,
            remaining: total_tabs.saturating_sub(1),
            gap: 8.0,
        };
        list = list.child(new_tab_trigger::<H>(p, pane, &nt.id, width, active, focused, close_meta));
        tab_idx += 1;
    }

    let viewport = row()
        .key(scroll_key)
        .h(28.0)
        .shrink()
        .min_w(0.0)
        .scroll_x()
        .scroll_fade(ScrollFade::feather(24.0))
        .on_scroll_offset(move |pos| at[slot].x.set(pos.offset[0]))
        // A notch of an upright wheel moves the strip 50 sideways, down to the right; a
        // sideways one scrolls it as any horizontal viewport.
        .on_wheel(move |_: &mut H, e: WheelEvent, tx: &mut Tx| on_strip_wheel(&wheel_at, slot, &wheel_key, e, tx))
        .child(list);

    // Keep `+` just after the last tab when the tabs fit, and at the strip’s right edge when they overflow.
    let strip = row()
        .key(format!("side-tabs-{slug}"))
        .gap(8.0)
        .center_y()
        .grow(1.0)
        .min_w(0.0)
        // Leaving the strip releases any mouse-close tab width hold.
        .on_hover_change(move |s: &mut H, inside: bool, tx: &mut Tx| {
            if !inside && release_pane_width_hold(s, pane) {
                tx.instant();
            } else {
                tx.live_only();
            }
        })
        .child(viewport)
        .child(
            el().key(format!("side-add-{slug}"))
                .role("button")
                .label_static(highstate_i18n::t!("session.tab.new"))
                .size(28.0, 28.0)
                .radius(6.0)
                .center()
                .hover(p.hover)
                .press(p.pressed)
                .hover_motion(INSTANT, INSTANT)
                .on_press_tx(move |s: &mut H, tx: &mut Tx| on_open_new_tab(s, pane, tx))
                .on_secondary_press(move |s: &mut H, ev: PointerPress, tx: &mut Tx| on_open_add_menu(s, pane, ev, tx))
                .child(icon(&ic::PLUS, 16.0).color(p.icon_muted)),
        );

    // Every pane's strip is `--tabs-bar-height` tall; its controls end at the header's inset.
    let mut bar = row()
        .w_full()
        .h(48.0)
        .pl(12.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .window_drag()
        .child(strip);

    if pane == SessionPane::Bottom {
        bar = bar.child(
            el().key("bottom-hide")
                .role("button")
                .label(Bind::BottomToggle.tip(highstate_i18n::t!("session.panel.bottom.hide")))
                .size(28.0, 28.0)
                .radius(6.0)
                .center()
                .hover(p.hover)
                .press(p.pressed)
                .hover_motion(INSTANT, INSTANT)
                .on_press(|s: &mut H| toggle_bottom_region(s))
                .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted)),
        );
    } else if reserve_toggle {
        // Reserves a 28-point square at the end of the top tab bar for the floating `side-toggle` button.
        // While the region is open the toggle sits in it, in the strip's Tab order.
        let toggle = super::toggle_in_strip(host).then(|| super::strip_toggle(host, p)).flatten();
        bar = bar.child(el().key("side-toggle-slot").size(28.0, 28.0).children(toggle));
    }

    bar
}

fn new_tab_trigger<H: PanelsHost + 'static>(
    p: &Pal,
    pane: SessionPane,
    nid: &str,
    width: f32,
    active: bool,
    focused: bool,
    close_meta: MouseClose,
) -> El {
    let middle_meta = close_meta.clone();
    let drag_nid = nid.to_owned();
    let press_nid = nid.to_owned();
    let close_nid = nid.to_owned();
    let middle_nid = nid.to_owned();
    let shown = active && focused;
    row()
        .key(format!("side-new-{nid}"))
        .role("tab")
        .label_static(highstate_i18n::t!("session.tab.new"))
        .h(28.0)
        .w(width)
        .pl(10.0)
        .pr(4.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover_group()
        .fill(if active { p.layer2 } else { Color::TRANSPARENT })
        .hover(if active { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        // Match the other tabs: select on mouse-down, or on press for keyboard and touch input.
        .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| side_new_tab_gesture(s, pane, &drag_nid, shown, d, tx))
        .on_press_tx(move |s: &mut H, tx: &mut Tx| on_new_tab_press(s, pane, &press_nid, tx))
        .child(
            text(highstate_i18n::t!("session.tab.new"))
                .font(TAB_UI)
                .color(if active && focused { p.text } else { p.muted })
                .truncate_fade()
                .shrink(),
        )
        .child(close_button::<H>(
            p,
            format!("side-new-close-{close_nid}"),
            active,
            move |s: &mut H, tx: &mut Tx| on_mouse_dismiss_new_tab(s, pane, &close_nid, &close_meta, !tx.focus_visible(), tx),
        ))
        // Middle-click dismisses the new tab just like its close button.
        .closable_tab(move |s: &mut H, tx: &mut Tx| on_mouse_dismiss_new_tab(s, pane, &middle_nid, &middle_meta, true, tx))
}

/// Distribute the room remaining after gaps evenly among tabs. Short tabs stop at their natural
/// width, leaving more room for the others. If the 72-point minimums exceed the available room,
/// the strip scrolls.
fn strip_widths(naturals: &[f32], room: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..naturals.len()).collect();
    order.sort_by(|&a, &b| naturals[a].total_cmp(&naturals[b]));
    let mut out = vec![TAB_MIN_W; naturals.len()];
    let (mut left, mut rest) = (room, naturals.len());
    for i in order {
        let w = naturals[i].min(left / rest as f32).max(TAB_MIN_W);
        out[i] = w;
        left -= w;
        rest -= 1;
    }
    out
}

/// Measure the tab at its unshrunk width, including the padding, gaps, badge and close affordance used
/// by `tab_trigger`. Estimate a provider label from its icon and title; terminal and browser labels
/// cap the title at 160 points.
fn tab_natural(entry: &ResolvedEntry, lead: bool) -> f32 {
    let style = if !lead && entry.tab.file.is_some() { FILE_TAB_UI } else { TAB_UI };
    let title = rune::text::measure(&entry.tab.title, &[], style, None).0.ceil();
    let body = match (lead, entry.tab.icon) {
        (true, _) if matches!(entry.plugin, TERMINAL_PLUGIN | "browser") => 22.0 + title.min(160.0),
        // The context label uses a 16-point ring and an 8-point gap before the title.
        (true, _) if entry.plugin == "context" => 24.0 + title,
        (true, _) => 22.0 + title,
        (false, Some(glyph)) if entry.tab.file.is_some() => tab_icon_size(entry, glyph) + 8.0 + title,
        (false, Some(glyph)) => tab_icon_size(entry, glyph) + 6.0 + title,
        (false, None) => title,
    };
    let badge = entry
        .tab
        .badge
        .as_ref()
        .map_or(0.0, |b| 6.0 + rune::text::measure(b, &[], TAB_SMALL, None).0);
    let start = if !lead && entry.tab.file.is_some() { 8.0 } else { 10.0 };
    let end = if entry.tab.can_close() { CLOSE_END } else { 10.0 };
    start + body + badge + end
}

/// A tab icon's size: Review, Files,
/// file badges, and browser page icons all render at 16 pt (`Icon` default `size="small"` = 16 px).
fn tab_icon_size(_entry: &ResolvedEntry, _glyph: &Icon) -> f32 {
    16.0
}

/// One tab of a pane's strip (`PanelTrigger`): 28 tall, 10 in, 72 at the narrowest, the
/// selected one on `layer-02`; 13/440 labels in the muted ink, the selected one's in the base
/// ink while its pane has the keyboard; the 20 pt close button 4 from its end. A press selects
/// it as the button goes down, a drag moves it between panes, a right click opens its menu.
#[allow(clippy::too_many_arguments)]
fn tab_trigger<H: PanelsHost + 'static>(
    p: &Pal,
    pane: SessionPane,
    entry: &ResolvedEntry,
    lead: Option<El>,
    width: f32,
    active: bool,
    focused: bool,
    dragging: bool,
    close_meta: MouseClose,
) -> El {
    let middle_meta = close_meta.clone();
    let select_key = entry.key.clone();
    let promote_key = entry.key.clone();
    let menu_key = entry.key.clone();
    let close_key = entry.key.clone();
    let middle_key = entry.key.clone();
    let drag_key = entry.key.clone();
    let drag_title = entry.tab.title.clone();
    let id = safe_id(&entry.key);

    let label_color = if entry.tab.missing {
        p.faint
    } else if active && focused {
        p.text
    } else {
        p.muted
    };

    let is_file = lead.is_none() && entry.tab.file.is_some();
    let mut pill = row()
        .key(format!("side-tab-{id}"))
        .role("tab")
        .label(entry.tab.title.clone())
        .h(28.0)
        .w(width)
        .pl(if is_file { 8.0 } else { 10.0 })
        .pr(if entry.tab.can_close() { 4.0 } else { 10.0 })
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .focus_inset(p)
        .hover_group()
        .fill(if active { p.layer2 } else { Color::TRANSPARENT })
        .hover(if active { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .opacity(if dragging { 0.4 } else { 1.0 })
        .on_press_tx(move |s: &mut H, tx: &mut Tx| on_tab_press(s, &select_key, tx))
        .on_double_press(move |s: &mut H| promote_preview_tab(s, &promote_key))
        .on_secondary_press(move |s: &mut H, ev: PointerPress, tx: &mut Tx| on_open_tab_menu(s, &menu_key, ev, tx));
    // Close on middle-button release over the tab.
    if entry.tab.can_close() {
        pill = pill.closable_tab(move |s: &mut H, tx: &mut Tx| on_mouse_close_tab(s, pane, &middle_key, &middle_meta, true, tx));
    }
    let (draggable, shown) = (!entry.tab.pinned && entry.tab.draggable, active && focused);
    pill = pill.on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| {
        side_tab_gesture(s, &drag_key, &drag_title, draggable, shown, d, tx);
    });

    if let Some(label) = lead {
        pill = pill.child(label.shrink().min_w(0.0));
    } else if entry.tab.file.is_some() {
        // File labels use a 16-point icon, an 8-point gap and medium-weight text with normal letter spacing.
        let mut visual = row().gap(8.0).center_y().shrink().min_w(0.0);
        if let Some(glyph) = entry.tab.icon {
            let badge = icon(glyph, 16.0).key("icon").color(label_color);
            visual = visual.child(if active {
                badge
            } else {
                el().key("icon")
                    .size(16.0, 16.0)
                    .child(badge.key("icon-color").absolute(0.0, 0.0).group_opacity(0.0, 1.0))
                    .child(
                        icon(glyph, 16.0)
                            .key("icon-mono")
                            .absolute(0.0, 0.0)
                            .icon_one_color()
                            .color(label_color)
                            .group_opacity(1.0, 0.0),
                    )
            });
        }
        visual = visual.child(
            text(entry.tab.title.clone())
                .font(FILE_TAB_UI)
                .color(label_color)
                .truncate_fade()
                .shrink(),
        );
        pill = pill.child(visual);
    } else {
        if let Some(glyph) = entry.tab.icon {
            pill = pill.child(icon(glyph, tab_icon_size(entry, glyph)).color(if active { p.icon } else { p.icon_muted }));
        }
        pill = pill.child(
            text(entry.tab.title.clone())
                .font(TAB_UI)
                .color(label_color)
                .truncate_fade()
                .shrink(),
        );
    }

    if let Some(badge) = &entry.tab.badge {
        pill = pill.child(text(badge.clone()).font(TAB_SMALL).color(p.faint));
    }

    if entry.tab.can_close() {
        let always_visible = entry.tab.closable == CloseButtonMode::Standard || active;
        pill = pill.child(close_button::<H>(
            p,
            format!("side-tab-close-{id}"),
            always_visible,
            move |s: &mut H, tx: &mut Tx| on_mouse_close_tab(s, pane, &close_key, &close_meta, !tx.focus_visible(), tx),
        ));
    }

    pill
}

/// A tab's close button (`tabs-trigger-close-button`): 20 pt, the 16 pt small cross, shown on
/// the selected tab and on hover, 8 after the label (the tab's 6 pt gap and 2 more), as the
/// trigger wrapper's gap puts it.
fn close_button<H: PanelsHost + 'static>(
    p: &Pal,
    key: String,
    shown: bool,
    close: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .ml(2.0)
        .role("button")
        .label_static(highstate_i18n::t!("common.closeTab"))
        .size(20.0, 20.0)
        .radius(4.0)
        .center()
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(close)
        .child(
            icon(&ic::CLOSE, 16.0)
                .color(if shown { p.icon_muted } else { Color::TRANSPARENT })
                .group_color(p.icon_muted),
        )
}

fn on_strip_layout(
    laid_at: &Rc<[StripScroll; 3]>,
    slot: usize,
    sid: &str,
    lead: bool,
    laid_key: &str,
    w: f32,
    tx: &mut Tx,
) {
    let laid = laid_at[slot].laid.replace(Some((sid.to_owned(), w, lead)));
    let Some((_, was_w, was_lead)) = laid.filter(|l| l.0 == sid) else { return };
    if w <= was_w {
        return;
    }
    tx.scroll_to(laid_key.to_owned(), if !was_lead && lead { 0.0 } else { w }, 0.0);
}

fn on_strip_wheel(wheel_at: &Rc<[StripScroll; 3]>, slot: usize, wheel_key: &str, e: WheelEvent, tx: &mut Tx) -> bool {
    // Off macOS Shift turns a wheel sideways, but Chromium hands the page its upright delta.
    let shifted = !cfg!(target_os = "macos") && e.mods.shift && e.dy == 0.0;
    let (dx, dy) = if shifted { (0.0, e.dx) } else { (e.dx, e.dy) };
    if dy.abs() <= dx.abs() {
        return false;
    }
    tx.scroll_to_x(
        wheel_key.to_owned(),
        wheel_at[slot].x.get() + if dy < 0.0 { 50.0 } else { -50.0 },
    );
    true
}

fn on_new_tab_press(host: &mut dyn PanelsHost, pane: SessionPane, nid: &str, tx: &mut Tx) {
    if host.side_mut().pane_drag.take_suppressed() {
        return tx.live_only();
    }
    choose_side_new_tab(host, pane, nid, tx);
}

fn on_mouse_close_tab(
    host: &mut dyn PanelsHost,
    pane: SessionPane,
    key: &str,
    meta: &MouseClose,
    pointer: bool,
    tx: &mut Tx,
) {
    let event = if pointer { WidthHoldEvent::MouseClose(meta.clone()) } else { WidthHoldEvent::Release };
    host.side_mut().width_holds[pane as usize].step(event);
    close_side_tab(host, key, tx);
}

fn on_mouse_dismiss_new_tab(
    host: &mut dyn PanelsHost,
    pane: SessionPane,
    nid: &str,
    meta: &MouseClose,
    pointer: bool,
    tx: &mut Tx,
) {
    tx.instant();
    let event = if pointer { WidthHoldEvent::MouseClose(meta.clone()) } else { WidthHoldEvent::Release };
    host.side_mut().width_holds[pane as usize].step(event);
    dismiss_side_new_tab(host, nid);
}

fn on_open_new_tab(host: &mut dyn PanelsHost, pane: SessionPane, tx: &mut Tx) {
    tx.instant();
    release_pane_width_hold(host, pane);
    open_side_new_tab(host, pane);
    // Pressing `+` focuses the side region so the new tab uses the focused selection color.
    host.side_mut().focus.press();
    host.set_composer_focused(false);
}

fn on_open_add_menu(host: &mut dyn PanelsHost, pane: SessionPane, ev: PointerPress, tx: &mut Tx) {
    tx.instant();
    host.wake_panel_launchers();
    host.side_mut().menu = SideMenu::Add { pane, x: ev.x, y: ev.y };
}

fn on_tab_press(host: &mut dyn PanelsHost, key: &str, tx: &mut Tx) {
    // The press already selected it, and the release that ends a drag isn't a click on
    // the tab under it: either draws nothing. A key or a tap selects it here.
    if host.side_mut().pane_drag.take_suppressed() {
        return tx.live_only();
    }
    select_side_tab(host, key, tx);
}

fn on_open_tab_menu(host: &mut dyn PanelsHost, key: &str, ev: PointerPress, tx: &mut Tx) {
    tx.instant();
    host.side_mut().menu = SideMenu::Tab { key: key.to_owned(), x: ev.x, y: ev.y };
}
