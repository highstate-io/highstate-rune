//! Profile selection. The standalone shell opens only Highstate's own database.

use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use highstate_storage::ImportGroup;
use highstate_storage::{AppStorage, Storage, StorageConfig};

use crate::launch::Mode;

#[cfg(not(target_arch = "wasm32"))]
type LegacyWindows = Vec<Option<highstate_storage::WindowFrame>>;

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static LEGACY_READ: std::cell::RefCell<Option<std::sync::mpsc::Receiver<Option<LegacyWindows>>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(not(target_arch = "wasm32"))]
fn standalone_path(data: &std::path::Path) -> std::path::PathBuf {
    data.join("standalone").join("window.sqlite")
}

pub(crate) const STANDALONE_PLACEMENT: &str = "highstate.windowPlacement";

pub(crate) fn set_standalone_placement(value: String) {
    let value = Arc::<str>::from(value);
    super::with(
        |storage| write_standalone_placement(storage, value.clone()),
        |_, queued| queued.standalone_placement = Some(value.clone()),
    );
}

pub(super) fn write_standalone_placement(storage: &Storage, value: Arc<str>) {
    storage.state().set("opencode.settings", STANDALONE_PLACEMENT, value);
    storage.commit_soon();
}

#[cfg(windows)]
pub(crate) fn in_use(data: &std::path::Path) -> bool {
    [StorageConfig::app_path(data), standalone_path(data)].iter().any(|db| {
        let lease = highstate_storage::native::profile_lease_path(db);
        std::fs::File::open(lease).is_ok_and(|f| f.try_lock().is_err())
    })
}

#[cfg(windows)]
pub(crate) fn session_profile_in_use() -> bool {
    let Some(data) = crate::dirs::data() else { return false };
    let lease = highstate_storage::native::profile_lease_path(&StorageConfig::app_path(&data));
    std::fs::File::open(lease).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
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
pub(crate) fn previous_windows() -> Option<LegacyWindows> {
    if !crate::attended() || crate::arg("--fixture").is_some() || crate::demo::requested() {
        return Some(Vec::new());
    }
    let Some(data) = crate::dirs::data() else { return Some(Vec::new()) };
    let path = StorageConfig::app_path(&data);
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().name("highstate-previous-placement".into()).spawn(move || {
        let _ = send.send(highstate_storage::native::saved_window_placement(&path));
        super::wake_all();
    }).ok()?;
    // A cold disk or a large WAL-backed profile must not hold the first frame.
    // Keep an outstanding read so its result can be saved for the next launch.
    match receive.recv_timeout(std::time::Duration::from_millis(40)) {
        Ok(windows) => windows,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            LEGACY_READ.with_borrow_mut(|pending| *pending = Some(receive));
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn take_previous_windows() -> Option<LegacyWindows> {
    LEGACY_READ.with_borrow_mut(|pending| {
        let windows = match pending.as_ref()?.try_recv() {
            Ok(windows) => windows,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
        };
        *pending = None;
        windows
    })
}

#[cfg(target_arch = "wasm32")]
pub(super) fn config(_: Mode) -> Option<StorageConfig> {
    StorageConfig::app(AppStorage {
        data: None, updates: None, official: Vec::new(), sidecar: Vec::new(), groups: Vec::new(), clock: crate::wall_ms,
    }).map(crate::glyph_masks::early)
}
