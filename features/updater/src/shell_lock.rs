//! Coordinates SessionTools and the Windows updater for one installation.
//! The file is beside the install, so swapping the install doesn't move the lock.
//! Only the native SessionTools shell takes a shared lock; CLI calls and unrelated
//! file holders still use Rune's normal publish retry.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

fn open(root: &Path) -> io::Result<File> {
    let root = root.canonicalize()?;
    let mut name = std::ffi::OsString::from(".");
    name.push(root.file_name().ok_or_else(|| io::Error::other("missing installation name"))?);
    name.push(".session-tools.lock");
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.with_file_name(name))
}

/// Keep the returned handle until SessionTools exits.
pub fn session_tools() -> Result<Option<File>, TryLockError> {
    let exe = std::env::current_exe().map_err(TryLockError::Error)?;
    let root = exe.parent().ok_or_else(|| TryLockError::Error(io::Error::other("missing installation directory")))?;
    // A loopback feed can update any debug install. In release builds, portable
    // copies without setup ownership never take part in an in-place update.
    if !cfg!(debug_assertions) && !win_install::has_receipt(root) && !win_install::installed_by_setup(root) {
        return Ok(None);
    }
    let file = open_session_tools(root).map_err(TryLockError::Error)?;
    file.try_lock_shared()?;
    Ok(Some(file))
}

fn open_session_tools(root: &Path) -> io::Result<File> {
    let mut result = open(root);
    for _ in 0..10 {
        // Windows reports sharing and lock violations as OS errors from open.
        if !result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::Interrupted || matches!(e.raw_os_error(), Some(32 | 33))) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        result = open(root);
    }
    result
}

pub(super) fn for_update(root: &Path) -> Result<File, String> {
    let file = open(root).map_err(|e| format!("Could not open the Highstate update lock: {e}"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("Close SessionTools for this installation, then try the update again.".to_owned()),
        Err(TryLockError::Error(e)) => Err(format!("Could not lock this Highstate installation for update: {e}")),
    }
}
