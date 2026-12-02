//! Helpers for displaying tool output: clean terminal text, condense subtitles to one line,
//! and render HTTP and HTTPS URLs as links.

use std::borrow::Cow;
use std::ops::Range;

use rune::{El, Link, LinkPaint, Span, Tx, text};

use crate::TimelineHost;
use crate::palette::Pal;

/// Strip recognized ANSI escape sequences. An OSC string starting with `ESC ]` is removed
/// through its terminator (BEL, ESC followed by a backslash, or U+009C). Without a matching
/// terminator, the scanner tries a shorter escape instead of discarding the rest of the text.
pub fn strip_ansi(text: &str) -> Cow<'_, str> {
    if !text.contains(['\u{1b}', '\u{9b}']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\u{1b}', '\u{9b}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        match escape_len(tail) {
            Some(n) => rest = &tail[n..],
            None => {
                let ch = tail.chars().next().map_or(1, char::len_utf8);
                out.push_str(&tail[..ch]);
                rest = &tail[ch..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The byte length of the escape `s` starts with, if it is one.
fn escape_len(s: &str) -> Option<usize> {
    if let Some(payload) = s.strip_prefix("\u{1b}]") {
        let stop = payload.find(['\u{7}', '\u{1b}', '\u{9c}']);
        let end = stop.and_then(|i| {
            let t = &payload[i..];
            if t.starts_with('\u{7}') {
                Some(i + 1)
            } else if t.starts_with("\u{1b}\\") {
                Some(i + 2)
            } else if t.starts_with('\u{9c}') {
                Some(i + '\u{9c}'.len_utf8())
            } else {
                None
            }
        });
        if let Some(end) = end {
            return Some(2 + end);
        }
    }
    let lead = s.chars().next()?.len_utf8();
    let b = &s.as_bytes()[lead..];
    let mut i = b.iter().take_while(|c| b"[]()#;?".contains(c)).count();
    let start = i;
    // Parameters: up to four digits, then `;` or `:` and up to four digits, repeated.
    let digits = |from: usize| b[from..].iter().take(4).take_while(|c| c.is_ascii_digit()).count();
    let n = digits(i);
    if n > 0 {
        i += n;
        while i < b.len() && (b[i] == b';' || b[i] == b':') {
            i += 1;
            i += digits(i);
        }
    }
    let fin = |c: u8| c.is_ascii_digit() || matches!(c, b'A'..=b'P' | b'R'..=b'T' | b'Z' | b'c' | b'f'..=b'n' | b'q'..=b'u' | b'y' | b'=' | b'>' | b'<' | b'~');
    if b.get(i).is_some_and(|&c| fin(c)) {
        return Some(lead + i + 1);
    }
    // The pattern backtracks: a parameter's last digit can be the final byte.
    (i > start && b[i - 1].is_ascii_digit()).then_some(lead + i)
}

/// Strip recognized escapes, then normalize both CRLF and lone CR to LF.
pub fn clean(out: &str) -> Cow<'_, str> {
    let stripped = strip_ansi(out);
    if !stripped.contains('\r') {
        return stripped;
    }
    Cow::Owned(stripped.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Trim outer whitespace and replace each internal run of whitespace with one space.
pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Find byte ranges starting with lowercase `http://` or `https://`. Stop at whitespace,
/// angle brackets, quotes or backticks. Trim trailing punctuation and skip bare schemes.
pub fn urls(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|i| from + i) {
        let tail = &text[at..];
        let scheme = if tail.starts_with("https://") { 8 } else if tail.starts_with("http://") { 7 } else { 0 };
        if scheme == 0 {
            from = at + 4;
            continue;
        }
        let end = tail.find(|c: char| c.is_whitespace() || "<>\"'`".contains(c)).unwrap_or(tail.len());
        let url = tail[..end].trim_end_matches(|c: char| "),.;:!?]".contains(c));
        if url.len() > scheme {
            out.push(at..at + url.len());
        }
        from = at + end.max(scheme);
    }
    out
}

/// Wrap tool output and underline URLs that open in the browser. Hover strengthens
/// the underline while keeping the default arrow over the text.
pub fn linked<S: TimelineHost>(p: &Pal, body: &str, font: rune::TextStyle, ink: rune::Color) -> El {
    let ranges = urls(body);
    let mut t = text(body.to_owned()).font(font).color(ink).wrap_anywhere();
    if ranges.is_empty() {
        return t;
    }
    let spans: Vec<Span> = ranges.iter().map(|r| Span::new(r.start, r.end).underline(ink.alpha(0.4))).collect();
    t = t.spans(spans);
    for r in &ranges {
        let url = &body[r.clone()];
        t = t.link(Link::new(r.clone(), url).hover(LinkPaint::new().color(p.text).underline(p.text)).help(url));
    }
    t.link_cursor(rune::Cursor::Default).on_link(|s: &mut S, url: &str, tx: &mut Tx| {
        tx.instant();
        s.open_link(url, tx);
    })
}
