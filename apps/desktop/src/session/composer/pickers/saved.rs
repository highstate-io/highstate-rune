//! Persist each session's local agent and model overrides and the last model selected for each
//! agent. Desktop stores selections per workspace; this app uses Desktop's entry format in one
//! global row keyed by session ID, with a write timestamp for each entry.
//!
//! The boot record loads the row at launch. When the row exceeds [`LIMIT`], evict the oldest
//! writes first. Draft tabs use their draft IDs until their sessions start.

use serde_json::{Value, json};

use crate::App;

const GLOBAL: &str = "opencode.global.dat";
const KEY: &str = "rune.model-selection";
/// An entry is about 200 bytes; a boot record's value should stay far under 64 KiB.
const LIMIT: usize = 64;

/// At launch: what each session kept.
pub(crate) fn restore(s: &mut App) {
    let Some(Value::Object(saved)) = crate::storage::json(GLOBAL, KEY) else { return };
    for (session, entry) in &saved {
        s.composer_ext.pickers.restore(session, entry);
    }
}

/// The picks of `scope` changed: its entry is written, or goes when it holds nothing now.
pub(crate) fn save(s: &App, scope: &str) {
    if !s.persists() {
        return;
    }
    let entry = s.composer_ext.pickers.stored(scope);
    let at = *s.now_ms;
    crate::storage::update(GLOBAL, KEY, |saved| {
        let Some(mut entry) = entry else {
            saved.remove(scope);
            return;
        };
        entry["at"] = json!(at);
        saved.insert(scope.to_owned(), entry);
        while saved.len() > LIMIT {
            let Some(oldest) = saved.iter().min_by_key(|(_, e)| e["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
            saved.remove(&oldest);
        }
    });
}

/// Remove the session's saved selections on `session.deleted`.
pub(crate) fn forget(s: &mut App, session: &str) {
    s.composer_ext.pickers.forget_session(session);
    save(s, session);
}
