//! Shell call summaries and console output. The console also displays Execute results.

use rune::{Color, El, Tx, col, el, row, text};

use super::plain::one_line;
use super::log::{self, Excerpt};
use super::{Call, Ctx, Display, Phase, Press, Trigger, body, disclosure, field, output, trigger};
use crate::TimelineHost;
use crate::focus::FocusExt;
use crate::palette::Pal;
use crate::style::{INSTANT, TOOL_CODE, readable};

/// Maximum viewport height for scrollable tool output.
pub const MAX_H: f32 = 240.0;

/// A shell call: "Shell" and its command on one line; open, the console. It opens while it
/// runs, its output streaming in.
pub fn shell<S: TimelineHost>(s: &S, p: &Pal, cx: Ctx, c: &Call) -> El {
    let d = Display::of(s, cx, c, true);
    let command = field(c.input, "command").or_else(|| field(c.metadata, "command")).unwrap_or("");
    let out = current_output(s, c);
    // While open the command shows in the console, so the trigger drops it.
    let writing = command.is_empty() && d.phase == Phase::Pending;
    let subtitle = match (d.open() && out.len() <= log::INLINE, writing) {
        (true, _) => None,
        (false, true) => Some(highstate_i18n::t!("ui.tool.shell.writingCommand").to_owned()),
        (false, false) => Some(one_line(command)),
    };
    let t = Trigger { title: highstate_i18n::t!("ui.tool.shell").into(), compact: true, subtitle, code: !writing, tag: outcome(c), ..Default::default() };
    if let Excerpt::Ends {first, last, bytes} = Excerpt::new(out) {
        // Size and the recovery action are useful even while shut. Opening this card changes
        // only its two actual excerpts, never mounts another scrolling console or its chrome.
        let partial = c.metadata["truncated"].as_bool()==Some(true) || d.phase!=Phase::Completed;
        let measure = format!("{}{} B", if partial { "≥ " } else { "" }, highstate_i18n::integer(bytes as i64));
        let label = highstate_i18n::t!("rune.scale.tooLarge", size = measure);
        let save = if partial {format!("{} · {}",highstate_i18n::t!("ui.message.copy"),highstate_i18n::t!("plugin.file.view.preview"))} else {highstate_i18n::t!("rune.scale.save").into()};
        let (session,id)=(cx.session.to_owned(),c.id.to_owned());
        let action=row().key(if partial {"copy-preview"} else {"save-raw"}).role("button").label(save.clone()).focusable(true).focus_default(p).px(8.0).min_h(28.0).center().radius(6.0).fill(p.layer2).hover(p.hover)
            .on_press_tx(move |s:&mut S,tx| if partial {if let Some(value)=super::raw_output(s,&session,&id){tx.copy(value);}} else {s.save_tool_output(&session,&id,tx)})
            .child(text(save).font(crate::style::UI_MED).color(p.text));
        let summary = row().key("size").w_full().gap(8.0).center_y().child(text(label).font(crate::style::UI).color(p.muted).wrap()).child(action);
        let mut card=col().key("large-output").w_full().padding(12.0).gap(4.0).fill(p.bg_base).child(summary);
        if d.open() {
            let head=super::plain::clean(first);
            let tail=super::plain::clean(last);
            let excerpt = readable(p,text(format!("{head}\n…\n{tail}")).font(TOOL_CODE).color(p.muted).wrap_anywhere()).key("excerpt").w_full();
            card=card.child(crate::disclosure::reveal(s.knobs(),excerpt));
        }
        return col().w_full().child(trigger(s,p,cx,c,d,t,Press::Toggle(super::key(c.id)),None)).child(card);
    }
    // Account for the space already below the trigger text when positioning the console.
    disclosure(s, trigger(s, p, cx, c, d, t, Press::Toggle(super::key(c.id)), None), d, || {
        body(console(s, p, cx.session, c.id, (!command.is_empty()).then_some(command), out), false, crate::timeline::rhythm::S - 6.0)
    })
}

/// Describe a stopped command, timeout or nonzero exit status.
fn outcome(c: &Call) -> Option<(String, bool)> {
    let m = c.metadata;
    if m["interrupted"] == true || m["status"] == "killed" || crate::activity::rules::stopped(c.status, m) {
        return Some((highstate_i18n::t!("ui.timeline.shell.stopped").to_owned(), false));
    }
    if m["timeout"] == true || m["status"] == "timeout" {
        return Some((highstate_i18n::t!("ui.timeline.shell.timedOut").to_owned(), true));
    }
    m["exit"].as_i64().filter(|e| *e != 0).map(|e| (highstate_i18n::t!("ui.timeline.shell.exit", code = e), true))
}

