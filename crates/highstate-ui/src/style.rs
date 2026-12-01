//! Shared Highstate UI typography, layout metrics, pointer/safe-area frame state, Markdown styling,
//! Find marks, disclosure arrows, and the Soft Radar activity spinner.

use std::ops::Range;

use rune::{Anim, Color, Curve, Easing, El, Icon, LocalTime, TextHighlight, TextStyle, col, el, icon};
use rune_kit::MarkdownStyle;
use rune_theme_opencode::icons as ic;

use crate::palette::Pal;

pub const INSTANT: Anim = Anim::INSTANT;
/// Opacity transition for controls revealed on hover.
pub const HOVER_FADE: Anim = Anim::new(Curve::tween(0.15, Easing::EASE));

// Type: Inter variable (weights 440/530/670 are real instances) and IBM Plex Mono.
pub const UI: TextStyle = TextStyle::new(13.0, 440.0).lh(16.0).tracking(-0.04);
pub const UI_MED: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);
pub const UI_SMALL: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
pub const MD: TextStyle = TextStyle::new(14.0, 440.0).lh(22.4);
pub const BUBBLE: TextStyle = TextStyle::new(14.0, 440.0).lh(21.0);
pub const H1: TextStyle = TextStyle::new(17.0, 600.0).lh(24.0);
pub const H2: TextStyle = TextStyle::new(15.0, 600.0).lh(24.0);
pub const H3: TextStyle = TextStyle::new(13.0, 600.0).lh(20.0);
// Reply headings use 1.5 line spacing. Lower-level headings share the last style.
pub const MD_H: [TextStyle; 4] = [
    TextStyle::new(17.0, 600.0).lh(25.5),
    TextStyle::new(15.0, 600.0).lh(22.5),
    TextStyle::new(14.0, 670.0).lh(21.0),
    TextStyle::new(14.0, 530.0).lh(21.0),
];
pub const CODE: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(20.0);
/// Monospace text for tool calls, console output and shell commands.
pub const TOOL_CODE: TextStyle = TextStyle::new(13.0, 440.0).mono().lh(20.0).tracking(-0.04);

/// Default timeline content width after subtracting 24 points of padding on each side.
pub const CONTENT_W: f32 = 696.0;

/// At full width the composer dock extends this far past each side of the reply column.
pub const DOCK_SIDE: f32 = 12.0;
pub const DOCK_W: f32 = CONTENT_W + 2.0 * DOCK_SIDE;

/// Corner radius shared by the composer and the paddle that animates out of it.
pub const COMPOSER_RADIUS: f32 = 10.0;

/// The composer surface's background fill: `layer1` in dark mode, `bg_base` in light mode.
pub fn composer_fill(p: &Pal) -> Color {
    if p.dark { p.layer1 } else { p.bg_base }
}

/// Shared outline quote glyph used by quote buttons and quote cards.
pub static OUTLINE_QUOTE: Icon = Icon {
    name: "outline-quote",
    view: 16.0,
    body: r#"<path d="M9.5 8.49927C10.8333 8.49927 12.1667 8.49927 13.5 8.49927C13.5 9.74927 13.5 11.2493 13.5 12.4993C12.1667 12.4993 10.8333 12.4993 9.5 12.4993V7C9.5 5 10.5 3.5 13 3.5001" stroke="currentColor"/><path d="M2.5 8.49927C3.83333 8.49927 5.16667 8.49927 6.5 8.49927C6.5 9.74927 6.5 11.2493 6.5 12.4993C5.16667 12.4993 3.83333 12.4993 2.5 12.4993V7C2.5 5 3.5 3.5 6 3.5001" stroke="currentColor"/>"#,
};

/// Speech bubble used for session mentions in chips and suggestion rows.
pub static SESSION: Icon = Icon {
    name: "comment",
    view: 16.0,
    body: r#"<path d="M1.5 2.5V10.5H5.5L8 13.5L10.5 10.5H14.5V2.5H1.5Z" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

thread_local! {
    /// The column this frame draws at (Timeline width): `CONTENT_W` unless the host says otherwise.
    static SESSION_W: std::cell::Cell<f32> = const { std::cell::Cell::new(CONTENT_W) };
}

/// Timeline width preference. Content widths exclude the two side paddings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Width {
    Focused,
    #[default]
    Comfortable,
    Wide,
}

impl Width {
    pub fn content(self) -> f32 {
        match self {
            Width::Focused => 488.0 - 48.0,
            Width::Comfortable => CONTENT_W,
            Width::Wide => 1000.0 - 48.0,
        }
    }
}

