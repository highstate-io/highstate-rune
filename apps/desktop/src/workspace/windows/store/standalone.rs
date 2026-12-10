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

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
enum Observation {
    #[default]
    Opening,
    OpeningPlaced(Frame),
    Interactive(Frame),
}

#[cfg(not(target_arch = "wasm32"))]
impl Observation {
    fn sample(self, sample: Sample) -> (Self, bool) {
        let frame = sample.frame();
        let full = matches!(sample, Sample::Full(_));
        let next = |before: Frame| match sample {
            Sample::Full(_) => remember_placement(frame, before),
            Sample::Geometry(_) => Frame { x: before.x, y: before.y, display: before.display, ..frame },
        };
        match self {
            Self::Opening if full => (Self::OpeningPlaced(frame), false),
            Self::Opening => (self, false),
            Self::OpeningPlaced(before) => (Self::OpeningPlaced(next(before)), false),
            Self::Interactive(before) => (Self::Interactive(next(before)), geometry_edited(before, frame, full)),
        }
    }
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
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    observation: Observation,
}

impl WindowPlacement {
    fn new(id: String, frame: Option<Frame>) -> Self {
        Self {
            id, frame,
            #[cfg(not(target_arch = "wasm32"))]
            observation: Observation::Opening,
        }
    }
}

/// The list, frames, and outcome of the legacy copy are one durable row.
#[derive(Deserialize, Serialize)]
enum Snapshot {
    Provisional(Vec<WindowPlacement>),
    RestoreOnLaunch { fallback: Vec<WindowPlacement>, recovered: Vec<WindowPlacement> },
    Saved(Vec<WindowPlacement>),
}

enum Placement {
    Loading,
    #[cfg(not(target_arch = "wasm32"))]
    StartingRead { fallback: Vec<WindowPlacement>, first: WindowPlacement },
    #[cfg(not(target_arch = "wasm32"))]
    Reading { fallback: Vec<WindowPlacement>, result: crate::storage::LegacyPlacementRead },
    Ready(Snapshot),
}

