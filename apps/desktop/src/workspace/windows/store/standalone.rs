use std::cell::RefCell;

use serde::{Deserialize, Serialize};

use super::Frame;

#[cfg(not(target_arch = "wasm32"))]
use crate::storage::STANDALONE_PLACEMENT;

#[cfg(not(target_arch = "wasm32"))]
const SETTINGS: &str = "opencode.settings";

thread_local! {
    // All native window creation and placement saves run on the window thread.
    static PLACEMENT: RefCell<Option<Placement>> = const { RefCell::new(None) };
}

#[derive(Deserialize, Serialize)]
struct WindowPlacement {
    id: String,
    frame: Option<Frame>,
}

/// The list, frames, and outcome of the legacy copy are one row. Replacing a
/// provisional profile with the completed import is a single SQLite write.
#[derive(Deserialize, Serialize)]
enum Placement {
    Provisional(Vec<WindowPlacement>),
    Saved(Vec<WindowPlacement>),
}

impl Placement {
    #[cfg(not(target_arch = "wasm32"))]
    fn ids(&self) -> Vec<String> {
        match self {
            Self::Provisional(windows) | Self::Saved(windows) => windows.iter().map(|window| window.id.clone()).collect(),
        }
    }

    fn windows(&mut self) -> &mut Vec<WindowPlacement> {
        match self {
            Self::Provisional(windows) | Self::Saved(windows) => windows,
        }
    }

    fn keep_edits(&mut self) {
        if let Self::Provisional(windows) = self {
            *self = Self::Saved(std::mem::take(windows));
        }
    }
}

fn save(placement: &Placement) {
    if let Ok(value) = serde_json::to_string(placement) {
        crate::storage::set_standalone_placement(value);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn earlier_windows(key: &str) -> Vec<WindowPlacement> {
    let ids = crate::storage::text(SETTINGS, key)
        .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default();
    ids.into_iter().filter(|id| !id.is_empty()).map(|id| {
        WindowPlacement { frame: crate::storage::frame(&id), id }
    }).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::workspace::windows) fn launch_ids() -> Vec<String> {
    let stored = crate::storage::text(SETTINGS, STANDALONE_PLACEMENT)
        .and_then(|value| serde_json::from_str::<Placement>(&value).ok());
    let provisional = match stored {
        Some(Placement::Saved(windows)) if !windows.is_empty() => {
            return adopt(Placement::Saved(windows), false);
        }
        Some(Placement::Provisional(windows)) => windows,
        _ => {
            let saved = earlier_windows("highstate.windowIds");
            if !saved.is_empty() {
                return adopt(Placement::Saved(saved), true);
            }
            earlier_windows("highstate.deferredWindowIds")
        }
    };
    // Older standalone builds could store additions in the provisional row.
    if provisional.len() > 1 {
        return adopt(Placement::Saved(provisional), true);
    }
    let mut placement = match crate::storage::previous_windows() {
        None => Placement::Provisional(provisional),
        Some(frames) if !provisional.is_empty() && frames.iter().all(Option::is_none) => Placement::Saved(provisional),
        Some(frames) => Placement::Saved(frames.into_iter().map(|frame| {
            WindowPlacement { id: super::new_id(), frame }
        }).collect()),
    };
    let windows = placement.windows();
    if windows.is_empty() {
        windows.push(WindowPlacement { id: super::new_id(), frame: None });
    }
    adopt(placement, true)
}

#[cfg(not(target_arch = "wasm32"))]
fn adopt(placement: Placement, changed: bool) -> Vec<String> {
    let ids = placement.ids();
    if changed {
        save(&placement);
    }
    PLACEMENT.set(Some(placement));
    ids
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn frame(id: &str) -> Option<Frame> {
    PLACEMENT.with_borrow_mut(|placement| {
        placement.as_mut()?.windows().iter().find(|window| window.id == id)?.frame
    })
}

pub(super) fn save_ids(ids: &[String]) {
    PLACEMENT.with_borrow_mut(|placement| {
        let Some(placement) = placement else { return };
        let windows = placement.windows();
        if windows.iter().map(|window| &window.id).eq(ids.iter()) {
            return;
        }
        *windows = ids.iter().map(|id| {
            let frame = windows.iter().find(|window| &window.id == id).and_then(|window| window.frame);
            WindowPlacement { id: id.clone(), frame }
        }).collect();
        placement.keep_edits();
        save(placement);
    });
}

pub(super) fn save_frame(id: &str, frame: Frame, previous: Option<Frame>) {
    PLACEMENT.with_borrow_mut(|placement| {
        let Some(placement) = placement else { return };
        if let Some(window) = placement.windows().iter_mut().find(|window| window.id == id)
            && window.frame != Some(frame)
        {
            window.frame = Some(frame);
            // Recording the initial automatic frame does not settle a pending legacy import.
            if previous.is_some_and(|previous| previous != frame) {
                placement.keep_edits();
            }
            save(placement);
        }
    });
}