/// Return the shell ID and whether to poll. Skip pending calls and saved final results.
/// Poll if the call or its shell is still running; otherwise fetch once.
pub fn follow<'a>(c: &Call<'a>, running: impl Fn(&str) -> bool) -> Option<(&'a str, bool)> {
    let id = field(c.metadata, "shellID")?;
    let saved = c.metadata["status"].as_str().is_some_and(|s| matches!(s, "completed" | "exited" | "timeout" | "killed"));
    if saved || *c.status == highstate_kit::model::ToolStatus::Pending {
        return None;
    }
    Some((id, *c.status == highstate_kit::model::ToolStatus::Running || running(id)))
}

/// Whether the shell console is open, including the default set by timeline preferences.
pub fn console_open<S: TimelineHost>(s: &S, c: &Call) -> bool {
    crate::disclosure::is_open(s, &super::key(c.id), super::default_open(s, c))
}

/// The inset of a section's text, kept while it scrolls.
const PAD: f32 = 12.0;
const RADIUS: f32 = 6.0;
/// Border width before device-pixel snapping.
const RING: f32 = 0.5;

/// Show the command above its output, with separate copy buttons and a shared scroll
/// viewport capped at [`MAX_H`]. Clip the viewport inside the rounded border.
pub fn console<S: TimelineHost>(s: &S, p: &Pal, session: &str, id: &str, command: Option<&str>, out: &str) -> El {
    // Keep terminal text left to right and reserve the snapped border width so the
    // section backgrounds stay inside it at fractional scales.
    let ring = crate::scroller::border_width(RING);
    let card = col()
        .key("console")
        .dir(rune::Direction::Ltr)
        .w_full()
        .max_h(MAX_H + 2.0 * ring)
        .radius(RADIUS)
        .border(RING, p.border)
        .border_layout()
        .fill(p.bg_base)
        .hover_group_focus()
        // Fade the copy controls when the console hover state changes.
        .hover_motion(crate::style::HOVER_FADE, crate::style::HOVER_FADE);
    let inner = (RADIUS - ring).max(0.0);
    let result = !out.is_empty();
    let mut stack = col().key("bash-body").w_full();
    if let Some(cmd) = command {
        let words = text(cmd.to_owned()).font(TOOL_CODE).color(p.text).wrap_anywhere();
        stack = stack.child(section(s, p, session, id, Part { name: "command", fill: p.bg_base, label: highstate_i18n::t!("ui.message.copy"), rule: false }, words));
    }
    if result {
        // A line break that ends the output opens no empty line, as in a `pre`.
        let words = output_view::<S>(p, session, id, out, true);
        stack = stack.child(section(s, p, session, id, Part { name: "result", fill: p.layer1, label: highstate_i18n::t!("ui.message.copyOutput"), rule: command.is_some() }, words));
    }
    // Allow keyboard scrolling after click focus without adding a Tab stop or focus ring.
    let viewport = crate::scroller::scroller("scroll").hidden(
        col()
            .w_full()
            .max_h(MAX_H)
            .shrink()
            .min_h(0.0)
            .corners([inner; 4])
            .clip_corners([inner; 4])
            .focusable(true)
            .tab_index(-1)
            .no_focus_ring()
            .role("region")
            .label_static(highstate_i18n::t!("ui.scrollView.ariaLabel")),
        stack,
    );
    card.child(viewport)
}

