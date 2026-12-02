//! Vertical spacing between visible content edges in the timeline. Use `L` (32 pt) between
//! different actors, around user actions, and before report-back events. Within a reply, use `M`
//! (20 pt) between prose and activity or between assistant activity blocks, and `S` (16 pt)
//! between like items such as prose rows or a script and its file changes.
//!
//! Dividers, compactions, Changed files, the live tail, and tool images retain their own spacing.
//! A settled footer counts toward the gap below its reply text.
//!
//! Rows normally carry the gap above them. The preceding row carries a prompt’s gap so loading
//! older history preserves the prompt’s height ([`space_at`]).

use highstate_kit::model::{Message, Part, Transcript};

use super::{RowContent, RowSpec};
use crate::turns::{self, Block};

/// The small gap: between rows of activity in a reply, or a run of session events
/// (`--timeline-gap-s`).
pub const S: f32 = 16.0;
/// The medium gap: between the agent's words and its activity (`--timeline-gap-m`).
pub const M: f32 = 20.0;
/// The large gap: around each thing the user did, and wherever a block starts
/// (`--timeline-gap-l`).
pub const L: f32 = 32.0;
/// A notice's room over it where nothing here spaces it (under a divider or a footer).
pub const NOTICE_PT: f32 = 12.0;

/// Who a row is (`TimelineBlock`); `None` spaces itself.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    User,
    Agent,
    Event,
}

/// What a row shows (`TimelineItem`): the agent's words, or a line of activity.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    Prose,
    Line,
}

/// A row's place in the rhythm: who and what, how far inside its box what shows starts and
/// ends (a 28 pt trigger's 16 pt line sits 6 in; Markdown's trimmed half-leading, prose_insets), whether it
/// is work reporting back, which always starts a block, and the room at its foot a finished
/// turn's tail holds (`tail::settled_tail`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    who: Who,
    item: Item,
    top: f32,
    bottom: f32,
    reports: bool,
    /// An `AssistantPart` activity row:
    /// blocks stand `M` (20 pt) apart except before a script's own changes, which keep `S` (16 pt).
    assistant_part: bool,
    /// A `Calls::Files` row beginning with a script's own `Step::Change` (`TimelineRow.scriptChanges`).
    script_changes: bool,
    footer: f32,
}

const fn edges(who: Who, item: Item, inset: f32) -> Edges {
    Edges { who, item, top: inset, bottom: inset, reports: false, assistant_part: false, script_changes: false, footer: 0.0 }
}

/// A 28 pt trigger around a 16 pt line.
const LINE_INSET: f32 = 6.0;
/// Return top and bottom leading in points. Round Inter’s ascent and descent to device pixels
/// before splitting the remaining line height; floor the top share and leave the remainder
/// below.
fn line_insets(md: rune::TextStyle) -> (f32, f32) {
    let s = crate::scroller::device_scale();
    let line = (md.line_px() * s * 64.0).round() / 64.0;
    let text = (md.size * s * 1984.0 / 2048.0).round() + (md.size * s * 494.0 / 2048.0).round();
    let over = ((line - text) / 2.0).floor();
    (over / s, (line - text - over) / s)
}

/// Markdown's half-leading over and under its prose text at 14/22.4 (`line_insets(MD)`).
/// 2 and 3.4 at 1x; 2.67 and 3.2 at 1.875x.
pub(crate) fn prose_insets() -> (f32, f32) {
    line_insets(crate::style::MD)
}

fn atx_heading(line: &str) -> Option<rune::TextStyle> {
    let s = line.trim_start_matches(' ');
    if line.len() - s.len() > 3 { return None; }
    let n = s.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&n) { return None; }
    let rest = &s[n..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) { return None; }
    Some(crate::style::MD_H[(n - 1).min(3)])
}

/// Top half-leading of `body`'s first line in points when it starts with text (rather than a
/// fenced block), matching `text-box: trim-both text`.
pub(crate) fn prose_top_inset(body: &str) -> f32 {
    let first = body.trim().lines().next().unwrap_or("");
    if first.starts_with("```") || first.starts_with("~~~") { 0.0 } else { line_insets(atx_heading(first).unwrap_or(crate::style::MD)).0 }
}

