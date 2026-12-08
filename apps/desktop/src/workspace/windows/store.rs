//! Persists window state in the app database ([`crate::storage`]) using Desktop's layout:
//! `windowIds` in `opencode.settings` lists open windows; `opencode.window.<id>.dat` has one
//! row per key for tabs, page, closed tabs and panes. Each draft has its own document, and
//! `window_state` stores window frames.

use serde_json::Value;

use super::Window;
use crate::launch::Mode;

pub use highstate_storage::WindowFrame as Frame;

// A standalone window has a different identity from a session window, even when it opens
// at the same frame. That way closing it cannot retire old tabs or their drafts.
const STANDALONE_IDS: &str = "highstate.windowIds";
#[cfg(not(target_arch = "wasm32"))]
const DEFERRED_IDS: &str = "highstate.deferredWindowIds";

#[cfg(not(target_arch = "wasm32"))]
enum PlacementProfile {
    Standalone,
    AwaitingLegacy,
}

// Selected once at launch. A provisional window list must not settle the import.
#[cfg(not(target_arch = "wasm32"))]
static PLACEMENT_PROFILE: std::sync::OnceLock<PlacementProfile> = std::sync::OnceLock::new();

fn standalone_key() -> &'static str {
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(PLACEMENT_PROFILE.get(), Some(PlacementProfile::AwaitingLegacy)) {
        return DEFERRED_IDS;
    }
    STANDALONE_IDS
}