/// Resolve by identity on a user action; mounting the card never clones a whole raw output.
pub fn with_call<S: TimelineHost, R>(s: &S, session: &str, id: &str, f: impl FnOnce(Call<'_>) -> R) -> Option<R> {
    use highstate_kit::model::{Message, Part};
    s.with_transcript(session, |t| {
        for m in &t.messages {
            let a = match m { Message::Assistant(a) => a, Message::Note { step, .. } => step, _ => continue };
            for part in &a.parts {
                if let Part::Tool { id: key, name, status, input, metadata, .. } = part && key == id {
                    return Some(f(Call { id: key, name, status, input, metadata }));
                }
            }
        }
        None
    }).flatten()
}

pub fn current_output<'a, S: TimelineHost>(s: &'a S, c: &Call<'a>) -> &'a str {
    follow(c, |_| false).and_then(|(id, _)| s.shell_output(id)).filter(|s| !s.is_empty()).unwrap_or_else(|| output(c))
}

pub fn output_view<S: TimelineHost>(p: &Pal, session: &str, id: &str, raw: &str, shell: bool) -> El {
    let (font, ink, lh) = if shell { (TOOL_CODE, p.muted, 20.0) } else { (crate::style::MD, p.text, 22.4) };
    let view = |t: &str| log::visible::<S>(p, t, font, ink, shell, lh);
    match Excerpt::new(raw) {
        Excerpt::Whole(t) => view(t),
        Excerpt::Ends { first, last, bytes } => {
            let (session, id) = (session.to_owned(), id.to_owned());
            let save = highstate_i18n::t!("rune.scale.save");
            let notice = highstate_i18n::t!("rune.scale.tooLarge", size = format!("{} B", highstate_i18n::integer(bytes as i64)));
            col().w_full().padding(12.0).radius(6.0).fill(p.bg_base).border(0.5,p.ring).gap(4.0)
                .child(row().w_full().gap(8.0).center_y().child(text(notice).font(crate::style::UI).color(p.muted).wrap())
                    .child(row().key("save-raw").role("button").focusable(true).focus_default(p).label_static(save).px(8.0).min_h(28.0).center().radius(6.0).fill(p.layer2).hover(p.hover)
                        .on_press_tx(move |s: &mut S, tx| s.save_tool_output(&session, &id, tx)).child(text(save).font(crate::style::UI_MED).color(p.text))))
                .child(log::visible::<S>(p, &format!("{first}\n…\n{last}"),font,ink,shell,lh))
        }
    }
}

/// Cap the scroll viewport at [`MAX_H`] and hide its scrollbar.
pub fn capped(content: El) -> El {
    // Click to focus for keyboard scrolling without adding a Tab stop or focus ring.
    crate::scroller::scroller("scroll").hidden(
        col()
            .w_full()
            .max_h(MAX_H)
            .focusable(true)
            .tab_index(-1)
            .no_focus_ring()
            .role("region")
            .label_static(highstate_i18n::t!("ui.scrollView.ariaLabel")),
        content,
    )
}

/// One section of a console.
struct Part {
    name: &'static str,
    fill: Color,
    label: &'static str,
    /// A hairline over it, as it follows the command.
    rule: bool,
}

/// One section of the console: its text on its fill, 12 pt in from each edge, and its copy
/// button 4 pt in from the top right. A backdrop of the section's fill sits behind the button,
/// fading out to its left, top and bottom, so text under it softens rather than being cut.
fn section<S: TimelineHost>(s: &S, p: &Pal, session: &str, id: &str, part: Part, words: El) -> El {
    let copy_key = format!("copy-tool-{id}-{}", part.name);
    let (session, id, field_name, fill, label) = (session.to_owned(), id.to_owned(), part.name, part.fill, part.label);
    let done = crate::copied::is_copied(s, &copy_key);
    let button = row()
        .key("copy")
        .role("button")
        .label(if done { highstate_i18n::t!("ui.message.copied") } else { label })
        .help(if done { highstate_i18n::t!("ui.message.copied") } else { label })
        .help_open(done)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .focus_default(p)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .on_press_tx({
            let copy_key = copy_key.clone();
            move |s: &mut S, tx: &mut Tx| {
                let copied = with_call(s, &session, &id, |c| match field_name {
                    "command" => field(c.input, "command").or_else(|| field(c.metadata, "command")).unwrap_or("").to_owned(),
                    _ => super::plain::clean(current_output(s, &c)).into_owned(),
                });
                if let Some(copied) = copied { tx.copy(copied); crate::copied::mark_copied(s, copy_key.clone(), tx); }
            }
        })
        .child(crate::copied::glyph(s, &copy_key, 14.0, p.icon_muted));
    let rule_h = if part.rule { crate::scroller::border_width(RING) } else { 0.0 };
    let backdrop = el().key("backdrop").absolute(-24.0, -4.0).size(52.0, 36.0).clip_fade_linear(24.0, 8.0, 0.0, 8.0).child(el().w_full().h_full().fill(fill));
    let holder = crate::style::hover_reveal(el().key("copy-holder").size(24.0, 24.0).pin(None, Some(4.0 + rule_h), Some(4.0), None)).child(backdrop).child(button);
    // Reserve the snapped divider width above the section padding.
    let inset = col().key("text").w_full().pt(PAD + rule_h).px(PAD).pb(PAD).child(readable(p, words).w_full());
    let mut sec = col().key(part.name).w_full().fill(fill).child(inset).child(holder);
    // Draw the divider above the copy button backdrop.
    if part.rule {
        sec = sec.child(el().key("rule").absolute(0.0, 0.0).w_full().h(rule_h).fill(p.border));
    }
    sec
}