enum Event<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    Loaded(Vec<WindowPlacement>),
    #[cfg(not(target_arch = "wasm32"))]
    Migrated(Vec<WindowPlacement>),
    #[cfg(not(target_arch = "wasm32"))]
    RestoreStaged {
        provisional: Vec<WindowPlacement>,
        recovered: Vec<WindowPlacement>,
        first: WindowPlacement,
    },
    #[cfg(not(target_arch = "wasm32"))]
    ReadLegacy { fallback: Vec<WindowPlacement>, first: WindowPlacement },
    #[cfg(not(target_arch = "wasm32"))]
    ReadTimedOut(crate::storage::LegacyPlacementRead),
    #[cfg(not(target_arch = "wasm32"))]
    ReadSucceeded(Vec<WindowPlacement>),
    #[cfg(not(target_arch = "wasm32"))]
    ReadFailed,
    WindowList(&'a [String]),
    #[cfg(not(target_arch = "wasm32"))]
    Presented { id: &'a str, size: (u32, u32) },
    Frame { id: &'a str, sample: Sample },
}

enum Effect {
    #[cfg(not(target_arch = "wasm32"))]
    ReadLegacy,
    Persist,
}

impl Placement {
    #[cfg(not(target_arch = "wasm32"))]
    fn windows(&self) -> &[WindowPlacement] {
        match self {
            Self::Ready(Snapshot::Provisional(windows) | Snapshot::Saved(windows)) => windows,
            Self::Ready(Snapshot::RestoreOnLaunch { fallback, .. }) => fallback,
            Self::Reading { fallback, .. } => fallback,
            Self::Loading | Self::StartingRead { .. } => &[],
        }
    }

    fn windows_mut(&mut self) -> Option<&mut Vec<WindowPlacement>> {
        match self {
            Self::Ready(Snapshot::Provisional(windows) | Snapshot::Saved(windows)) => Some(windows),
            Self::Ready(Snapshot::RestoreOnLaunch { fallback, .. }) => Some(fallback),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Reading { fallback, .. } => Some(fallback),
            _ => None,
        }
    }

    fn keep_edits(&mut self) {
        let windows = match self {
            Self::Ready(Snapshot::Provisional(windows) | Snapshot::RestoreOnLaunch { fallback: windows, .. }) => windows,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Reading { fallback, .. } => fallback,
            _ => return,
        };
        // Replacing Reading drops its receiver: an authoritative window edit
        // cannot be replaced by a completion from the old profile.
        *self = Self::Ready(Snapshot::Saved(std::mem::take(windows)));
    }

    fn step(&mut self, event: Event<'_>) -> Option<Effect> {
        match event {
            #[cfg(not(target_arch = "wasm32"))]
            Event::Loaded(windows) => {
                *self = Self::Ready(Snapshot::Saved(windows));
                return None;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::Migrated(windows) => *self = Self::Ready(Snapshot::Saved(windows)),
            #[cfg(not(target_arch = "wasm32"))]
            Event::RestoreStaged { provisional, recovered, first } => {
                *self = Self::Ready(restored(provisional, recovered, first));
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ReadLegacy { fallback, first } => {
                *self = Self::StartingRead { fallback, first };
                return Some(Effect::ReadLegacy);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ReadTimedOut(result) => {
                let fallback = match std::mem::replace(self, Self::Loading) {
                    Self::StartingRead { fallback, first } => with_first(fallback, first),
                    other => { *self = other; return None }
                };
                *self = Self::Reading { fallback, result };
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ReadSucceeded(recovered) => {
                let snapshot = match std::mem::replace(self, Self::Loading) {
                    Self::StartingRead { fallback, first } => restored(fallback, recovered, first),
                    Self::Reading { fallback, .. } => Snapshot::RestoreOnLaunch { fallback, recovered },
                    other => { *self = other; return None }
                };
                *self = Self::Ready(snapshot);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ReadFailed => {
                let fallback = match std::mem::replace(self, Self::Loading) {
                    Self::StartingRead { fallback, first } => with_first(fallback, first),
                    Self::Reading { fallback, .. } => fallback,
                    other => { *self = other; return None }
                };
                *self = Self::Ready(Snapshot::Provisional(fallback));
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
            Event::Presented { id, size } => {
                let window = self.windows_mut()?.iter_mut().find(|window| window.id == id)?;
                window.observation = match window.observation {
                    Observation::OpeningPlaced(frame) => Observation::Interactive(frame),
                    Observation::Opening if size.0 > 0 && size.1 > 0 => {
                        // Saved coordinates aren't an observation of this window.
                        let mut baseline = Frame { x: None, y: None, display: None, ..window.frame.unwrap_or_default() };
                        // The drawn client size is the fallback before we know the
                        // desktop position. Keep restore bounds outside normal mode.
                        if !baseline.maximized && !baseline.full_screen {
                            (baseline.width, baseline.height) = size;
                        }
                        Observation::Interactive(baseline)
                    }
                    other => other,
                };
                return None;
            }
            Event::Frame { id, sample } => {
                let window = self.windows_mut()?.iter_mut().find(|window| window.id == id)?;
                let frame = sample.frame();
                let frame = window.frame.map_or(frame, |before| remember_placement(frame, before));
                let before = window.frame.replace(frame);
                let updated = before != Some(frame);
                #[cfg(not(target_arch = "wasm32"))]
                let edited = {
                    let (observation, edited) = window.observation.sample(sample);
                    window.observation = observation;
                    edited
                };
                #[cfg(target_arch = "wasm32")]
                let edited = false;
                if edited {
                    self.keep_edits();
                } else if !updated {
                    return None;
                }
            }
        }
        Some(Effect::Persist)
    }

    fn serialize(&self) -> Option<String> {
        match self {
            Self::Ready(snapshot) => serde_json::to_string(snapshot).ok(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Reading { fallback, .. } => serde_json::to_string(&Snapshot::Provisional(fallback.clone())).ok(),
            _ => None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn with_first(mut windows: Vec<WindowPlacement>, first: WindowPlacement) -> Vec<WindowPlacement> {
    if windows.is_empty() {
        windows.push(first);
    }
    windows
}

#[cfg(not(target_arch = "wasm32"))]
fn restored(fallback: Vec<WindowPlacement>, recovered: Vec<WindowPlacement>, first: WindowPlacement) -> Snapshot {
    let windows = if !fallback.is_empty() && recovered.len() <= 1 && recovered.iter().all(|w| w.frame.is_none()) {
        fallback
    } else {
        recovered
    };
    Snapshot::Saved(with_first(windows, first))
}

#[cfg(not(target_arch = "wasm32"))]
fn geometry_edited(before: Frame, after: Frame, observed_position: bool) -> bool {
    // Outside restored mode the frame may carry requested restore bounds.
    let moved = observed_position && if after.maximized || after.full_screen {
        before.display.zip(after.display).is_some_and(|(before, after)| before != after)
    } else {
        before.x.zip(before.y).zip(after.x.zip(after.y)).is_some_and(|(before, after)| before != after)
    };
    let resized = before.width > 0 && before.height > 0 && (before.width, before.height) != (after.width, after.height);
    moved || resized || before.maximized != after.maximized || before.full_screen != after.full_screen
}

fn remember_placement(mut frame: Frame, before: Frame) -> Frame {
    if frame.x.zip(frame.y).is_none() {
        (frame.x, frame.y) = (before.x, before.y);
    }
    frame.display = frame.display.or(before.display);
    frame
}

fn dispatch(event: Event<'_>) {
    match PLACEMENT.with_borrow_mut(|placement| placement.step(event)) {
        #[cfg(not(target_arch = "wasm32"))]
        Some(Effect::ReadLegacy) => start_legacy_read(),
        Some(Effect::Persist) => {
            if let Some(value) = PLACEMENT.with_borrow(Placement::serialize) {
                crate::storage::set_standalone_placement(value);
            }
        }
        None => {}
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn start_legacy_read() {
    use std::sync::mpsc::RecvTimeoutError;

    let Ok(result) = crate::storage::read_previous_windows() else { return dispatch(Event::ReadFailed) };
    // Slow reads can finish after the splash opens, without delaying the first frame.
    let event = match result.recv_timeout(std::time::Duration::from_millis(40)) {
        Ok(Some(frames)) => Event::ReadSucceeded(recovered_windows(frames)),
        Err(RecvTimeoutError::Timeout) => Event::ReadTimedOut(result),
        Ok(None) | Err(RecvTimeoutError::Disconnected) => Event::ReadFailed,
    };
    dispatch(event);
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
        .and_then(|value| serde_json::from_str::<Snapshot>(&value).ok());
    let event = match stored {
        Some(Snapshot::Saved(windows)) if !windows.is_empty() => Event::Loaded(windows),
        Some(Snapshot::Provisional(windows)) => legacy(windows),
        Some(Snapshot::RestoreOnLaunch { fallback, recovered }) => Event::RestoreStaged {
            provisional: fallback, recovered, first: first_window(),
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
    Event::ReadLegacy { fallback: provisional, first: first_window() }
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
    use std::sync::mpsc::TryRecvError;

    let event = PLACEMENT.with_borrow(|placement| {
        let Placement::Reading { result, .. } = placement else { return None };
        match result.try_recv() {
            Ok(Some(frames)) => Some(Event::ReadSucceeded(recovered_windows(frames))),
            Ok(None) | Err(TryRecvError::Disconnected) => Some(Event::ReadFailed),
            Err(TryRecvError::Empty) => None,
        }
    });
    if let Some(event) = event {
        dispatch(event);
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
pub(in crate::workspace::windows) fn presented(id: &str, size: (u32, u32)) {
    dispatch(Event::Presented { id, size });
}