/// The timeline's column this frame: the reply text's measure, where its rows stop growing.
pub fn content_w() -> f32 {
    SESSION_W.get()
}

/// The composer and its docks' width this frame, 12 pt wider than the column each side.
pub fn dock_w() -> f32 {
    content_w() + 2.0 * DOCK_SIDE
}

/// Sets the column the frame's session views draw at; the host calls it before building them.
pub fn set_content_w(w: f32) {
    SESSION_W.set(w);
}

thread_local! {
    /// Whether the host selected the narrow layout for this frame.
    static NARROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Pointer capabilities supplied by the host for this frame.
    static POINTER: std::cell::Cell<Pointer> = const { std::cell::Cell::new(Pointer::Hover) };
}

/// Tells this frame's session views the window is narrow; the host calls it before building them.
pub fn set_narrow(narrow: bool) {
    NARROW.set(narrow);
}

/// Distinguish touch controls from other pointers that cannot hover.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointer { Hover, NoHover, Touch }

pub fn set_pointer(hover_none: bool, touch: bool) {
    POINTER.set(if touch { Pointer::Touch } else if hover_none { Pointer::NoHover } else { Pointer::Hover });
}

/// The pointer can't hover this frame.
pub fn hover_none() -> bool {
    POINTER.get() != Pointer::Hover
}

pub fn touch_controls() -> bool { POINTER.get() == Pointer::Touch }

thread_local! {
    /// A phone's safe area this frame, top/right/bottom/left in points (`Cx::safe_area`).
    static SAFE_AREA: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.0; 4]) };
}

pub fn set_safe_area(insets: [f32; 4]) { SAFE_AREA.set(insets); }

thread_local! {
    /// The page draws on `CpuCanvas` permanently (no WebGPU, or hand-over/device failed): skip
    /// `backdrop_blur` and draw its flat tint instead.
    static PERMANENT_CPU_CANVAS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_permanent_cpu_canvas(on: bool) { PERMANENT_CPU_CANVAS.set(on); }

pub fn permanent_cpu_canvas() -> bool { PERMANENT_CPU_CANVAS.get() }

/// The window keeps its content clear of these and lets its surfaces (the shell's panel, a
/// sheet, the touch bar) run under them to the screen's edge. Zero off a phone.
pub fn safe_area() -> [f32; 4] { SAFE_AREA.get() }

/// Use 16-point input text for touch controls to avoid focus zoom on iOS.
/// Keep the placeholder at the requested size.
pub fn field(edit: &rune::TextEdit, style: TextStyle) -> El {
    if !touch_controls() {
        return rune::text_input(edit, style);
    }
    rune::text_input(edit, TextStyle { size: 16.0, ..style }).placeholder_font(style)
}

/// Keep hover controls visible when the primary pointer cannot hover.
pub fn hover_reveal(e: El) -> El { if hover_none() { e } else { e.group_opacity(0.0, 1.0) } }

/// Whether the host selected the narrow layout for this frame.
pub fn narrow() -> bool {
    NARROW.get()
}

/// Height of the session header in points.
pub const HEADER_H: f32 = 48.0;

thread_local! {
    /// Top offset for sticky headers in the current timeline.
    static STICKY_TOP: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Sets where the rows built next stick their headers; `timeline` sets it before building rows.
pub fn set_sticky_top(top: f32) {
    STICKY_TOP.set(top);
}

/// Pin row headers below the session header when it overlays the timeline, or at the top otherwise.
pub fn sticky_top() -> f32 {
    STICKY_TOP.get()
}

/// Combined horizontal padding: 16 points per side when narrow, 24 otherwise.
pub fn sides() -> f32 {
    if NARROW.get() { 32.0 } else { 48.0 }
}

/// Space above the first timeline row, in addition to the row’s own padding.
pub fn timeline_top() -> f32 {
    8.0
}

/// Upper width limit for message bubbles, which also fit within 82% of the row.
pub const BUBBLE_MAX: f32 = 570.5;

pub const ACTIVE_KEY: &str = "find-active";

/// What a reply's file-naming inline code links to: this, then the code as written.
pub const CODE_LINK: &str = "opencode-code-path:";

/// Point down when expanded and right when collapsed.
pub fn arrow(p: &Pal, open: bool) -> El {
    icon(if open { &ic::FILL_TRIANGLE_DOWN } else { &TRIANGLE_RIGHT }, 16.0).key("chevron").color(p.v1_text_base)
}

/// The collapsed state uses a right-pointing path directly, without a rotation layer.
static TRIANGLE_RIGHT: Icon = Icon {
    name: "oc-fill-triangle-right",
    view: 16.0,
    body: r#"<path d="M6.75194 10.62376C6.41861 10.81816 6 10.57776 6 10.19186V5.8079C6 5.422 6.41861 5.1816 6.75194 5.376L10.5096 7.56797C10.8404 7.76091 10.8404 8.23881 10.5096 8.43175L6.75194 10.62376Z" fill="currentColor"/>"#,
};

/// Enable selection and copying on this element using the timeline selection colour.
pub fn readable(p: &Pal, t: El) -> El {
    t.selectable(true).selection_color(p.timeline_selection)
}

/// Gap between an expanded row and nested text. With the trigger and text leading,
/// this leaves 16 points between the two lines of text.
pub const NESTED_GAP: f32 = 8.0;
/// Between two 28 pt rows around 16 pt lines, and between an open row and a row nested under it:
/// 16 from text to text.
pub const ROW_GAP: f32 = 4.0;

/// Indent expanded content and draw a rail from its first line to its last.
pub fn nested(p: &Pal, gap: f32, content: El) -> El {
    let line = p.border.alpha(p.border.a * 0.5);
    let ink = if gap < NESTED_GAP { 6.0 } else { 2.0 };
    let rail = el().key("rail").pin(Some(2.0), Some(gap + ink), None, Some(ink)).w(1.0).fill(line);
    col().key("nested").w_full().pt(gap).pl(14.0).child(rail).child(content)
}

/// The rail brightens on hover. Its 14-point hit area collapses the row on click
/// without adding a separate tab stop.
pub fn nested_rail<S: 'static>(
    p: &Pal,
    top: f32,
    bottom: f32,
    collapse: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    let line = el()
        .key("rail-line")
        .pin(Some(2.0), Some(0.0), None, Some(0.0))
        .w(1.0)
        .fill(p.border)
        .group_opacity(0.5, 1.0);
    el().key("rail")
        .pin(Some(0.0), Some(top), None, Some(bottom))
        .w(14.0)
        .hover_group()
        .hover_motion(INSTANT, INSTANT)
        .focusable(false)
        .on_press_tx(collapse)
        .child(line)
}

/// Like [`nested`], but clicking the rail collapses the open row.
pub fn nested_collapsible<S: 'static>(
    p: &Pal,
    gap: f32,
    content: El,
    collapse: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    let ink = if gap < NESTED_GAP { 6.0 } else { 2.0 };
    let rail = nested_rail(p, gap + ink, ink, collapse);
    col().key("nested").w_full().pt(gap).pl(14.0).child(rail).child(content)
}

