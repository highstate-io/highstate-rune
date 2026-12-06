//! JSON persistence (`side` and `side.rest`) and the zero-allocation change stamp for `SideState`.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde_json::{Value, json};

use crate::SESSION_PANES;
use crate::state::{SessionSideState, SideState, Visibility};
use crate::tabs::{ClosedSideTab, SessionTabState, close_session_tab};

/// Version 1 retires tabs and closed history from the removed built-in browser.
/// The version follows the session when it moves between the two persisted rows.
const SESSION_SIDE_VERSION: u64 = 1;

impl SessionSideState {
    pub fn to_json(&self) -> Value {
        let closed: Vec<Value> = self.closed.iter().map(ClosedSideTab::to_json).collect();
        json!({
            "version": SESSION_SIDE_VERSION,
            "open": self.visibility.open(),
            "bottomOpen": self.bottom_open,
            "tabState": self.tab_state.to_json(),
            "closed": closed,
            "sessionWidth": self.session_width,
            "splitRatio": self.split_ratio,
            "bottomHeight": self.bottom_height,
        })
    }

    pub fn from_json(v: &Value) -> Self {
        let finite = |key: &str| v[key].as_f64().map(|n| n as f32).filter(|n| n.is_finite());
        let mut state = Self {
            visibility: if v["open"].as_bool().unwrap_or(false) { Visibility::Shown } else { Visibility::Unseen },
            bottom_open: v["bottomOpen"].as_bool().unwrap_or(true),
            tab_state: SessionTabState::from_json(&v["tabState"]),
            closed: v["closed"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(ClosedSideTab::from_json)
                .collect(),
            session_width: finite("sessionWidth"),
            split_ratio: finite("splitRatio"),
            bottom_height: finite("bottomHeight"),
        };
        if v["version"].as_u64().unwrap_or(0) == 0 {
            state.remove_legacy_browser_tabs();
        }
        state
    }

    fn remove_legacy_browser_tabs(&mut self) {
        fn retired(key: &str) -> bool {
            key.starts_with("browser:") || key.starts_with("plugin:browser.")
        }

        // Select the same neighbour as an ordinary close, including in an inactive pane.
        let retired_tabs: Vec<_> = self.tab_state.tabs.all.iter()
            .filter(|key| retired(key))
            .cloned()
            .collect();
        for key in retired_tabs {
            self.tab_state = close_session_tab(&self.tab_state, &key);
        }
        // Old layouts can hold references to tabs that were no longer in the strip.
        let tabs = &mut self.tab_state.tabs;
        tabs.active = tabs.active.take().filter(|key| !retired(key));
        tabs.panes.retain(|key, _| !retired(key));
        tabs.selected.retain(|_, key| !retired(key));
        self.tab_state.preview = self.tab_state.preview.take().filter(|key| !retired(key));
        self.closed.retain(|tab| !retired(&tab.key));
    }
}

impl SideState {
    pub fn stamp_hash(&self, h: &mut impl Hasher) {
        self.shared_open.hash(h);
        self.sessions.len().hash(h);
        let mut combined = 0u64;
        for (k, st) in &self.sessions {
            let mut eh = DefaultHasher::new();
            k.hash(&mut eh);
            st.visibility.open().hash(&mut eh);
            st.bottom_open.hash(&mut eh);
            let tabs = &st.tab_state.tabs;
            tabs.active.hash(&mut eh);
            tabs.all.hash(&mut eh);
            for key in &tabs.all {
                tabs.panes.get(key).hash(&mut eh);
            }
            for pane in SESSION_PANES {
                tabs.selected.get(&pane).hash(&mut eh);
            }
            st.tab_state.preview.hash(&mut eh);
            st.closed.hash(&mut eh);
            st.session_width.map(f32::to_bits).hash(&mut eh);
            st.split_ratio.map(f32::to_bits).hash(&mut eh);
            st.bottom_height.map(f32::to_bits).hash(&mut eh);
            combined ^= eh.finish();
        }
        combined.hash(h);
    }

    pub fn to_json(&self) -> Value {
        self.to_json_where(|_| true)
    }

    /// The sessions `keep` names, as [`SideState::to_json`] keeps them.
    pub fn to_json_where(&self, keep: impl Fn(&str) -> bool) -> Value {
        let sessions: serde_json::Map<String, Value> = self
            .sessions
            .iter()
            .filter(|(k, _)| keep(k))
            .map(|(k, v)| (k.clone(), v.to_json()))
            .collect();
        match self.shared_open {
            Some(open) => json!({ "sessions": sessions, "sharedOpen": open }),
            None => json!({ "sessions": sessions }),
        }
    }

    /// Takes the sessions `v` holds that aren't here yet (the window's `side.rest`, read after
    /// the first frame): what the first frame drew stays as it is.
    pub fn restore_rest(&mut self, v: &Value) {
        if self.shared_open.is_none() {
            self.shared_open = v["sharedOpen"].as_bool();
        }
        for (k, val) in v["sessions"].as_object().into_iter().flatten() {
            self.sessions.entry(k.clone()).or_insert_with(|| SessionSideState::from_json(val));
        }
    }

    pub fn restore_json(&mut self, v: &Value) {
        self.shared_open = v["sharedOpen"].as_bool();
        if let Some(obj) = v["sessions"].as_object() {
            let map: HashMap<String, SessionSideState> = obj
                .iter()
                .map(|(k, val)| (k.clone(), SessionSideState::from_json(val)))
                .collect();
            self.sessions = map;
        }
    }
}
