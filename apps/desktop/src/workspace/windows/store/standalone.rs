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
    Opening,
    #[cfg(not(target_arch = "wasm32"))]
    OpeningGeometry,
    #[cfg(not(target_arch = "wasm32"))]
    OpeningPlaced,
    /// Dimensions and show state may be known while the compositor has yet
    /// to supply a frame with desktop coordinates.
    #[cfg(not(target_arch = "wasm32"))]
    AwaitingPlacement(Option<Frame>),
    #[cfg(not(target_arch = "wasm32"))]
    Interactive,
}

#[derive(Clone, Copy)]
pub(in crate::workspace::windows) enum Sample {
    Full(Frame),
    #[cfg(not(target_arch = "wasm32"))]
    Geometry(Frame),
}

impl Sample {
    fn frame(self) -> Frame {
        match self {
            Self::Full(frame) => frame,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Geometry(frame) => frame,
        }
    }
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
        Self { id, frame, observation: Observation::Opening }
    }
}

/// The list, frames, and outcome of the legacy copy are one row. Native geometry
/// observed before first presentation establishes the baseline for later edits.
#[derive(Deserialize, Serialize)]
enum Placement {
    #[serde(skip)]
    Loading,
    Provisional(Vec<WindowPlacement>),
    RestoreOnLaunch { fallback: Vec<WindowPlacement>, recovered: Vec<WindowPlacement> },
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
    #[cfg(not(target_arch = "wasm32"))]
    LegacyReady(Vec<WindowPlacement>),
    WindowList(&'a [String]),
    #[cfg(not(target_arch = "wasm32"))]
    Presented { id: &'a str, frame: Option<Frame> },
    Frame { id: &'a str, sample: Sample },
}

impl Placement {
    #[cfg(not(target_arch = "wasm32"))]
    fn windows(&self) -> &[WindowPlacement] {
        match self {
            Self::Loading => &[],
            Self::Provisional(windows) | Self::Saved(windows) => windows,
            Self::RestoreOnLaunch { fallback, .. } => fallback,
        }
    }

    fn windows_mut(&mut self) -> Option<&mut Vec<WindowPlacement>> {
        match self {
            Self::Loading => None,
            Self::Provisional(windows) | Self::Saved(windows) => Some(windows),
            Self::RestoreOnLaunch { fallback, .. } => Some(fallback),
        }
    }

    fn keep_edits(&mut self) {
        if let Self::Provisional(windows) | Self::RestoreOnLaunch { fallback: windows, .. } = self {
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
                    Some(recovered) if !provisional.is_empty() && recovered.len() <= 1
                        && recovered.iter().all(|w| w.frame.is_none()) => Self::Saved(provisional),
                    Some(recovered) => Self::Saved(recovered),
                };
                if let Some(windows) = self.windows_mut()
                    && windows.is_empty()
                {
                    windows.push(first);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::LegacyReady(recovered) => {
                let Self::Provisional(windows) = self else { return None };
                *self = Self::RestoreOnLaunch { fallback: std::mem::take(windows), recovered };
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
            #[cfg(not(target_arch = "wasm32"))]
            Event::Presented { id, frame } => {
                let window = self.windows_mut()?.iter_mut().find(|window| window.id == id)?;
                window.observation = match (window.observation, frame) {
                    (Observation::OpeningPlaced, _) | (_, Some(_)) => Observation::Interactive,
                    (Observation::OpeningGeometry, None) => Observation::AwaitingPlacement(window.frame),
                    _ => Observation::AwaitingPlacement(None),
                };
                if window.frame.replace(frame?) == frame {
                    return None;
                }
            }
            Event::Frame { id, sample } => {
                let window = self.windows_mut()?.iter_mut().find(|window| window.id == id)?;
                let frame = sample.frame();
                let before = window.frame.replace(frame);
                let updated = before != Some(frame);
                let edited = match window.observation {
                    Observation::Opening => {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            window.observation = match sample {
                                Sample::Full(_) => Observation::OpeningPlaced,
                                Sample::Geometry(_) => Observation::OpeningGeometry,
                            };
                        }
                        false
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Observation::OpeningGeometry => {
                        if matches!(sample, Sample::Full(_)) {
                            window.observation = Observation::OpeningPlaced;
                        }
                        false
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Observation::OpeningPlaced => false,
                    #[cfg(not(target_arch = "wasm32"))]
                    Observation::Interactive => before.is_some_and(|before| geometry_edited(before, frame, matches!(sample, Sample::Full(_)))),
                    #[cfg(not(target_arch = "wasm32"))]
                    Observation::AwaitingPlacement(before) => {
                        window.observation = match sample {
                            Sample::Full(_) => Observation::Interactive,
                            Sample::Geometry(_) => Observation::AwaitingPlacement(Some(frame)),
                        };
                        before.is_some_and(|before| geometry_edited(before, frame, false))
                    }
                };
                if edited {
                    self.keep_edits();
                } else if !updated {
                    return None;
                }
            }
        }
        Some(self)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn geometry_edited(before: Frame, after: Frame, observed_position: bool) -> bool {
    // Outside restored mode the frame may carry requested restore bounds.
    let moved = observed_position && !after.maximized && !after.full_screen
        && before.x.zip(before.y).zip(after.x.zip(after.y))
        .is_some_and(|(before, after)| before != after);
    let resized = before.width > 0 && before.height > 0 && (before.width, before.height) != (after.width, after.height);
    moved || resized || before.maximized != after.maximized || before.full_screen != after.full_screen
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
        Some(Placement::RestoreOnLaunch { fallback, recovered }) => Event::LegacyRead {
            provisional: fallback, recovered: Some(recovered), first: first_window(),
        },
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
    let recovered = crate::storage::previous_windows().map(recovered_windows);
    Event::LegacyRead { provisional, recovered, first: first_window() }
}

#[cfg(not(target_arch = "wasm32"))]
fn first_window() -> WindowPlacement {
    WindowPlacement::new(super::new_id(), None)
}

#[cfg(not(target_arch = "wasm32"))]
fn recovered_windows(frames: Vec<Option<Frame>>) -> Vec<WindowPlacement> {
    frames.into_iter().map(|frame| WindowPlacement::new(super::new_id(), frame)).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn poll_standalone_restore() {
    if let Some(frames) = crate::storage::take_previous_windows() {
        dispatch(Event::LegacyReady(recovered_windows(frames)));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn frame(id: &str) -> Option<Frame> {
    PLACEMENT.with_borrow(|placement| placement.windows().iter().find(|window| window.id == id)?.frame)
}

pub(super) fn save_ids(ids: &[String]) {
    dispatch(Event::WindowList(ids));
}

pub(super) fn save_frame(id: &str, sample: Sample) {
    dispatch(Event::Frame { id, sample });
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::workspace::windows) fn presented(id: &str, frame: Option<Frame>) {
    dispatch(Event::Presented { id, frame });
}