/// Highlight a search match in plain text. Give the active match its own colour and key.
pub fn text_mark(p: &Pal, r: Range<usize>, i: usize, active: bool) -> TextHighlight {
    if active {
        TextHighlight::new(r, p.accent).color(p.bg_deep).pad(0.0).radius(0.0).vpad(0.5).key(ACTIVE_KEY)
    } else {
        TextHighlight::new(r, hit_bg(p)).pad(0.0).radius(0.0).vpad(0.5).key(format!("find-hit-{i}"))
    }
}

/// Use the same active and inactive match styles in Markdown as in plain text.
pub fn markdown_mark(p: &Pal, i: usize, active: bool) -> rune_kit::Highlight {
    if active {
        rune_kit::Highlight::new().bg(p.accent).fg(p.bg_deep).pad(0.0).radius(0.0).vpad(0.5).key(ACTIVE_KEY)
    } else {
        rune_kit::Highlight::new().bg(hit_bg(p)).pad(0.0).radius(0.0).vpad(0.5).key(format!("find-hit-{i}"))
    }
}

fn hit_bg(p: &Pal) -> Color {
    p.accent.alpha(0.28)
}

/// Style timeline Markdown with the supplied body colour and column width. Use the
/// timeline selection colour for selected text and constrain diagrams to the column.
pub fn markdown_style(p: &Pal, color: Color, width: f32) -> MarkdownStyle {
    let k = crate::palette::kit(p);
    let [h1, h2, h3, h4] = MD_H;
    MarkdownStyle::from_kit(k)
        .text(color)
        .muted(p.muted)
        .link(p.accent)
        .link_underline(Color::TRANSPARENT)
        .link_hover(p.accent_hover)
        .inline_code_bg(p.inline_code_bg)
        .inline_code_font(1.0, 530.0)
        .inline_code_pad(4.0)
        .code_block(p.code_bg, p.border)
        // Use the syntax foreground for uncoloured text inside highlighted code blocks.
        .code_block_text(p.syntax.parameter)
        // Use muted text for fences without syntax highlighting.
        .plain_code_text(p.muted)
        .shell_code(p.code_bg, p.border_muted, p.text)
        .quote(p.border, 0.5, 8.0, p.muted)
        .rule(Color::TRANSPARENT)
        .body_font(MD)
        .heading_font(1, h1)
        .heading_font(2, h2)
        .heading_font(3, h3)
        .heading_font(4, h4)
        .list(32.0, 8.0)
        .list_markers_outside(true)
        .list_nested_indent(16.0, 28.0)
        .task_checkbox(13.0, 2.0, 12.0, Some(4.0), checkbox(p, true), checkbox_mark(p), checkbox(p, false), checkbox_border(p))
        .table_card(k)
        .table_header_text(p.muted)
        .table_header_weight(530.0)
        .table_column_align(false)
        // Allow wide tables and code blocks to scroll horizontally within the column.
        .text_width(width)
        .wide_fade(0.0)
        .table_scroll_bar(p.border_muted, p.q.border_strong)
        .link_icons(14.0, 4.0)
        .code_block_font(CODE)
        .selection(p.timeline_selection)
        .diagram_max_width(width)
        // A wide diagram shrinks only as far as its text stays readable (11 pt labels to about
        // 8.5 pt); wider than that it scrolls sideways in the column (session-view's
        // `diagram::frame`), and it still opens full size to be read whole.
        .diagram_min_scale(DIAGRAM_MIN_SCALE)
        .syntax_theme(p.syntax.syntax(rune_kit::syntax::SyntaxTheme::from_kit(k), p.diff_add, p.diff_del))
}

