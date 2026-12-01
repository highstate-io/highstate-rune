//! Thin adapter binding `highstate_runtime::machines::fork` to [`crate::rewind::SavedDraft`].

use crate::rewind::SavedDraft;

pub use highstate_runtime::machines::fork::{Surface, TIMEOUT_SECS};

pub type State = highstate_runtime::machines::fork::State<SavedDraft>;
pub type Fork = highstate_runtime::machines::fork::Fork<SavedDraft>;
pub type Event = highstate_runtime::machines::fork::Event<SavedDraft>;
pub type Effect = highstate_runtime::machines::fork::Effect<SavedDraft>;
