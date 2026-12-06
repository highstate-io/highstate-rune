//! What a tool call keeps in its `metadata` besides the server's own: its error message, when it
//! began running, its text result, and whether it came from the composer. These fields survive
//! the server's later metadata updates.

use serde_json::{Map, Value};

use super::ToolStatus;

/// Where a failed tool call's error message is kept in its `metadata`.
const TOOL_ERROR: MetadataKey = MetadataKey("highstate-kit.error", "opencode-kit.error", Value::is_string);

/// Where a tool call's start, in Unix milliseconds, is kept in its `metadata`.
const TOOL_RAN: MetadataKey = MetadataKey("highstate-kit.ran", "opencode-kit.ran", Value::is_i64);

/// Where a finished tool call's text result is kept in its `metadata`.
const TOOL_OUTPUT: MetadataKey = MetadataKey("highstate-kit.output", "opencode-kit.output", Value::is_string);

/// A failed tool call's error message, from its `metadata`.
pub fn tool_error(metadata: &Value) -> Option<&str> {
    TOOL_ERROR.read(metadata).and_then(Value::as_str)
}

/// The `metadata` of a call that failed with `message`, for a failed call made up to show an
/// error card.
pub fn tool_error_metadata(message: &str) -> Value {
    let mut metadata = Value::Null;
    TOOL_ERROR.write(&mut metadata, message.into());
    metadata
}

/// Keeps `error`'s message (an `{ message }` object or a string) in `metadata`.
pub(super) fn keep_tool_error(metadata: &mut Value, error: &Value) {
    let Some(message) = error["message"].as_str().or(error.as_str()) else { return };
    TOOL_ERROR.write(metadata, message.into());
}

/// When a tool call began running (`time.ran`, else `time.created`), once a read has said.
pub fn tool_ran(metadata: &Value) -> Option<i64> {
    TOOL_RAN.read(metadata).and_then(Value::as_i64)
}

pub(super) fn keep_tool_ran(metadata: &mut Value, time: &Value) {
    let Some(ran) = time["ran"].as_i64().or(time["created"].as_i64()) else { return };
    TOOL_RAN.write(metadata, ran.into());
}

/// A tool call's text result: what a running call has streamed so far (`metadata.output`), or
/// the text items of what a finished one returned, else what it streamed before it ended.
pub fn tool_output<'a>(status: &ToolStatus, metadata: &'a Value) -> Option<&'a str> {
    match status {
        ToolStatus::Running => metadata["output"].as_str(),
        _ => TOOL_OUTPUT.read(metadata).and_then(Value::as_str).or_else(|| metadata["output"].as_str()),
    }
}

/// Keeps the text items of a tool result's `content` in `metadata`, dropping any duplicate
/// streamed `metadata["output"]` now superseded by the finished result (`tool_output` reads
/// `TOOL_OUTPUT` first for completed calls).
pub(super) fn keep_tool_output(metadata: &mut Value, content: &Value) {
    let texts: Vec<&str> = content.as_array().into_iter().flatten().filter(|c| c["type"] == "text").filter_map(|c| c["text"].as_str()).collect();
    if texts.is_empty() {
        return;
    }
    TOOL_OUTPUT.write(metadata, texts.join("\n").into());
    if let Some(map) = metadata.as_object_mut() {
        map.remove("output");
    }
}

/// Where a composer shell command's call is marked in its `metadata` (see [`shell_message`]).
const SHELL_MESSAGE: MetadataKey = MetadataKey("highstate-kit.shellMessage", "opencode-kit.shellMessage", Value::is_boolean);

/// Returns whether the shell command was launched from the composer. For these calls, Highstate
/// uses the `status` and `exit` metadata to show an error card beneath a failed command.
pub fn shell_message(metadata: &Value) -> bool {
    SHELL_MESSAGE.read(metadata).and_then(Value::as_bool).unwrap_or(false)
}

/// Represents a `shell` message (`SessionMessageShell`) as a step with one `shell` call.
/// The call runs until the command ends, with its output and outcome in the call's `metadata`.
pub(super) fn shell_step(id: &str, m: &Value) -> super::Assistant {
    let status = m["status"].as_str().unwrap_or("running");
    let mut metadata = serde_json::json!({
        "shellID": m["shellID"],
        "status": status,
        "exit": m["exit"],
        "truncated": m["output"]["truncated"],
        "output": m["output"]["output"].as_str().unwrap_or(""),
    });
    SHELL_MESSAGE.write(&mut metadata, true.into());
    // `currentToolFailed` reads a timed-out shell from `timeout`.
    if status == "timeout" {
        metadata["timeout"] = true.into();
    }
    let input = serde_json::json!({ "command": m["command"].as_str().unwrap_or("") });
    super::Assistant {
        id: id.to_owned(),
        completed: m["time"]["completed"].as_i64(),
        created: m["time"]["created"].as_i64().unwrap_or(0),
        parts: vec![super::Part::Tool {
            id: id.to_owned(),
            name: "shell".into(),
            status: if status == "running" { ToolStatus::Running } else { ToolStatus::Completed },
            title: super::tool_title("shell", &input),
            input,
            files: Vec::new(),
            metadata,
        }],
        ..Default::default()
    }
}

/// Swaps in the server's newer `metadata`, keeping what this crate keeps there: when the call
/// began running, its result and error, and whether it came from the composer. Restored
/// calls can still carry the old keys when their first event arrives.
pub(super) fn replace_tool_metadata(metadata: &mut Value, new: &Value) {
    let previous = std::mem::replace(metadata, new.clone());
    for key in [TOOL_RAN, TOOL_OUTPUT, TOOL_ERROR, SHELL_MESSAGE] {
        let value = key.read(&previous).or_else(|| key.read(metadata)).cloned();
        if let Some(value) = value {
            key.write(metadata, value);
        }
    }
}

/// The current write key and its alias in previews saved before the fork's rename.
struct MetadataKey(&'static str, &'static str, fn(&Value) -> bool);

impl MetadataKey {
    /// Prefer the current field, but still read legacy previews and mixed metadata.
    fn read<'a>(&self, metadata: &'a Value) -> Option<&'a Value> {
        let Self(current, legacy, usable) = *self;
        metadata.get(current).filter(|value| usable(value))
            .or_else(|| metadata.get(legacy).filter(|value| usable(value)))
    }

    fn write(&self, metadata: &mut Value, value: Value) {
        let Self(current, legacy, _) = *self;
        if let Some(map) = metadata.as_object_mut() {
            map.remove(legacy);
            map.insert(current.into(), value);
        } else {
            *metadata = Value::Object(Map::from_iter([(current.into(), value)]));
        }
    }
}