/// The least a diagram in a reply shrinks to fit the column: below it labels get too small to
/// read, so the card scrolls sideways instead.
pub const DIAGRAM_MIN_SCALE: f32 = 0.78;

// Fill colours for read-only task checkboxes, by theme and checked state.
fn checkbox(p: &Pal, checked: bool) -> Color {
    let hex = |s: &str| rune::color::hex(s).unwrap_or(p.layer2);
    match (p.dark, checked) {
        (false, true) => hex("#d2d2d2"),
        (false, false) => hex("#f9f9f9"),
        (true, true) => hex("#757575"),
        (true, false) => hex("#3b3b3b"),
    }
}

fn checkbox_mark(p: &Pal) -> Color {
    rune::color::hex(if p.dark { "#3b3b3b" } else { "#ffffff" }).unwrap_or(p.text)
}

fn checkbox_border(p: &Pal) -> Color {
    rune::color::hex(if p.dark { "#626262" } else { "#d1d1d1" }).unwrap_or(p.border)
}

/// Standard 14-point activity spinner.
pub fn activity_ring(p: &Pal) -> El {
    activity_ring_sized(p, 14.0)
}

/// The spinner at `size`: [`busy_glyph`].
pub fn activity_ring_sized(p: &Pal, size: f32) -> El {
    busy_glyph(crate::palette::kit(p), size)
}

/// The one busy glyph, rune-kit's `Spinner` at `size` in [`busy_ink`]: every row, capsule and
/// card that works draws this, so they all read alike at any size.
pub fn busy_glyph(k: &rune_kit::Kit, size: f32) -> El {
    rune_kit::Spinner::new().size(size).color(busy_ink(k)).build(k).key("ring")
}

/// Use the stronger base icon colour in dark mode to keep the spinner visible on tabs.
pub fn tab_busy_glyph(k: &rune_kit::Kit, size: f32) -> El {
    rune_kit::Spinner::new().size(size).color(if k.dark { k.c.icon_base } else { busy_ink(k) }).build(k).key("ring")
}

/// Shared spinner colour from the current theme.
pub fn busy_ink(k: &rune_kit::Kit) -> Color {
    k.c.icon_muted
}

/// Gradient stops that fade the supplied colour from its original opacity to transparent.
pub fn eased_fade(bg: Color) -> [(f32, Color); 16] {
    [
        (0.0, 1.0), (0.0793, 0.920456), (0.1414, 0.849947), (0.19, 0.786813), (0.2285, 0.729394), (0.2605, 0.676028),
        (0.2895, 0.625055), (0.3191, 0.574815), (0.3527, 0.523647), (0.394, 0.46989), (0.4465, 0.411884), (0.5136, 0.347969),
        (0.599, 0.276484), (0.7062, 0.195767), (0.8387, 0.10416), (1.0, 0.0),
    ]
    .map(|(at, a)| (at, bg.alpha(bg.a * a)))
}

/// `t` as the locale's date formats read it.
pub fn moment(t: LocalTime) -> highstate_i18n::date::Moment {
    highstate_i18n::date::Moment { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, offset: t.offset }
}
