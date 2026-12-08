use serde::{Deserialize, Serialize};

use super::Frame;

const SETTINGS: &str = "opencode.settings";
const PLACEMENT: &str = "highstate.windowPlacement";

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
    fn windows(&mut self) -> &mut Vec<WindowPlacement> {
        match self {
            Self::Provisional(windows) | Self::Saved(windows) => windows,
        }
    }
}

fn read() -> Option<Placement> {
    serde_json::from_str(&crate::storage::text(SETTINGS, PLACEMENT)?).ok()
}

fn save(placement: &Placement) {
    crate::storage::set_json(SETTINGS, PLACEMENT, &serde_json::json!(placement));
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
    let provisional = match read() {
        Some(Placement::Saved(windows)) if !windows.is_empty() => {
            return windows.into_iter().map(|window| window.id).collect();
        }
        Some(Placement::Provisional(windows)) => windows,
        _ => {
            let saved = earlier_windows("highstate.windowIds");
            if !saved.is_empty() {
                let ids = saved.iter().map(|window| window.id.clone()).collect();
                save(&Placement::Saved(saved));
                return ids;
            }
            earlier_windows("highstate.deferredWindowIds")
        }
    };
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
    let ids = windows.iter().map(|window| window.id.clone()).collect();
    save(&placement);
    ids
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn frame(id: &str) -> Option<Frame> {
    read()?.windows().iter().find(|window| window.id == id)?.frame
}

pub(super) fn save_ids(ids: &[String]) {
    let mut placement = read().unwrap_or_else(|| Placement::Provisional(Vec::new()));
    let windows = placement.windows();
    *windows = ids.iter().map(|id| {
        let frame = windows.iter().find(|window| &window.id == id).and_then(|window| window.frame);
        WindowPlacement { id: id.clone(), frame }
    }).collect();
    save(&placement);
}

pub(super) fn save_frame(id: &str, frame: Frame) {
    let Some(mut placement) = read() else { return };
    if let Some(window) = placement.windows().iter_mut().find(|window| window.id == id) {
        if window.frame == Some(frame) {
            return;
        }
        window.frame = Some(frame);
        save(&placement);
    }
}
