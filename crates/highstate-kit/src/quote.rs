//! Desktop prompt comments (`PromptComment` in `composer/comment-note.ts`). Conversation
//! quotes and file comments appear in both the prompt text and `metadata.comments`. A file
//! comment also includes the referenced lines as a file attachment.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::Value;

/// A prompt comment: a conversation quote, a file line comment, or a note.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum PromptComment {
    Quote(Quote),
    File(FileComment),
    Note(NoteComment),
}

impl From<Quote> for PromptComment {
    fn from(q: Quote) -> Self {
        PromptComment::Quote(q)
    }
}

impl From<FileComment> for PromptComment {
    fn from(f: FileComment) -> Self {
        PromptComment::File(f)
    }
}

impl From<NoteComment> for PromptComment {
    fn from(n: NoteComment) -> Self {
        PromptComment::Note(n)
    }
}

impl PromptComment {
    /// What the model reads (`formatQuoteComment`, `formatCommentNote`, `formatNoteComment`).
    pub fn prompt_text(&self) -> String {
        match self {
            PromptComment::Quote(q) => q.prompt_text(),
            PromptComment::File(f) => f.prompt_text(),
            PromptComment::Note(n) => n.prompt_text(),
        }
    }

    /// The trimmed comment, when there's one.
    pub fn comment(&self) -> Option<&str> {
        match self {
            PromptComment::Quote(q) => q.comment(),
            PromptComment::File(f) => Some(f.comment.trim()).filter(|c| !c.is_empty()),
            PromptComment::Note(n) => Some(n.comment.trim()).filter(|c| !c.is_empty()),
        }
    }

    pub fn json(&self) -> Value {
        match self {
            PromptComment::Quote(q) => q.json(),
            PromptComment::File(f) => f.json(),
            PromptComment::Note(n) => n.json(),
        }
    }

    /// A `metadata.comments` entry (`decodePromptComment`): a note, quote, or file comment.
    pub fn parse(v: &Value) -> Option<PromptComment> {
        NoteComment::parse(v)
            .map(PromptComment::Note)
            .or_else(|| Quote::parse(v).map(PromptComment::Quote))
            .or_else(|| FileComment::parse(v).map(PromptComment::File))
    }

