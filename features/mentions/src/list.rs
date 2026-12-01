//! What the popovers and palettes share: the list popover, the highlight that follows a query,
//! arrow-key stepping, and the server's `{ data: [..] }` lists.

use std::rc::Rc;

use highstate_kit::model::SessionInfo;
use highstate_search::query::upsert_latest;
use rune::{Color, Cx, El, KeyEvent, TextEdit, TextStyle, Transition, Tx, col, row, text};
use serde_json::Value;
use highstate_ui::palette::{Elevate as _, Pal};
use highstate_ui::popover::search_field;
use highstate_ui::scroller::scroller;
use highstate_ui::style::{UI, composer_fill};

use crate::MentionsHost;

pub use highstate_ui::popover::{Highlight, cycle};

/// Row labels, descriptions and shortcuts share this style. Descriptions and shortcuts use the muted colour.
const WORDS: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);

/// Composer suggestions: 28 pt rows in 6 pt of padding, at most 320 pt tall, with room
/// reserved to keep some of the timeline in view.
const ROW_H: f32 = 28.0;
const PAD: f32 = 6.0;
const MAX_H: f32 = 320.0;
/// How much of the next row shows under the last whole one.
const PEEK: f32 = 18.0;
/// How much of the timeline above stays in view, at most a quarter of it.
const RESERVE: f32 = 80.0;
/// Height of the empty row, which centres its muted `UI` label vertically.
const EMPTY_H: f32 = 32.0;
/// Height reserved for the optional search row.
const SEARCH_H: f32 = 28.0;

/// The timeline's height over the composer, which the popover keeps some of in view; none without one.
pub fn boundary<S: 'static>(cx: &Cx<S>) -> Option<f32> {
    cx.layout_size("timeline-area").map(|[_, h]| h).filter(|h| *h > 0.0)
}

/// Cap the list height while leaving part of the timeline visible. When space permits,
/// fit whole rows plus a peek at the next suggestion; history uses bottom padding instead.
pub fn max_height(boundary: f32, search: bool, history: bool) -> f32 {
    let limit = MAX_H.min(boundary - RESERVE.min(boundary / 4.0));
    let chrome = PAD * if history { 2.0 } else { 1.0 } + if search { SEARCH_H } else { 0.0 };
    let peek = if history { 0.0 } else { PEEK };
    if limit < chrome + ROW_H + peek {
        return limit;
    }
    chrome + ((limit - chrome - peek) / ROW_H).floor() * ROW_H + peek
}

fn suggest_search_shell(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    search_field(p, "suggest-search-input", edit, placeholder).label(label.to_owned()).spellcheck(false)
}

fn suggest_search_row(field: El) -> El {
    row().key("suggest-search").h(SEARCH_H).w_full().px(8.0).center_y().child(field)
}

fn on_suggest_query(host: &mut dyn MentionsHost, tx: &mut Tx) {
    host.suggest_query(tx);
}

fn on_suggest_key(host: &mut dyn MentionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    host.suggest_key(ev, tx)
}

/// Centre the shared search field in a row with 8 pt horizontal padding.
pub fn suggest_search<H: MentionsHost + 'static>(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    suggest_search_row(
        suggest_search_shell(p, edit, label, placeholder)
            .on_edit(|s: &mut H| s.suggest_search_mut())
            .on_input_change(|s: &mut H, tx: &mut Tx| on_suggest_query(s, tx))
            .on_input_key(|s: &mut H, ev, tx| on_suggest_key(s, ev, tx)),
    )
}

/// The array under a response's `data`, or the value itself when it is one (the fixture's).
pub fn data_list(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("data").unwrap_or(v).as_array().into_iter().flatten()
}

/// Merges `incoming` sessions into `into` in place, replacing matching ids.
pub fn upsert_sessions(into: &mut Vec<SessionInfo>, incoming: Vec<SessionInfo>) {
    upsert_latest(into, incoming, |a, b| a.id == b.id, |s| s.updated);
}

/// One popover's keys and wording.
pub struct Spec {
    /// The popover's key; its list and scroll are `<key>-list` and `<key>-scroll`.
    pub key: &'static str,
    pub label: &'static str,
    pub empty: &'static str,
    pub width: f32,
    /// The timeline's height above the composer, which the popover leaves some of in view;
    /// none where there is no timeline (a new session).
    pub boundary: Option<f32>,
    /// The commands menu's own search field, over its rows and scrolling with them.
    pub search: Option<El>,
}

