//! Session visibility and notification preferences for the Recent sidebar. Hiding removes a
//! session from Recent; muting suppresses notifications and the unread dot.
//!
//! Windows share these preferences with Desktop through `session.preferences` in
//! `opencode.global.dat`. Its `hidden` and `muted` lists contain NUL-separated server and session
//! ID pairs. Deleting a session removes its entries.

use std::cell::RefCell;

use highstate_kit::servers::ServerKey;
use serde_json::{Value, json};

use crate::host::SessionMenuHost;

pub const NAMESPACE: &str = "opencode.global.dat";
pub const KEY: &str = "session.preferences";

const SEP: char = '\u{0}';

/// Builds a session preference key by joining the server and session ID with a NUL.
pub fn session_key(server: &str, id: &str) -> String {
    format!("{server}{SEP}{id}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hidden,
    Muted,
}

#[derive(Default)]
struct Prefs {
    hidden: Vec<String>,
    muted: Vec<String>,
}

impl Prefs {
    fn from_json(v: &Value) -> Prefs {
        let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        Prefs { hidden: list("hidden"), muted: list("muted") }
    }

    fn to_json(&self) -> Value {
        json!({ "hidden": self.hidden, "muted": self.muted })
    }

    fn list(&mut self, kind: Kind) -> &mut Vec<String> {
        match kind {
            Kind::Hidden => &mut self.hidden,
            Kind::Muted => &mut self.muted,
        }
    }
}

/// Until stored preferences load, reads return false and writes have no effect.
#[derive(Default)]
enum State {
    #[default]
    Waiting,
    Ready { prefs: Prefs, generation: u64 },
}

enum Event<'a> {
    Hydrate(Prefs),
    Set(Kind, &'a str, bool),
}

impl State {
    /// The value to store when it changed.
    fn step(&mut self, event: Event<'_>) -> Option<Value> {
        match (self, event) {
            (state @ Self::Waiting, Event::Hydrate(prefs)) => *state = Self::Ready { prefs, generation: 1 },
            (Self::Ready { prefs, generation }, Event::Set(kind, k, on)) => {
                let list = prefs.list(kind);
                if list.iter().any(|x| x == k) == on {
                    return None;
                }
                if on {
                    list.push(k.to_owned());
                } else {
                    list.retain(|x| x != k);
                }
                *generation += 1;
                return Some(prefs.to_json());
            }
            _ => {}
        }
        None
    }

    fn has(&self, kind: Kind, k: &str) -> bool {
        match self {
            Self::Ready { prefs, .. } => match kind {
                Kind::Hidden => prefs.hidden.iter().any(|x| x == k),
                Kind::Muted => prefs.muted.iter().any(|x| x == k),
            },
            Self::Waiting => false,
        }
    }
}

thread_local! {
    static PREFS: RefCell<State> = const { RefCell::new(State::Waiting) };
}

/// Reads the stored set once storage is up; `true` when this window has a change to draw.
pub fn poll(host: &mut dyn SessionMenuHost) -> bool {
    if !host.boot_ready() && !host.is_headless() {
        return false;
    }
    let next = PREFS.with_borrow_mut(|state| {
        if matches!(state, State::Waiting) && host.storage_ready() {
            let prefs = host.storage_read_json(NAMESPACE, KEY).map(|v| Prefs::from_json(&v)).unwrap_or_default();
            state.step(Event::Hydrate(prefs));
        }
        match state {
            State::Ready { generation, .. } => Some(*generation),
            State::Waiting => None,
        }
    });
    let Some(generation) = next else {
        return false;
    };
    if host.menus().preferences_generation == generation {
        return false;
    }
    host.menus_mut().preferences_generation = generation;
    true
}

pub fn hidden(server: &ServerKey, id: &str) -> bool {
    PREFS.with_borrow(|state| state.has(Kind::Hidden, &session_key(server.as_str(), id)))
}

pub fn muted(server: &ServerKey, id: &str) -> bool {
    PREFS.with_borrow(|state| state.has(Kind::Muted, &session_key(server.as_str(), id)))
}

/// A fixture can start before persistent storage is hydrated. Seed its in-memory
/// preference through the normal transitions, without writing to the user's store.
pub fn scene_muted(server: &ServerKey, id: &str) {
    PREFS.with_borrow_mut(|state| {
        state.step(Event::Hydrate(Prefs::default()));
        state.step(Event::Set(Kind::Muted, &session_key(server.as_str(), id), true));
    });
}

/// Notifications skip a session if either the session or its root is muted.
pub fn silenced(host: &dyn SessionMenuHost, server: &ServerKey, id: &str) -> bool {
    muted(server, id) || muted(server, host.root_of(id))
}

pub fn update(host: &mut dyn SessionMenuHost, kind: Kind, server: &ServerKey, id: &str, on: bool) {
    let k = session_key(server.as_str(), id);
    if let Some(value) = PREFS.with_borrow_mut(|state| state.step(Event::Set(kind, &k, on))) {
        host.storage_write_json(NAMESPACE, KEY, &value);
        poll(host);
        host.touch_peers();
    }
}

/// A deleted session's preferences go (`forget`).
pub fn forget(host: &mut dyn SessionMenuHost, server: &ServerKey, id: &str) {
    update(host, Kind::Hidden, server, id, false);
    update(host, Kind::Muted, server, id, false);
}
