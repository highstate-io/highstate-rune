use std::cell::RefCell;

use serde::{Deserialize, Serialize};

use super::Frame;

#[cfg(not(target_arch = "wasm32"))]
use crate::storage::STANDALONE_PLACEMENT;

#[cfg(not(target_arch = "wasm32"))]
const SETTINGS: &str = "opencode.settings";

thread_local! {
    static PLACEMENT: RefCell<Placement> = const { RefCell::new(Placement::Loading) };
}

#[derive(Clone, Copy, Default)]
enum Observation {
    #[default]
    Initial,
    Observed,
}

#[derive(Clone, Deserialize, Serialize)]
struct WindowPlacement {
    id: String,
    frame: Option<Frame>,
    #[serde(skip)]
    observation: Observation,
}

impl WindowPlacement {
    fn new(id: String, frame: Option<Frame>) -> Self {
        Self { id, frame, observation: Observation::Initial }
    }
}

/// The list, frames, and outcome of the legacy copy are one row. The first
/// observation of each window is a baseline; only later edits settle a fallback.
#[derive(Deserialize, Serialize)]
enum Placement {
    #[serde(skip)]
    Loading,
    Provisional(Vec<WindowPlacement>),
    Saved(Vec<WindowPlacement>),
}

enum Event<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    Loaded(Placement),
    #[cfg(not(target_arch = "wasm32"))]
    Migrated(Vec<WindowPlacement>),
    #[cfg(not(target_arch = "wasm32"))]
    LegacyRead {
        provisional: Vec<WindowPlacement>,
        recovered: Option<Vec<WindowPlacement>>,
        first: WindowPlacement,
    },
    WindowList(&'a [String]),
    Frame { id: &'a str, frame: Frame },
}

impl Placement {
    #[cfg(not(target_arch = "wasm32"))]
    fn windows(&self) -> &[WindowPlacement] {
        match self {
            Self::Loading => &[],
            Self::Provisional(windows) | Self::Saved(windows) => windows,
        }
    }

    fn windows_mut(&mut self) -> Option<&mut Vec<WindowPlacement>> {
        match self {
            Self::Loading => None,
            Self::Provisional(windows) | Self::Saved(windows) => Some(windows),
        }
    }

    fn keep_edits(&mut self) {
        if let Self::Provisional(windows) = self {
            *self = Self::Saved(std::mem::take(windows));
        }
    }

    /// The new durable snapshot, if this transition needs a write.
    fn step(&mut self, event: Event<'_>) -> Option<&Self> {
        match event {
            #[cfg(not(target_arch = "wasm32"))]
            Event::Loaded(placement) => {
                *self = placement;
                return None;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::Migrated(windows) => *self = Self::Saved(windows),
            #[cfg(not(target_arch = "wasm32"))]
            Event::LegacyRead { provisional, recovered, first } => {
                *self = match recovered {
                    None => Self::Provisional(provisional),
                    Some(recovered) if !provisional.is_empty() && recovered.iter().all(|w| w.frame.is_none()) => Self::Saved(provisional),
                    Some(recovered) => Self::Saved(recovered),
                };
                if let Some(windows) = self.windows_mut()
                    && windows.is_empty()
                {
                    windows.push(first);
                }
            }
            Event::WindowList(ids) => {
                let windows = self.windows_mut()?;
                if windows.iter().map(|window| &window.id).eq(ids.iter()) {
                    return None;
                }
                *windows = ids.iter().map(|id| {
                    windows.iter().find(|window| &window.id == id).cloned()
                        .unwrap_or_else(|| WindowPlacement::new(id.clone(), None))
                }).collect();
                self.keep_edits();
            }
            Event::Frame { id, frame } => {
                let window = self.windows_mut()?.iter_mut().find(|window| window.id == id)?;
                let was_observed = matches!(window.observation, Observation::Observed);
                window.observation = Observation::Observed;
                if window.frame.replace(frame) == Some(frame) {
                    return None;
                }
                if was_observed {
                    self.keep_edits();
                }
            }
        }
        Some(self)
    }
}

fn dispatch(event: Event<'_>) {
    PLACEMENT.with_borrow_mut(|placement| {
        if let Some(snapshot) = placement.step(event)
            && let Ok(value) = serde_json::to_string(snapshot)
        {
            crate::storage::set_standalone_placement(value);
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn earlier_windows(key: &str) -> Vec<WindowPlacement> {
    let ids = crate::storage::text(SETTINGS, key)
        .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default();
    ids.into_iter().filter(|id| !id.is_empty()).map(|id| {
        let frame = crate::storage::frame(&id);
        WindowPlacement::new(id, frame)
    }).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::workspace::windows) fn launch_ids() -> Vec<String> {
    let stored = crate::storage::text(SETTINGS, STANDALONE_PLACEMENT)
        .and_then(|value| serde_json::from_str::<Placement>(&value).ok());
    let event = match stored {
        Some(placement @ Placement::Saved(_)) if !placement.windows().is_empty() => Event::Loaded(placement),
        Some(Placement::Provisional(windows)) => legacy(windows),
        _ => {
            let saved = earlier_windows("highstate.windowIds");
            if saved.is_empty() {
                legacy(earlier_windows("highstate.deferredWindowIds"))
            } else {
                Event::Migrated(saved)
            }
        }
    };
    dispatch(event);
    PLACEMENT.with_borrow(|placement| placement.windows().iter().map(|window| window.id.clone()).collect())
}

#[cfg(not(target_arch = "wasm32"))]
fn legacy(provisional: Vec<WindowPlacement>) -> Event<'static> {
    // Older standalone builds could store additions in the provisional row.
    if provisional.len() > 1 {
        return Event::Migrated(provisional);
    }
    let recovered = crate::storage::previous_windows().map(|frames| {
        frames.into_iter().map(|frame| WindowPlacement::new(super::new_id(), frame)).collect()
    });
    Event::LegacyRead { provisional, recovered, first: WindowPlacement::new(super::new_id(), None) }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn frame(id: &str) -> Option<Frame> {
    PLACEMENT.with_borrow(|placement| placement.windows().iter().find(|window| window.id == id)?.frame)
}

pub(super) fn save_ids(ids: &[String]) {
    dispatch(Event::WindowList(ids));
}

pub(super) fn save_frame(id: &str, frame: Frame) {
    dispatch(Event::Frame { id, frame });
}