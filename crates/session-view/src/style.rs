//! Timeline-specific Markdown, reasoning disclosure, and stopped-turn helpers.
//!
//! Shared pure UI tokens, typography, layout metrics, Markdown styling, Find marks, and spinners
//! live in [`highstate_ui::style`] and are re-exported here for compatibility.

use std::ops::Range;

use rune::{Color, El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Markdown, MarkdownStyle};
use rune_theme_opencode::icons as ic;

use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;

pub use highstate_ui::style::*;

/// A thought's Markdown: 13/20 at the body weight.
const THOUGHT: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);

/// Vertical gap between thoughts grouped in one row.
const THOUGHT_RUN_GAP: f32 = 12.0;

/// One thought of a row of thoughts ([`reasoning`]): its words, and whether the model is still
/// writing it.
pub struct ThoughtPart<'a> {
    pub body: &'a str,
    pub streaming: bool,
}

/// Render consecutive thought parts as one disclosure, preserving their order. While `thinking`
/// is true, the 28 pt header shows a shimmering “Thinking” label. Otherwise it shows “Thought”
/// and the combined duration when `secs` is available.
///
/// Opening the disclosure shows the parts as muted Markdown along the [`nested`] rail, with a 12
/// pt paragraph gap between parts.
#[allow(clippy::too_many_arguments)]
pub fn reasoning<S: TimelineHost>(s: &S, p: &Pal, key: &str, parts: &[ThoughtPart], secs: Option<i64>, thinking: bool, open: bool, fade: f32) -> El {
    reasoning_at(s, p, key, parts, secs, thinking, open, fade, sticky_top())
}

