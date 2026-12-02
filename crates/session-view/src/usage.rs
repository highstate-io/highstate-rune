//! Finds the message whose token usage represents the session's current context usage. The
//! Context plugin reads it through the plugin host for the header ring and Context tab. Session
//! cost comes from the server via `App::session_cost`.

use highstate_kit::model::{Assistant, CompactionStatus, Message, Tokens, Transcript};

/// Returns the last held assistant step with token usage after the last finished compaction and
/// before `boundary`. A supplied boundary must also be held, or the lookup returns `None`.
pub fn last_with_usage<'a>(t: &'a Transcript, boundary: Option<&str>, held: impl Fn(&str) -> bool) -> Option<(&'a Assistant, &'a Tokens)> {
    at(t, last_with_usage_at(t, boundary, held)?)
}

/// The step [`last_with_usage`] finds, by its place in `t`'s messages.
pub fn at(t: &Transcript, i: usize) -> Option<(&Assistant, &Tokens)> {
    match t.messages.get(i)? {
        Message::Assistant(a) => a.tokens.as_ref().map(|tokens| (a, tokens)),
        _ => None,
    }
}

/// [`last_with_usage`]'s place in `t`'s messages.
pub fn last_with_usage_at(t: &Transcript, boundary: Option<&str>, held: impl Fn(&str) -> bool) -> Option<usize> {
    let end = match boundary {
        Some(b) => t.messages.iter().position(|m| m.id() == b && held(b))?,
        None => t.messages.len(),
    };
    // One pass back from the end: the first step with usage, unless a finished compaction comes
    // first. A long session's newest steps carry usage, so it reads a few messages.
    for (i, m) in t.messages[..end].iter().enumerate().rev() {
        match m {
            Message::Compaction(c) if c.status == CompactionStatus::Completed && held(&c.id) => return None,
            // A step without usage is passed over before asking whether it's held: the host's
            // answer costs a lookup, and a long session's steps mostly carry none.
            Message::Assistant(a) if a.tokens.is_some() && held(&a.id) => return Some(i),
            _ => {}
        }
    }
    None
}
