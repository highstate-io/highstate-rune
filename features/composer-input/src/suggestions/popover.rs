//! Shared composer suggestion popover chrome built over `session_view` (`composer_fill`,
//! `search_field`, `scroller`) for the `/` commands list and Shift+↑ history list.

use rune::{Color, Cx, El, KeyEvent, TextEdit, TextStyle, Transition, Tx, col, row, text};
use serde_json::Value;
use session_view::composer::composer_fill;
use session_view::palette::{Elevate as _, Pal};
use session_view::popover::search_field;
use session_view::scroller::scroller;
use session_view::style::UI;

use super::SuggestionsHost;

/// Row labels, descriptions and shortcuts share this style. Descriptions and shortcuts use the muted colour.
const WORDS: TextStyle = TextStyle::new(13.0, 440.0).lh(24.0);

/// Suggestion popover dimensions in points. The available timeline height can further limit the popover.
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

/// The array under a response's `data`, or the value itself when it is one (the fixture's).
pub fn data_list(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("data").unwrap_or(v).as_array().into_iter().flatten()
}

fn suggest_search_shell(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    search_field(p, "suggest-search-input", edit, placeholder).label(label.to_owned()).spellcheck(false)
}

fn suggest_search_row(field: El) -> El {
    row().key("suggest-search").h(SEARCH_H).w_full().px(8.0).center_y().child(field)
}

fn on_suggest_query(host: &mut dyn SuggestionsHost, tx: &mut Tx) {
    super::suggest_query(host, tx);
}

fn on_suggest_key(host: &mut dyn SuggestionsHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    super::suggest_key(host, ev, tx)
}

/// Centre the shared search field in a row with 8 pt horizontal padding.
pub fn suggest_search<H: SuggestionsHost + 'static>(p: &Pal, edit: &TextEdit, label: &str, placeholder: &str) -> El {
    suggest_search_row(
        suggest_search_shell(p, edit, label, placeholder)
            .on_edit(|s: &mut H| &mut s.suggest_mut().search)
            .on_input_change(|s: &mut H, tx: &mut Tx| on_suggest_query(s, tx))
            .on_input_key(|s: &mut H, ev, tx| on_suggest_key(s, ev, tx)),
    )
}

/// One composer suggestion popover's keys and wording.
pub struct PopoverSpec {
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

/// One option row in [`popup`].
pub struct PopoverRow {
    /// What the suggestion machine knows the row by.
    pub id: String,
    pub key: String,
    pub label: String,
    pub lead: Option<El>,
    pub description: String,
    /// Optional shortcut shown in muted text at the end of the row, e.g. `Ctrl+P`.
    pub trail: Option<String>,
}

fn focus_composer_if_auto(host: &mut dyn SuggestionsHost, tx: &Tx) {
    if host.auto_focus_composer(tx) {
        host.composer_mut().focused = true;
    }
}

fn on_popup_pointed(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    super::suggest_pointed(host, id, tx);
}

fn on_popup_pick(host: &mut dyn SuggestionsHost, id: &str, tx: &mut Tx) {
    focus_composer_if_auto(host, tx);
    super::suggest_pick(host, id, tx);
}

fn build_row_shell(p: &Pal, r: PopoverRow, is_active: bool) -> El {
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

fn build_popup_frame(p: &Pal, spec: PopoverSpec, row_els: Vec<El>) -> El {
    let empty = row_els.is_empty();
    let count = row_els.len();
    let searching = spec.search.is_some();
    let list = col().key(format!("{}-list", spec.key)).w_full().padding(PAD).children(spec.search).children(row_els);
    let scroll = format!("{}-scroll", spec.key);
    let body = if empty {
        list.child(row().key("empty").h(EMPTY_H).px(8.0).center_y().child(text(spec.empty).font(UI).color(p.muted))).key(scroll)
    } else {
        // Rows scroll under the padding and are clipped at the viewport edge, with no fade or scrollbar.
        let search = if searching { SEARCH_H } else { 0.0 };
        let h = (search + count as f32 * ROW_H + 2.0 * PAD).min(max_height(spec.boundary.unwrap_or(2.0 * MAX_H), searching, false));
        scroller(scroll).hidden(col().w_full().h(h).scroll_margin(PAD), list)
    };
    // The popover has a raised background in dark mode, 10 pt corners, a raised ring and drop
    // shadows, with no border of its own.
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
pub fn popup<H: SuggestionsHost + 'static>(p: &Pal, spec: PopoverSpec, rows: Vec<PopoverRow>, active: Option<&str>) -> El {
    let row_els: Vec<El> = rows
        .into_iter()
        .map(|r| {
            let is_active = active == Some(r.id.as_str());
            let (id_hover, id_press) = (r.id.clone(), r.id.clone());
            build_row_shell(p, r, is_active)
                // Highlight on pointer movement so opening the list under a stationary pointer
                // preserves the active row.
                .on_pointer_move_local(move |s: &mut H, _, tx: &mut Tx| on_popup_pointed(s, &id_hover, tx))
                // Select on release over the row where the press began, or on a VoiceOver press.
                .on_press_tx(move |s: &mut H, tx: &mut Tx| on_popup_pick(s, &id_press, tx))
        })
        .collect();
    build_popup_frame(p, spec, row_els).on_press(|_: &mut H| {})
}