/// Render [`reasoning`] with the open header pinned `sticky` points below the top of the scroll
/// viewport, matching `turns::group` and `compaction::quiet_view` (#65246).
#[allow(clippy::too_many_arguments)]
pub fn reasoning_at<S: TimelineHost>(s: &S, p: &Pal, key: &str, parts: &[ThoughtPart], secs: Option<i64>, thinking: bool, open: bool, fade: f32, sticky: f32) -> El {
    let streaming = thinking;
    // `hideDetails={props.parts.every((part) => !part.text.trim())}`.
    let has_details = parts.iter().any(|part| !part.body.trim().is_empty());
    let title = if streaming { crate::working::shimmer(s, p, highstate_i18n::t!("ui.sessionTurn.status.thinking"), UI, 0.0) } else { text(highstate_i18n::t!("ui.message.thought")).font(UI).color(p.muted) };
    let subtitle = match (streaming, secs) {
        (false, Some(secs)) => Some(crate::turns::elapsed(secs * 1000)),
        _ => None,
    };
    let label = match (streaming, &subtitle) {
        (true, _) => highstate_i18n::t!("ui.sessionTurn.status.thinking").to_string(),
        (false, Some(took)) => format!("{} {took}", highstate_i18n::t!("ui.message.thought")),
        (false, None) => highstate_i18n::t!("ui.message.thought").to_string(),
    };
    let trigger = row()
        .key("trigger")
        // Give the trigger the combined accessible name (for example, “Thought 4s”) and omit
        // the duplicate text children from the accessibility tree.
        .label(label)
        .busy(streaming)
        .w_full()
        .h(28.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        // "Thinking" crossfades to "Thought" while the triangle slides over.
        .animate_layout()
        .child(title.key(if streaming { "thinking" } else { "thought" }))
        .children(subtitle.map(|t| text(t).key("subtitle").font(UI.features("'tnum' 1")).color(p.muted).shrink().min_w(0.0).truncate_fade()));
    // A row whose thoughts are all empty is neither expandable nor clickable (`hideDetails`).
    let hold = format!("{key}/head");
    let trigger = if has_details {
        let a = el().key("arrow").w(16.0).h(24.0).center().child(arrow(p, open));
        trigger
            .role("button")
            .expanded(open)
            .focus_default(p)
            .hover_group_focus()
            // The triangle fades in under the pointer or keyboard focus.
            .hover_motion(HOVER_FADE, HOVER_FADE)
            .on_press_tx(crate::disclosure::set::<S>(key.to_owned(), open, hold.clone()))
            .child(if open || hover_none() { a } else { a.group_opacity(0.0, 1.0) })
    } else {
        trigger.role("group")
    };
    // Square opaque `bg_base` bar behind the rounded trigger so lines and the nested rail
    // scrolling beneath never peek through corners, and a collapsing body (`disclosure::reveal`
    // under Rune's `Hold`) wipes cleanly under it.
    let mut head = row().key("head").w_full().child(trigger);
    if has_details {
        head = head.fill(p.bg_base);
    }
    if open && has_details {
        let soft = rune::Shadow { y: 10.0, blur: 20.0, color: p.bg_base, ..Default::default() };
        head = head.sticky_top(sticky).stuck_shadow(soft);
    }
    let mut c = col().w_full().child(head);
    if open && has_details {
        let md = |part: &ThoughtPart| {
            let style = markdown_style(p, p.muted, content_w() - 48.0).body_font(THOUGHT).heading_font(1, THOUGHT).heading_font(2, THOUGHT).heading_font(3, THOUGHT).heading_font(4, THOUGHT);
            markdown_styled::<S, (&[Range<usize>], rune_kit::Highlight)>(p, part.body, fade, part.streaming, style, Vec::new(), Vec::new(), None, &[], None, None)
        };
        // One thought is its words; several stand a paragraph apart, an empty one left out unless
        // the model is writing it.
        let body = match parts {
            [one] => col().key("thought").w_full().child(md(one)),
            _ => col().key("thought").w_full().gap(THOUGHT_RUN_GAP).children(
                parts.iter().enumerate().filter(|(_, part)| part.streaming || !part.body.trim().is_empty()).map(|(i, part)| col().key(format!("part-{i}")).w_full().child(md(part))),
            ),
        };
        c = c.child(crate::disclosure::reveal(
            s.knobs(),
            nested_collapsible(p, NESTED_GAP, body, crate::disclosure::set::<S>(key.to_owned(), true, hold)),
        ));
    }
    c
}

/// Per-markdown code-block wrapping state (`Settings › Timeline › Wrap code blocks` plus any
/// per-block hover toggles keyed by `"{scope}:{index}"`).
#[derive(Clone, Default)]
pub struct CodeWrap {
    pub default: bool,
    pub scope: std::rc::Rc<str>,
    pub overrides: Option<std::rc::Rc<std::collections::HashMap<String, bool>>>,
}

impl CodeWrap {
    pub fn of<S: TimelineHost>(s: &S, scope: &str) -> Self {
        // Only this scope's toggles (`<scope>:<n>`), not every block's the window has.
        let overrides = s
            .code_wrap_overrides()
            .map(|m| m.iter().filter(|(k, _)| k.strip_prefix(scope).is_some_and(|rest| rest.starts_with(':'))).map(|(k, &on)| (k.clone(), on)).collect::<std::collections::HashMap<_, _>>())
            .filter(|m| !m.is_empty())
            .map(std::rc::Rc::new);
        Self { default: s.wrap_code_blocks(), scope: std::rc::Rc::from(scope), overrides }
    }
}

/// `copied` are the copy buttons showing their ticks (`copied::current`), for code blocks' own.
/// `chips` are the tooltips of the session chips in `src` (`session_chips::tips`), by link.
/// `code_links` is the inline code naming files the host found (`TimelineHost::code_links`).
#[allow(clippy::too_many_arguments)]
pub fn markdown_styled<S: TimelineHost, H: rune_kit::markdown::HighlightItem>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    style: MarkdownStyle,
    highlights: Vec<H>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
) -> El {
    markdown_styled_wrap::<S, H>(p, src, fade, streaming, style, highlights, copied, media, chips, tentative, code_links, CodeWrap::default())
}