pub(super) fn save_ids(mode: Mode, ids: &[String]) {
    match mode {
        Mode::Standalone => crate::storage::set_json("opencode.settings", standalone_key(), &serde_json::json!(ids)),
        Mode::SessionTools => crate::storage::save_window_ids(ids),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn standalone_ids() -> Vec<String> {
    let read = |key| crate::storage::json("opencode.settings", key)
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .unwrap_or_default();
    let ids = read(STANDALONE_IDS);
    if !ids.is_empty() {
        return ids;
    }
    let deferred = read(DEFERRED_IDS);
    let Some(previous) = crate::storage::previous_windows() else {
        PLACEMENT_PROFILE.get_or_init(|| PlacementProfile::AwaitingLegacy);
        let ids = if deferred.is_empty() { vec![new_id()] } else { deferred };
        save_ids(Mode::Standalone, &ids);
        return ids;
    };
    PLACEMENT_PROFILE.get_or_init(|| PlacementProfile::Standalone);
    // First standalone launch: copy only the frames of the previously open windows. Leave
    // their IDs and all associated session data to the tools that originally saved them.
    let mut ids = Vec::new();
    for frame in previous {
        let id = new_id();
        if let Some(frame) = frame {
            save_frame(&id, frame);
        }
        ids.push(id);
    }
    if ids.is_empty() {
        ids = if deferred.is_empty() { vec![new_id()] } else { deferred };
    } else {
        for id in deferred {
            forget(&id);
        }
    }
    save_ids(Mode::Standalone, &ids);
    crate::storage::delete("opencode.settings", DEFERRED_IDS);
    ids
}

/// A new window's id.
pub fn new_id() -> String {
    let id = highstate_kit::client::session_id();
    id.strip_prefix("ses_").unwrap_or(&id).to_owned()
}

/// The windows a launch opens, in order, and whether the profile is new (no list was ever
/// saved): the ids saved at the last quit, else one new id.
///
/// A list saved EMPTY is a profile that lost its windows. The builds of 23 to 25 Nov 2026 wrote
/// it when the last window closed by its close button or Alt+F4 (the quit hook wrote the list
/// after the close hook had taken the window off it), and every launch after one opened a new
/// window and left the last one's rows where they were. Such a launch takes back the window
/// made last that has tabs ([`orphaned`]); the others are kept as closed windows, to reopen
/// (`reopen::keep_orphans`), so none stays in the boot record. A profile whose list is not empty
/// may hold lost windows too (its last quit kept the list): `reopen::sweep_lost` takes those
/// once the first frame is up.
pub(super) fn launch_ids() -> (Vec<String>, bool) {
    let saved = crate::storage::window_ids();
    let mut ids = saved.clone().unwrap_or_default();
    if saved.is_some() && ids.is_empty() {
        let mut left = orphaned();
        if let Some(at) = left.iter().position(|(_, tabs)| *tabs > 0) {
            ids.push(left.remove(at).0);
            rune::marks::mark("window.adopted");
        }
        if !left.is_empty() {
            super::reopen::keep_orphans(left.into_iter().map(|(id, _)| id).collect(), crate::wall_ms());
        }
    }
    if ids.is_empty() {
        ids.push(new_id());
    }
    if saved.as_ref() != Some(&ids) {
        save_ids(Mode::SessionTools, &ids);
    }
    (ids, saved.is_none())
}

/// Lists windows with rows in the boot packet and their tab counts, newest first. When the
/// saved list is empty, the first entry identifies the most recently created window left by a
/// previous run. IDs from [`new_id`] sort by creation time; imported Desktop UUIDs rank older.
fn orphaned() -> Vec<(String, usize)> {
    let Some(boot) = crate::storage::boot_packet() else { return Vec::new() };
    let mut names = boot.window_namespaces();
    names.sort_unstable();
    names.dedup();
    let mut windows: Vec<(String, usize)> = names
        .into_iter()
        .filter_map(|name| {
            let id = name.strip_prefix("opencode.window.")?.strip_suffix(".dat")?;
            let tabs = boot.state(name, "tabs").and_then(|t| serde_json::from_str::<Vec<Value>>(t).ok()).map_or(0, |t| t.len());
            Some((id.to_owned(), tabs))
        })
        .collect();
    windows.sort_by_key(|(id, _)| !ours(id));
    windows
}

/// Recognizes the format of IDs from [`new_id`]: 12 hexadecimal timestamp digits followed by
/// 14 characters. Imported Desktop windows use UUIDs.
pub(super) fn ours(id: &str) -> bool {
    id.len() == 26 && id.as_bytes()[..12].iter().all(u8::is_ascii_hexdigit)
}

/// Whether window `id` was made before the id `mark` was: ours sort newest first, and an
/// imported one is older than any of ours.
pub(super) fn made_before(id: &str, mark: &str) -> bool {
    !ours(id) || id > mark
}

/// Window `w`'s namespace (`opencode.window.<id>.dat`).
fn namespace(w: &Window) -> String {
    highstate_storage::window_namespace(&w.id)
}

/// Sets `key` of window `w`'s namespace (`Null` removes it). An unchanged value writes nothing.
pub fn save(w: &Window, key: &str, value: &Value) {
    if w.id.is_empty() {
        return;
    }
    match value {
        Value::Null => crate::storage::delete(&namespace(w), key),
        v => crate::storage::set_json(&namespace(w), key, v),
    }
}

/// Removes a closed window's rows when other windows remain open.
pub fn forget(id: &str) {
    crate::storage::forget_window(id);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_frame(id: &str) -> Option<Frame> {
    crate::storage::frame(id)
}

/// The key of a window's layout reads in its namespace.
const LAYOUT: &str = "rune.layout";

/// What window `id`'s view last read from layout (`rune::App::layout_seed`): its next launch's
/// first view is given these rects, so the first frame builds the view once, not twice.
/// `OPENCODE_RUNE_LAYOUT_SEED=off` gives it none (a bench's arm).
pub fn load_layout(id: &str) -> Option<rune::LayoutSeed> {
    if id.is_empty() || rune::env::var("OPENCODE_RUNE_LAYOUT_SEED").is_some_and(|v| v == "off") {
        return None;
    }
    let v = crate::storage::json(&highstate_storage::window_namespace(id), LAYOUT)?;
    let floats = |v: &Value| v.as_array()?.iter().map(|n| n.as_f64().map(|n| n as f32)).collect::<Option<Vec<f32>>>();
    let &[w, h, scale, zoom] = floats(v.get("view")?)?.as_slice() else { return None };
    let rects = v
        .get("rects")?
        .as_object()?
        .iter()
        .map(|(key, rect)| {
            if rect.is_null() {
                return Some((key.clone(), None));
            }
            let &[x, y, w, h] = floats(rect)?.as_slice() else { return None };
            Some((key.clone(), Some([x, y, w, h])))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(rune::LayoutSeed { viewport: [w, h], scale, zoom, rects })
}

/// Rune hands them over as the window rests, closes or quits, when they changed.
pub fn save_layout(id: &str, seed: &rune::LayoutSeed) {
    if id.is_empty() {
        return;
    }
    let rects: serde_json::Map<String, Value> = seed.rects.iter().map(|(key, rect)| (key.clone(), rect.map_or(Value::Null, |r| serde_json::json!(r)))).collect();
    let value = serde_json::json!({ "view": [seed.viewport[0], seed.viewport[1], seed.scale, seed.zoom], "rects": rects });
    crate::storage::set_json(&highstate_storage::window_namespace(id), LAYOUT, &value);
}

/// Written behind, as the window settles after a move and as it closes.
pub fn save_frame(id: &str, frame: Frame) {
    crate::storage::set_frame(id, frame);
}

#[cfg(target_os = "linux")]
const APPEARANCE: &str = "rune.appearance";

/// Loads the last known Linux color scheme and reduced-motion preference (`rune::last_appearance`).
/// The first frame uses these values while the desktop portal answers over D-Bus, avoiding a
/// 100 ms wait if the portal does not respond.
#[cfg(target_os = "linux")]
pub fn load_appearance() -> Option<rune::Appearance> {
    let v = crate::storage::json("opencode.global.dat", APPEARANCE)?;
    Some(rune::Appearance { dark: v.get("dark")?.as_bool(), reduced_motion: v.get("reducedMotion")?.as_bool()? })
}

/// Rune hands over each answer of the portal's that isn't what it last had, on its own thread.
#[cfg(target_os = "linux")]
pub fn save_appearance(seen: rune::Appearance) {
    crate::storage::set_json("opencode.global.dat", APPEARANCE, &serde_json::json!({ "dark": seen.dark, "reducedMotion": seen.reduced_motion }));
}