pub struct Row {
    /// What the app knows the row by: handed to `hover` and `pick`.
    pub id: String,
    pub key: String,
    pub label: String,
    pub lead: Option<El>,
    pub description: String,
    /// Optional muted shortcut label at the end of the row (e.g. `Ctrl+P`).
    pub trail: Option<String>,
}

fn focus_composer_if_auto(host: &mut dyn MentionsHost, tx: &Tx) {
    if host.auto_focus_composer(tx) {
        host.composer_mut().focused = true;
    }
}

fn build_row_shell(p: &Pal, r: Row, is_active: bool) -> El {
    let mut words = row().key("words").grow(1.0).shrink().min_w(0.0).gap(8.0).center_y().children(r.lead);
    words = words.child(text(r.label.clone()).key("label").font(WORDS).color(p.text));
    if !r.description.is_empty() {
        words = words.child(text(r.description).key("description").font(WORDS).color(p.muted).truncate());
    }
    let trail = r.trail.map(|keys| text(keys).key("keys").font(WORDS).color(p.muted));
    row()
        .key(r.key)
        .role("option")
        .label(r.label)
        .focus_selected(is_active)
        .preserve_focus_on_press(true)
        .w_full()
        .h(ROW_H)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if is_active { p.hover } else { Color::TRANSPARENT })
        .child(words)
        .children(trail)
}

fn build_popup_frame(p: &Pal, spec: Spec, row_els: Vec<El>) -> El {
    let empty = row_els.is_empty();
    let count = row_els.len();
    let searching = spec.search.is_some();
    let list = col().key(format!("{}-list", spec.key)).w_full().padding(PAD).children(spec.search).children(row_els);
    let scroll = format!("{}-scroll", spec.key);
    let body = if empty {
        list.child(row().key("empty").h(EMPTY_H).px(8.0).center_y().child(text(spec.empty).font(UI).color(p.muted))).key(scroll)
    } else {
        // Rows scroll beneath the padding and clip at the list edge, without a fade or visible scrollbar.
        let search = if searching { SEARCH_H } else { 0.0 };
        let h = (search + count as f32 * ROW_H + 2.0 * PAD).min(max_height(spec.boundary.unwrap_or(2.0 * MAX_H), searching, false));
        scroller(scroll).hidden(col().w_full().h(h).scroll_margin(PAD), list)
    };
    // The popover has 10 pt corners, a raised ring and drop shadows, but no border of its own.
    col()
        .elevate(p.raised)
        .key(spec.key)
        .role("listbox")
        .label(spec.label)
        .above("composer", 8.0)
        .w(spec.width)
        .radius(10.0)
        .fill(composer_fill(p))
        .clip_soft(0.0)
        .transition(Transition::none())
        // A press anywhere on it leaves the composer focused: a blur would close the popover
        // under the pointer before its row's press landed.
        .preserve_focus_on_press(true)
        .child(body)
}

/// Show the list 8 points above the composer at the width specified by the caller.
pub fn popup<H: MentionsHost + 'static>(
    p: &Pal,
    spec: Spec,
    rows: Vec<Row>,
    active: Option<&str>,
    hover: impl Fn(&mut H, &str, &mut Tx) + 'static,
    pick: impl Fn(&mut H, &str, &mut Tx) + 'static,
) -> El {
    let (hover, pick) = (Rc::new(hover), Rc::new(pick));
    let row_els: Vec<El> = rows
        .into_iter()
        .map(|r| {
            let is_active = active == Some(r.id.as_str());
            let (id_hover, id_press) = (r.id.clone(), r.id.clone());
            let (hover, press) = (hover.clone(), pick.clone());
            build_row_shell(p, r, is_active)
                // Highlight on pointer movement so opening the list under a stationary pointer
                // preserves the active row.
                .on_pointer_move_local(move |s: &mut H, _, tx: &mut Tx| hover(s, &id_hover, tx))
                // Select on release over the row where the press began. VoiceOver activation uses the same handler.
                .on_press_tx(move |s: &mut H, tx: &mut Tx| {
                    focus_composer_if_auto(s, tx);
                    press(s, &id_press, tx);
                })
        })
        .collect();
    build_popup_frame(p, spec, row_els).on_press(|_: &mut H| {})
}