/// Like [`markdown_styled`], with explicit code-block wrapping preference and per-block overrides.
#[allow(clippy::too_many_arguments)]
pub fn markdown_styled_wrap<S: TimelineHost, H: rune_kit::markdown::HighlightItem>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    style: MarkdownStyle,
    highlights: Vec<H>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
    code_wrap: CodeWrap,
) -> El {
    use crate::user_parts::{session_of_link, session_of_raw_link};
    // Its texts join the timeline's selection group rather than forming one of their own, so
    // a drag runs on out of this reply into the rest of the timeline.
    let style = style.math_scale(crate::scroller::device_scale());
    let full = std::rc::Rc::new(style.clone());
    let pal = *p;
    let rewritten = S::rewrite_markdown(src);
    let md_src = rewritten.as_deref().unwrap_or(src);
    let has_session_refs = !chips.is_empty() || md_src.contains("session-raw:");
    let tips = chips.to_vec();
    let code_click = code_links.clone();
    let code_help = code_links.clone();
    let code_menu = code_links.clone();
    let wrap_default = code_wrap.default;
    let wrap_scope = code_wrap.scope.clone();
    let mut md = Markdown::new(md_src)
        .style(style)
        .highlights(highlights)
        .reveal(fade)
        .streaming(streaming)
        .selectable(true)
        .scroll_wide(true)
        // Long URLs wrap inside the column while `scroll_wide(true)` keeps code and tables scrolling.
        .wrap_anywhere(true)
        .wrap_code(wrap_default)
        .diagram_frame(move |card, d| crate::diagram::frame::<S>(&pal, card, d, &full))
        .code_frame(move |card, c| code_card::<S>(&pal, card, c, &copied, wrap_default, &wrap_scope))
        .on_link_tx(move |s: &mut S, url: &str, tx: &mut Tx| match session_of_link(url) {
            // Ignore middle clicks on internal session links.
            Some(_) if tx.button() == rune::PointerButton::Middle => {}
            Some(id) => s.open_session(id, tx),
            None if session_of_raw_link(url).is_some() => {}
            // Block attacker-authored `[click](opencode-code-path:...)` links in Markdown: only
            // app-verified inline code spans present in `code_links` may use `CODE_LINK`.
            None if url
                .strip_prefix(CODE_LINK)
                .is_some_and(|code| !code_click.as_ref().is_some_and(|f| f.contains(code))) => {}
            None => s.open_link(url, tx),
        })
        // A path in code (verified by `code_links`) or raw unknown session ID has no tooltip;
        // attacker-authored `opencode-code-path:` Markdown links NEVER suppress their hover URL.
        .link_help(move |url| {
            let genuine_code = url
                .strip_prefix(CODE_LINK)
                .is_some_and(|code| code_help.as_ref().is_some_and(|f| f.contains(code)));
            match genuine_code || session_of_raw_link(url).is_some() {
                true => None,
                false => tips.iter().find(|(l, _)| l == url).map(|(_, t)| t.clone()).or_else(|| S::reply_link_help(url)),
            }
        });
    if let Some(overrides) = code_wrap.overrides {
        let scope = code_wrap.scope;
        md = md.code_wrap(move |index, _| overrides.get(&format!("{scope}:{index}")).copied().unwrap_or(wrap_default));
    }
    if has_session_refs {
        md = md.link_style(move |url| crate::session_chips::look(&pal, url));
    }
    let message = media.as_ref().and_then(|m| m.message.clone());
    md = md.on_link_secondary(move |s: &mut S, url: &str, press, tx: &mut Tx| {
        if let Some(id) = session_of_link(url).or_else(|| session_of_raw_link(url)) {
            s.session_chip_menu(id, press, tx);
        } else if url
            .strip_prefix(CODE_LINK)
            .is_some_and(|code| !code_menu.as_ref().is_some_and(|f| f.contains(code)))
        {
            if let Some(mid) = &message {
                let at = crate::images::menu::MenuAt {
                    session: s.active_session_id().map(str::to_owned),
                    message: Some(mid.to_string()),
                    image: None,
                };
                s.context_menu(at, press, tx);
            }
        } else if !s.reply_link_menu(url, press, tx) && let Some(mid) = &message {
            let at = crate::images::menu::MenuAt {
                session: s.active_session_id().map(str::to_owned), message: Some(mid.to_string()), image: None,
            };
            s.context_menu(at, press, tx);
        }
    });
    // A path a finished reply names that the host found is a link in `text-code-path`, without
    // its chip, underlined under the pointer; a press opens it.
    if let Some(found) = code_links {
        md = md.code_link(p.v2.text_code_path, move |code| found.contains(code).then(|| format!("{CODE_LINK}{code}")));
    }
    // Each block reads the way its own words do, code always left to right; until a reply's
    // first words arrive it reads the way its prompt does.
    let md = match tentative {
        Some(d) => md.dir_tentative(d),
        None => md,
    };
    match media {
        Some(m) => crate::images::markdown_pictures::<S>(p, md, m),
        None => md,
    }.build(crate::palette::kit(p)).selection_group(false)
}

/// Render a code block with a hover toolbar inset 4 pt from the top right. The toolbar
/// includes Copy, optional plugin actions, and a per-block Wrap control for overflowing code.
fn code_card<S: TimelineHost>(p: &Pal, card: El, c: &rune_kit::CodeFrame<'_>, copied: &[String], wrap_default: bool, scope: &str) -> El {
    let key = copy_key("code-copy", &(c.index, c.source));
    let copy = copy_button::<S>(p, c.source, key, highstate_i18n::t!("ui.message.copy"), copied);
    let actions = if c.open { Vec::new() } else { S::code_block_actions(p, c.language, c.source) };
    let wrap = (!c.open && c.overflows_at(crate::scroller::device_scale()))
        .then(|| wrap_button::<S>(p, format!("{scope}:{}", c.index), c.wrapped, wrap_default));
    // The opaque code background behind the hover buttons fades 24 pt left and 8 pt down so lines
    // soften instead of cutting off. It extends 3 pt above and to the right of the 4 pt-inset
    // buttons, stopping 1 pt inside the block's 0.5 pt hairline border.
    let backdrop = el()
        .key("code-actions-bg")
        .pin(Some(-24.0), Some(-3.0), Some(-3.0), Some(-8.0))
        .clip_fade_linear(24.0, 0.0, 0.0, 8.0)
        .inert()
        .child(el().w_full().h_full().radius(5.0).fill(p.code_bg));
    let buttons = row()
        .key("code-actions")
        .gap(2.0)
        .pin(None, Some(4.0), Some(4.0), None)
        .child(backdrop)
        .children(actions)
        .children(wrap)
        .child(copy);
    // Show the actions on hover or while any action in the group has keyboard focus,
    // including plugin actions. Keep them visible on devices without hover.
    let idle = if hover_none() { 1.0 } else { 0.0 };
    col()
        .w_full()
        .hover_group_focus()
        .hover_motion(HOVER_FADE, HOVER_FADE)
        .child(card)
        .child(buttons.group_opacity(idle, 1.0))
}