    pub fn quote(&self) -> Option<&Quote> {
        match self {
            PromptComment::Quote(q) => Some(q),
            PromptComment::File(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn quote_mut(&mut self) -> Option<&mut Quote> {
        match self {
            PromptComment::Quote(q) => Some(q),
            PromptComment::File(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn file(&self) -> Option<&FileComment> {
        match self {
            PromptComment::File(f) => Some(f),
            PromptComment::Quote(_) | PromptComment::Note(_) => None,
        }
    }

    pub fn note(&self) -> Option<&NoteComment> {
        match self {
            PromptComment::Note(n) => Some(n),
            PromptComment::Quote(_) | PromptComment::File(_) => None,
        }
    }
}

/// A plugin note about a page or one of its elements. A live reference can supply a more specific
/// subject while the note is in memory.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NoteComment {
    pub origin: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub subject: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    /// Live subject carrying an in-process browser `@eN` ref; never serialized to wire metadata.
    #[serde(skip)]
    pub live_subject: Option<String>,
    /// Live href (`<tabId>#<ref>`) for revealing/highlighting while live; never serialized.
    #[serde(skip)]
    pub live_href: Option<String>,
}

impl NoteComment {
    /// `formatNoteComment`.
    pub fn prompt_text(&self) -> String {
        let subject = self.live_subject.as_deref().unwrap_or(&self.subject);
        let trimmed = self.comment.trim();
        if trimmed.is_empty() {
            format!("The user referenced {subject}.")
        } else {
            format!("The user made the following comment regarding {subject}: {trimmed}")
        }
    }

    /// Durable `metadata.comments` entry (omits process-local `live_*` fields).
    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({
            "type": "note",
            "origin": self.origin,
            "label": self.label,
            "subject": self.subject,
            "comment": self.comment.trim(),
        });
        if let Some(t) = &self.title {
            v["title"] = t.clone().into();
        }
        if let Some(s) = &self.subtitle {
            v["subtitle"] = s.clone().into();
        }
        if let Some(i) = &self.icon {
            v["icon"] = i.clone().into();
        }
        if let Some(h) = &self.href {
            v["href"] = h.clone().into();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<NoteComment> {
        if v["type"] != "note" {
            return None;
        }
        Some(NoteComment {
            origin: v["origin"].as_str()?.to_owned(),
            label: v["label"].as_str()?.to_owned(),
            title: v["title"].as_str().map(str::to_owned),
            subtitle: v["subtitle"].as_str().map(str::to_owned),
            icon: v["icon"].as_str().map(str::to_owned),
            subject: v["subject"].as_str()?.to_owned(),
            comment: v["comment"].as_str().unwrap_or_default().to_owned(),
            href: v["href"].as_str().map(str::to_owned),
            live_subject: None,
            live_href: None,
        })
    }
}

/// Which view a file comment was written in (`commentOrigin`), whose plugin reveals it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentOrigin {
    Review,
    File,
}

/// A comment on a workspace path, with an optional 1-based line range and a preview of the
/// first two selected lines. The composer uses `id` to open the original line comment; the
/// request omits it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FileComment {
    pub path: String,
    pub lines: Option<(u32, u32)>,
    pub comment: String,
    pub preview: Option<String>,
    pub origin: Option<CommentOrigin>,
    #[serde(default)]
    pub id: Option<String>,
}

impl FileComment {
    /// `formatCommentNote`: the lines in order, or "this file".
    pub fn prompt_text(&self) -> String {
        let range = match self.lines.map(|(a, b)| (a.min(b), a.max(b))) {
            None => "this file".to_owned(),
            Some((a, b)) if a == b => format!("line {a}"),
            Some((a, b)) => format!("lines {a} through {b}"),
        };
        format!("The user made the following comment regarding {range} of {}: {}", self.path, self.comment.trim())
    }

    /// Builds the file comment's `metadata.comments` entry. File comments omit the `type` field.
    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({ "path": self.path });
        if let Some((a, b)) = self.lines {
            v["selection"] = serde_json::json!({ "startLine": a, "endLine": b, "startChar": 0, "endChar": 0 });
        }
        v["comment"] = self.comment.trim().into();
        if let Some(p) = &self.preview {
            v["preview"] = p.clone().into();
        }
        if let Some(o) = self.origin {
            v["origin"] = (if o == CommentOrigin::Review { "review" } else { "file" }).into();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<FileComment> {
        if !v["type"].is_null() && v["type"] != "file" {
            return None;
        }
        let path = v["path"].as_str()?.to_owned();
        let comment = v["comment"].as_str()?.to_owned();
        let line = |k: &str| v["selection"][k].as_u64().and_then(|n| u32::try_from(n).ok());
        let lines = line("startLine").zip(line("endLine"));
        let origin = match v["origin"].as_str() {
            Some("review") => Some(CommentOrigin::Review),
            Some("file") => Some(CommentOrigin::File),
            _ => None,
        };
        Some(FileComment { path, lines, comment, preview: v["preview"].as_str().map(str::to_owned), origin, id: None })
    }

    /// The card's `:3` or `:3-5` (`CommentCard`).
    pub fn lines_label(&self) -> String {
        match self.lines {
            None => String::new(),
            Some((a, b)) if a == b => format!(":{a}"),
            Some((a, b)) => format!(":{a}-{b}"),
        }
    }
}

/// Quoted text and the user's optional comment on it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Quote {
    pub text: String,
    pub comment: Option<String>,
    /// Source metadata (`label`, `icon`, `subject`), preserved as received. Conversation quotes have no source metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
}

impl Quote {
    /// Formats the quote for the model. An external subject appears above the blockquote,
    /// and the user's comment follows it. Every quoted line, including blank lines, gets a
    /// `>` prefix to keep it distinct from the comment.
    pub fn prompt_text(&self) -> String {
        let from = self.subject().map(|s| format!("From {s}:"));
        let lines = self.text.split('\n').map(|l| if l.is_empty() { ">".to_owned() } else { format!("> {l}") });
        let comment = self.comment().into_iter().flat_map(|c| [String::new(), c.to_owned()]);
        from.into_iter().chain(lines).chain(comment).collect::<Vec<_>>().join("\n")
    }

    /// What prompts sent before opencode#66247 carry for it: read, to find the user's own
    /// words in such a message, never sent.
    pub fn legacy_prompt_text(&self) -> String {
        let lines: Vec<String> = self.text.split('\n').map(|l| format!("> {l}")).collect();
        let quote = format!("The user quoted the following from {}:\n{}", self.subject().unwrap_or("earlier in the conversation"), lines.join("\n"));
        match self.comment() {
            Some(c) => format!("{quote}\n\nThe user made the following comment regarding this quote: {c}"),
            None => quote,
        }
    }

    /// The source's name as the model reads it (`source.subject`).
    fn subject(&self) -> Option<&str> {
        self.source.as_ref()?["subject"].as_str()
    }

    /// The source's name on the card while the quote has no comment (`source.label`).
    pub fn source_label(&self) -> Option<&str> {
        self.source.as_ref()?["label"].as_str()
    }

    /// Returns the icon name used on the quote's source card.
    pub fn source_icon(&self) -> Option<&str> {
        self.source.as_ref()?["icon"].as_str()
    }

    /// The trimmed comment, when there's one to send.
    pub fn comment(&self) -> Option<&str> {
        self.comment.as_deref().map(str::trim).filter(|c| !c.is_empty())
    }

    /// Its `metadata.comments` entry: the comment travels only when the user wrote one.
    pub fn json(&self) -> Value {
        let mut v = serde_json::json!({ "type": "quote", "text": self.text });
        if let Some(c) = self.comment() {
            v["comment"] = c.into();
        }
        if let Some(source) = &self.source {
            v["source"] = source.clone();
        }
        v
    }

    pub fn parse(v: &Value) -> Option<Quote> {
        if v["type"] != "quote" {
            return None;
        }
        let text = v["text"].as_str()?.to_owned();
        Some(Quote { text, comment: v["comment"].as_str().map(str::to_owned), source: v["source"].is_object().then(|| v["source"].clone()) })
    }
}

/// Builds the source metadata shared by the draft and sent quote. The card uses `label` and
/// `icon`; the model sees `subject` in the untranslated `From <subject>:` line.
pub fn source(label: &str, icon: &str, subject: &str) -> Value {
    serde_json::json!({ "label": label, "icon": icon, "subject": subject })
}

/// Builds the text sent to the model. Each quote leads in its own paragraph. The body contains the
/// user's words and any `Attached file:` lines from [`crate::prompt::path_lines`]; notes and file
/// comments follow on separate lines.
pub fn model_text(body: &str, comments: &[PromptComment]) -> String {
    let quotes = comments.iter().filter(|c| c.quote().is_some()).map(PromptComment::prompt_text);
    let rest = comments.iter().filter(|c| c.quote().is_none()).map(PromptComment::prompt_text);
    let body = std::iter::once(body.to_owned()).filter(|b| !b.is_empty()).chain(rest).collect::<Vec<_>>().join("\n");
    quotes.chain(std::iter::once(body)).filter(|block| !block.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Extracts the user's own words by removing the formatted comments and attachment lines
/// (`refs`). Returns `None` if the expected format does not match. With `legacy`, reads
/// the layout used before opencode#66247, where quotes followed the body alongside other
/// comments.
pub fn typed_text<'a>(text: &'a str, refs: &[String], comments: &[PromptComment], legacy: bool) -> Option<&'a str> {
    let strip_tail = |text: &'a str, tail: Vec<String>| {
        let tail = tail.join("\n");
        if tail.is_empty() {
            return Some(text);
        }
        text.strip_suffix(tail.as_str()).map(|head| head.strip_suffix('\n').unwrap_or(head))
    };
    if legacy {
        let said = |c: &PromptComment| c.quote().map_or_else(|| c.prompt_text(), Quote::legacy_prompt_text);
        return strip_tail(text, refs.iter().cloned().chain(comments.iter().map(said)).collect());
    }
    let lead = comments.iter().filter(|c| c.quote().is_some()).map(PromptComment::prompt_text).collect::<Vec<_>>().join("\n\n");
    let body = match text.strip_prefix(lead.as_str())? {
        rest if lead.is_empty() || rest.is_empty() => rest,
        rest => rest.strip_prefix("\n\n")?,
    };
    strip_tail(body, refs.iter().cloned().chain(comments.iter().filter(|c| c.quote().is_none()).map(PromptComment::prompt_text)).collect())
}

/// Extracts `@`-mentioned paths as written, excluding session mentions and trailing
/// punctuation. A mention starts at the beginning of the comment, after whitespace, or after
/// an opening bracket or quote, and extends to the next whitespace or the end of the comment.
pub fn comment_mentions(comment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut at = 0;
    while let Some(c) = comment[at..].chars().next() {
        let next = at + c.len_utf8();
        let word = (c == '@' && prev.is_none_or(|p| p.is_whitespace() || "([{\"'".contains(p))).then(|| {
            let rest = &comment[next..];
            &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())]
        });
        let Some(word) = word.filter(|w| !w.is_empty()) else {
            prev = Some(c);
            at = next;
            continue;
        };
        let path = word.trim_end_matches(['.', ',', '!', '?', ';', ':', ')', '}', ']', '"', '\'']);
        if !path.is_empty() && !session_mention(path) {
            out.push(path.to_owned());
        }
        prev = word.chars().next_back();
        at = next + word.len();
    }
    out
}

/// What `parseSessionMention` takes `@<path>` for: `session:` and a whole generated session id.
fn session_mention(path: &str) -> bool {
    path.strip_prefix("session:ses_").is_some_and(|id| id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Collects path mentions in the order they appear across the comments.
pub fn mentions(comments: &[PromptComment]) -> Vec<String> {
    comments.iter().filter_map(PromptComment::comment).flat_map(comment_mentions).collect()
}

/// Reads the display text and recognized comments from user-message metadata. Returns `None`
/// unless both a `displayText` string and a `comments` array are present.
pub fn parse_metadata(metadata: &Value) -> Option<(String, Vec<PromptComment>)> {
    let display = metadata["displayText"].as_str()?;
    let comments = metadata["comments"].as_array()?;
    Some((display.to_owned(), comments.iter().filter_map(PromptComment::parse).collect()))
}

/// User messages' comments, by message id, kept beside `Message::User` like its files.
fn store() -> &'static Mutex<HashMap<String, Arc<[PromptComment]>>> {
    static STORE: OnceLock<Mutex<HashMap<String, Arc<[PromptComment]>>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

/// Keeps only the user messages `keep` says are still held (`model::retain_user_messages`).
pub(crate) fn retain_user_comments(keep: &dyn Fn(&str) -> bool) {
    store().lock().unwrap_or_else(PoisonError::into_inner).retain(|id, _| keep(id));
}

/// The comments on user message `id` (empty when it has none).
pub fn user_comments(id: &str) -> Arc<[PromptComment]> {
    store().lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned().unwrap_or_else(|| Arc::from([]))
}

/// Records the comments on user message `id`, as a local echo of a sent prompt has them.
pub fn set_user_comments(id: &str, comments: Vec<PromptComment>) {
    let mut store = store().lock().unwrap_or_else(PoisonError::into_inner);
    if store.get(id).map_or(comments.is_empty(), |old| old.as_ref() == comments.as_slice()) { return; }
    crate::model::extras_changed();
    if comments.is_empty() {
        store.remove(id);
    } else {
        store.insert(id.to_owned(), comments.into());
    }
}