/// Bottom half-leading of `body`'s last line in points when it ends in text (rather than a
/// fenced block, table, rule, or image), matching `text-box: trim-both text`.
pub(crate) fn prose_bottom_trim(body: &str) -> f32 {
    let last = body.trim().lines().next_back().unwrap_or("").trim();
    if last.is_empty()
        || last.ends_with("```")
        || last.ends_with("~~~")
        || (last.starts_with('|') && last.ends_with('|'))
        || matches!(last, "---" | "***" | "___")
        || (last.starts_with("![") && last.ends_with(')'))
    {
        return 0.0;
    }
    line_insets(atx_heading(last).unwrap_or(crate::style::MD)).1
}

/// Prose rows apply their own negative bottom margin so `whole_rows()` rounds the trimmed
/// height. Only the top inset belongs here; `parts::footer_top` accounts for the trim when
/// positioning the footer.
fn prose(body: &str) -> Edges {
    Edges { top: prose_top_inset(body), ..edges(Who::Agent, Item::Prose, 0.0) }
}

/// A finished turn's footer under `last_text`: the agent's, holding its footer height
/// (`parts::footer_top` + Copy), which counts toward the gap under it.
fn footer_edges(last_text: Option<&str>, sources: bool) -> Edges {
    let footer = super::parts::footer_top(last_text, sources) + crate::working::COPY;
    Edges { footer, ..edges(Who::Agent, Item::Prose, 0.0) }
}

/// Block `b`'s place in the rhythm, which its row keeps from the fold that made it
/// (`RowContent::Turn`'s `edges`), so spacing a turn never folds it again.
pub fn block_edges(b: &Block) -> Edges {
    match b {
        Block::Text { body, .. } => prose(body),
        // Work reporting back starts a block of its own, which the reply continues.
        Block::Events { steps, .. } => Edges {
            reports: steps.iter().all(|s| matches!(s, turns::Step::Notice(_))),
            assistant_part: true,
            ..edges(Who::Agent, Item::Line, LINE_INSET)
        },
        // Subagent rows and their reports continue the assistant reply.
        Block::Subagent { .. } | Block::Group { .. } | Block::Thought { .. } => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
        Block::Calls { kind, steps, .. } => {
            let top = if *kind == turns::Calls::Files && turns::file_run_head_is_card(steps) { 0.0 } else { LINE_INSET };
            Edges {
                top,
                assistant_part: true,
                script_changes: *kind == turns::Calls::Files && steps.first().is_some_and(|st| matches!(st, turns::Step::Change { .. })),
                ..edges(Who::Agent, Item::Line, LINE_INSET)
            }
        }
        // Its 28 pt header sits 6 in like a trigger, and its open answers end 6 over its foot
        // (`question_row::answered`), so the rhythm measures from the words either way.
        Block::Question { .. } => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
    }
}

fn edges_of(t: &Transcript, row: &RowContent) -> Option<Edges> {
    Some(match row {
        RowContent::User { .. } | RowContent::Pending { .. } => edges(Who::User, Item::Line, 0.0),
        RowContent::Notice(i, ..) => match &t.messages[*i] {
            Message::Notice(n) if crate::turn_errors::is_divider(n) => return None,
            Message::Notice(n) if matches!(n.kind, highstate_kit::model::NoticeKind::Finished(ref f) if f.subagent) => Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
            Message::Notice(n) if matches!(n.kind, highstate_kit::model::NoticeKind::Finished(_)) => Edges { reports: true, assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) },
            _ => edges(Who::Event, Item::Line, 2.0),
        },
        RowContent::PendingNotice(_, subagent, _) => {
            if *subagent {
                Edges { assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) }
            } else {
                Edges { reports: true, assistant_part: true, ..edges(Who::Agent, Item::Line, LINE_INSET) }
            }
        },
        RowContent::Error { .. } => edges(Who::Agent, Item::Line, 0.0),
        RowContent::TurnText { message, part, .. } => match &t.messages[*message] {
            Message::Assistant(a) => match a.parts.get(*part) {
                Some(Part::Text { text }) => prose(text),
                _ => prose(""),
            },
            _ => prose(""),
        },
        RowContent::Turn { edges, .. } => *edges,
        // The running turn's tail spaces itself; a finished one holds its footer.
        RowContent::TurnFooter { reply, sources, .. } => footer_edges(reply.and_then(|i| super::parts::last_reply_text(&t.messages[i])), *sources),
        _ => return None,
    })
}