/// The 24 pt ghost button that toggles soft-wrapping for one code block.
fn wrap_button<S: TimelineHost>(p: &Pal, key: String, wrapped: bool, wrap_default: bool) -> El {
    let label = if wrapped { highstate_i18n::t!("ui.message.unwrapLines") } else { highstate_i18n::t!("ui.message.wrapLines") };
    row()
        .key("wrap")
        .role("button")
        .label(label)
        .help(label)
        .help_above()
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(move |s: &mut S, _tx: &mut Tx| {
            let next = !wrapped;
            // Choosing the default again follows Settings › Timeline › Wrap code blocks from then on.
            s.set_code_wrap_override(key.clone(), (next != wrap_default).then_some(next));
        })
        .child(icon(&ic::TEXT_WRAP, 16.0).color(p.icon_muted))
}

/// A copy button's `copied::mark_copied` mark: `prefix` and a hash of `what`.
fn copy_key(prefix: &str, what: &impl std::hash::Hash) -> String {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut h);
    format!("{prefix}-{:016x}", h.finish())
}

/// The 24 pt ghost button that copies `text`, its glyph a tick for a moment after (while
/// `copied` holds its `key`), its tooltip `label` until then.
fn copy_button<S: TimelineHost>(p: &Pal, text: &str, key: String, label: &'static str, copied: &[String]) -> El {
    let done = copied.contains(&key);
    let label = if done { highstate_i18n::t!("ui.message.copied") } else { label };
    let text = text.to_owned();
    row()
        .key("copy")
        .role("button")
        .label(label)
        .help(label)
        .help_above()
        // `forceOpen`: "Copied" stays up for the tick's time, though the press hid the tooltip.
        .help_open(done)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            tx.copy(text.clone());
            crate::copied::mark_copied(s, key.clone(), tx);
        })
        .child(icon(if done { &ic::CHECK } else { &ic::OUTLINE_COPY }, 16.0).color(p.icon_muted))
}

/// `markdown_view` with its body text in `color`, its diagrams at most `width` points wide.
pub fn markdown_tinted<S: TimelineHost>(p: &Pal, src: &str, fade: f32, streaming: bool, color: Color, width: f32) -> El {
    markdown_with_highlights::<S>(p, src, fade, streaming, color, width, Vec::new(), Vec::new(), None, &[], None, None)
}

#[allow(clippy::too_many_arguments)]
pub fn markdown_with_highlights<S: TimelineHost>(
    p: &Pal,
    src: &str,
    fade: f32,
    streaming: bool,
    color: Color,
    width: f32,
    highlights: Vec<(&[Range<usize>], rune_kit::Highlight)>,
    copied: Vec<String>,
    media: Option<crate::images::markdown::MdMedia>,
    chips: &[(String, String)],
    tentative: Option<rune::Direction>,
    code_links: Option<std::rc::Rc<std::collections::HashSet<String>>>,
) -> El {
    markdown_styled::<S, _>(p, src, fade, streaming, markdown_style(p, color, width), highlights, copied, media, chips, tentative, code_links)
}

/// The Interrupted label ends the reply footer. It rises from the departing Working label's text position.
pub fn interrupted_label(p: &Pal) -> El {
    use crate::working::{COPY, COPY_AT, H, LANE_PAD};
    use rune::{Spring, SpringPair, Transition};
    let rise = LANE_PAD + H / 2.0 - (COPY_AT.1 + COPY / 2.0);
    let arrive = Transition::offset(0.0, rise).combined(Transition::opacity());
    row()
        .key("interrupted")
        .h(COPY)
        .center_y()
        .transition(Transition::asymmetric(arrive, Transition::opacity()).springs(SpringPair::new(Spring::new(0.24, 0.0), Spring::new(0.12, 0.0))))
        .child(text(highstate_i18n::t!("ui.message.interrupted")).font(TextStyle::new(12.0, 440.0).lh(18.0).tracking(0.05)).color(p.faint))
}
