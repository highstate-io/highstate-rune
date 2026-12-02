//! Select sessions eligible for background browser attachment, and decide when to reclaim
//! an attachment previously taken by another window.

use std::collections::BTreeMap;

use highstate_kit::browser_rpc::{AttachEffect, AttachEvent, AttachMachine, AttachState, BlockReason};
use highstate_kit::model::BrowserGrant;
use highstate_kit::servers::ServerKey;
use rune::time::Instant;

use super::{BROWSER_RPC, BrowserRpcState, apply_batch_effects, session_directory};
use crate::App;

type Key = (ServerKey, String);

/// Keep previously routed subagents attached while their root session's tab is open.
pub(super) fn keep_subagents(app: &App, active_server: &ServerKey, open_dirs: &mut BTreeMap<Key, String>) {
    let kept: Vec<Key> = app.kernel.slots.get(&BROWSER_RPC).routed_sessions.iter().filter(|k| k.0 == *active_server && !open_dirs.contains_key(*k)).cloned().collect();
    for key in kept {
        let root = app.panel_root(&key.1);
        if root != key.1 && open_dirs.contains_key(&(active_server.clone(), root.to_owned())) && let Some(dir) = Some(session_directory(app, &key.1, "")).filter(|d| !d.is_empty()) {
            open_dirs.insert(key, dir);
        }
    }
}

/// Attach running sessions even before anyone visits their tab so resumed or automated work has
/// browser tools. Require a known free grant: listing a session must not take its pane from
/// another window.
pub(super) fn unopened(app: &App, open_dirs: &BTreeMap<Key, String>) -> Vec<Key> {
    open_dirs
        .keys()
        .filter(|k| app.running.contains(&k.1) && app.session(&k.1).is_some_and(|info| info.browser == BrowserGrant::Free))
        .cloned()
        .collect()
}

/// The sessions another window took and has let go since: the server revoked the grant that window's
/// attachment held, as when it closed.
pub(super) fn released(app: &App) -> Vec<Key> {
    app.kernel
        .slots
        .get(&BROWSER_RPC)
        .sessions
        .iter()
        .filter(|(_, att)| matches!(att.attach.state, AttachState::Blocked { reason: BlockReason::Replaced }))
        .filter(|(k, _)| app.session(&k.1).is_some_and(|info| info.browser == BrowserGrant::Free))
        .map(|(k, _)| k.clone())
        .collect()
}

/// What an open session's attachment does at this poll: it attaches when it has not, and one
/// another window took comes back when the person came to it here (`came`) or that window let
/// it go (`released`): never on focus, a press, a key or an agent's action, which would fail
/// the commands an agent has in flight in the window that holds it.
pub(super) fn wake(attach: &mut AttachMachine, came: bool, released: bool, now: Instant) -> Vec<AttachEffect> {
    let mut effects = attach.step(AttachEvent::EnsureAttached, now);
    if came {
        effects.extend(attach.step(AttachEvent::Take, now));
    }
    if released {
        effects.extend(attach.step(AttachEvent::Released, now));
    }
    effects
}

/// The newly routed session, if any.
pub(super) fn came_on_screen(st: &mut BrowserRpcState, routed_now: Option<&Key>) -> Option<Key> {
    if st.on_screen.as_ref() == routed_now {
        return None;
    }
    st.on_screen = routed_now.cloned();
    st.on_screen.clone()
}

/// Reclaim the session's browser when the user sends a prompt or opens its browser in this
/// window. Focus changes, ordinary input, and agent actions do not trigger a takeover.
pub fn person_came(app: &mut App, session_id: &str) {
    let now = Instant::now();
    let st = app.kernel.slots.get_mut(&BROWSER_RPC);
    let Some((key, att)) = st.sessions.iter_mut().find(|(k, _)| k.1 == session_id) else { return };
    let effects = att.attach.step(AttachEvent::Take, now);
    if !effects.is_empty() {
        let batch = vec![(key.clone(), effects)];
        apply_batch_effects(app, batch, None);
    }
}
