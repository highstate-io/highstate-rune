//! Profile selection. The standalone shell opens only Highstate's own database.

#[cfg(not(target_arch = "wasm32"))]
use highstate_storage::ImportGroup;
use highstate_storage::{AppStorage, StorageConfig};

use crate::launch::Mode;

#[cfg(not(target_arch = "wasm32"))]
fn standalone_path(data: &std::path::Path) -> std::path::PathBuf {
    data.join("standalone").join("window.sqlite")
}

#[cfg(windows)]
pub(crate) fn in_use(data: &std::path::Path) -> bool {
    [StorageConfig::app_path(data), standalone_path(data)].iter().any(|db| {
        let lease = highstate_storage::native::profile_lease_path(db);
        std::fs::File::open(lease).is_ok_and(|f| f.try_lock().is_err())
    })
}

/// The database for a run with a person at it (or the harness standing in for one, under a
/// scratch root); none keeps the run in memory.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn config(mode: Mode) -> Option<StorageConfig> {
    if !crate::attended() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return None;
    }
    let config = match mode {
        Mode::Standalone => StorageConfig::native(standalone_path(&crate::dirs::data()?), crate::wall_ms),
        Mode::SessionTools => {
            let mut sidecar = vec![highstate_kit::client::DEFAULT_SERVER.to_owned()];
            sidecar.extend(crate::arg("--server"));
            // Every group of legacy files is cut over: the app reads and writes none of them.
            let groups = ImportGroup::ALL.to_vec();
            StorageConfig::app(AppStorage { data: crate::dirs::data(), updates: crate::dirs::updates(), official: crate::dirs::official(), sidecar, groups, clock: crate::wall_ms })?
        }
    };
    // SQLite's open waits for the instance claim (`claimed`); the record's raw read doesn't.
    Some(crate::glyph_masks::early(config.after_claim().on_packet(|| rune::marks::mark("storage.packet"))))
}

/// One-time placement copy from the old SQLite profile. Never open it for writing or import it.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn previous_windows() -> Option<Vec<Option<highstate_storage::WindowFrame>>> {
    if !crate::attended() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return Some(Vec::new());
    }
    let Some(data) = crate::dirs::data() else { return Some(Vec::new()) };
    highstate_storage::native::saved_window_placement(&StorageConfig::app_path(&data))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn config(_: Mode) -> Option<StorageConfig> {
    StorageConfig::app(AppStorage {
        data: None, updates: None, official: Vec::new(), sidecar: Vec::new(), groups: Vec::new(), clock: crate::wall_ms,
    }).map(crate::glyph_masks::early)
}
