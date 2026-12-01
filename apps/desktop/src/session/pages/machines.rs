//! Thin adapter binding `highstate_runtime::machines::pages` to the desktop [`crate::Route`].

pub use highstate_runtime::machines::pages::{
    BRIDGE, Bridge, BridgeEffect, BridgeEvent, HOLD, Histories, History, HistoryEffect, HistoryEvent, Key, LATEST, OpenEvent, Stall,
};

pub type Opening = highstate_runtime::machines::pages::Opening<crate::Route>;
