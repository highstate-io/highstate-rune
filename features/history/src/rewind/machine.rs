//! Thin adapter binding `highstate_runtime::machines::rewind` to [`SavedDraft`].

use super::SavedDraft;

pub use highstate_runtime::machines::rewind::{DOUBT_SECS, TIMEOUT_SECS};

pub type Rollback = highstate_runtime::machines::rewind::Rollback<SavedDraft>;
pub type Operation = highstate_runtime::machines::rewind::Operation<SavedDraft>;
pub type Doubt = highstate_runtime::machines::rewind::Doubt<SavedDraft>;
pub type State = highstate_runtime::machines::rewind::State<SavedDraft>;
pub type SessionRevert = highstate_runtime::machines::rewind::SessionRevert<SavedDraft>;
pub type Event = highstate_runtime::machines::rewind::Event<SavedDraft>;
pub type Effect = highstate_runtime::machines::rewind::Effect<SavedDraft>;