/// Gap between visible row edges. Adjacent assistant activity blocks use `M`, except
/// for a script followed by its own file changes (`S`).
fn gap(above: Edges, below: Edges) -> f32 {
    if below.reports || above.who != below.who || below.who == Who::User {
        L
    } else if above.item == below.item {
        if above.assistant_part && !below.script_changes { M } else { S }
    } else {
        M
    }
}

/// Sets the room between each row in `out` and the row above it (see the table above), which
/// the row holds over what it shows, or the row above under it over a prompt (`RowSpec::under`).
pub(super) fn space(t: &Transcript, out: &mut [RowSpec]) {
    space_at(t, out, 0..out.len());
}

/// Apply [`space`] to rows in `at`, including the gap from the preceding row where projection spans meet.
///
/// A new row normally carries its own top gap, preserving the height of the settled row above. For a
/// prompt and its pictures, the preceding row carries the gap instead: spans start at prompts
/// (`span::boundary`), so prepending older history must not resize the prompt already on screen. Use
/// whole-point gaps to match virtual row stacking.
pub(super) fn space_at(t: &Transcript, out: &mut [RowSpec], at: std::ops::Range<usize>) {
    let mut above: Option<(usize, Option<Edges>)> = out[..at.start.min(out.len())].iter().enumerate().next_back().map(|(i, r)| (i, edges_of(t, &r.content)));
    let end = at.end.min(out.len());
    for i in at.start.min(end)..end {
        let here = edges_of(t, &out[i].content);
        let Some((up, prev)) = above.replace((i, here)) else { continue };
        if let (Some(prev), Some(h)) = (prev, here) {
            let room = (gap(prev, h) - prev.bottom - prev.footer - h.top).max(0.0);
            match &mut out[i].content {
                // Consecutive prompts hold together as a run (`TurnGap`), which spaces them.
                RowContent::User { top, .. } | RowContent::Pending { top, .. } => if prev.who != Who::User && room > 0.0 { *top = room },
                RowContent::Notice(_, _, pt) | RowContent::PendingNotice(_, _, pt) => *pt = room,
                RowContent::Error { pt, .. } | RowContent::TurnText { pt, .. } | RowContent::Turn { pt, .. } => *pt = room,
                _ => {}
            }
        }
        // A prompt's room, the one rhythm set or the one it was built with under a row rhythm
        // doesn't know, goes to the row above. Never into the running turn's tail: it holds
        // Working's lane, and a steer landing under it must not change its height. The lane
        // already stands taller than `L`, so a prompt under it adds only what `L` lacks
        // (none): its tail seals into a footer `L` over it, and the prompt stays nearly
        // where it stood rather than jumping up by its own room as well.
        let prompt = matches!(out[i].content, RowContent::User { .. } | RowContent::Pending { .. } | RowContent::UserImages { .. });
        let after_active_tail = matches!(out[up].content, RowContent::TurnTail { .. });
        match top_of(&mut out[i].content) {
            Some(room) if prompt && after_active_tail => *room = 0.0,
            Some(room) if prompt => out[up].under = std::mem::take(room).round(),
            Some(room) => *room = room.round(),
            None => {}
        }
    }
}

/// The room a row takes over what it shows. Dividers, a tool's pictures and the turn's tail keep
/// their own.
pub(super) fn top_of(row: &mut RowContent) -> Option<&mut f32> {
    match row {
        RowContent::User { top, .. } | RowContent::Pending { top, .. } => Some(top),
        RowContent::Notice(_, _, pt) | RowContent::PendingNotice(_, _, pt) => Some(pt),
        RowContent::Error { pt, .. } | RowContent::TurnText { pt, .. } | RowContent::Turn { pt, .. } => Some(pt),
        RowContent::UserImages { pt, .. } | RowContent::TurnDiff { pt, .. } => Some(pt),
        _ => None,
    }
}

/// Extra bottom tail room past the 36 pt Working lane: constant `0.0` under any agent output
/// (lines and prose alike) so Working never bobs up and down as tools and prose alternate;
/// `L - S` only right under a prompt before the turn's first output arrives.
pub(super) fn tail_extra(t: &Transcript, rows: &[RowSpec]) -> f32 {
    let Some(prev) = rows.iter().rev().find_map(|r| edges_of(t, &r.content)) else { return 0.0 };
    if prev.who == Who::User { L - S } else { 0.0 }
}
