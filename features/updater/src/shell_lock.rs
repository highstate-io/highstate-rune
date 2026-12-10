//! Coordinates SessionTools and the Windows updater for one installation.
//! The file is beside the install, so swapping the install doesn't move the lock.
//! Only the native SessionTools shell takes a shared lock; CLI calls and unrelated
//! file holders still use Rune's normal publish retry.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

fn lock_path(root: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let mut name = std::ffi::OsString::from(".");
    name.push(root.file_name().ok_or_else(|| io::Error::other("missing installation name"))?);
    name.push(".session-tools.lock");
    Ok(root.with_file_name(name))
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
}

pub(super) fn probe_replaceable(root: &Path) -> io::Result<()> {
    let parent = root.parent().ok_or_else(|| io::Error::other("missing installation parent"))?;
    let probe = parent.join(format!(".highstate-rune-update-probe-{}", std::process::id()));
    OpenOptions::new().write(true).create_new(true).open(&probe)
        .and_then(|file| {
            drop(file);
            std::fs::remove_file(probe)
        })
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
    let path = lock_path(root).map_err(TryLockError::Error)?;
    let file = match retry_open(&path) {
        Ok(file) => file,
        Err(error) if read_only(&error) => match File::open(&path) {
            // A shared lock can be taken on a readable existing file, even
            // when the parent will no longer let the updater replace it.
            Ok(file) => file,
            Err(open_error) if open_error.kind() == io::ErrorKind::NotFound
                && probe_replaceable(root).is_err_and(|error| read_only(&error)) => return Ok(None),
            Err(_) => return Err(TryLockError::Error(error)),
        },
        Err(error) => return Err(TryLockError::Error(error)),
    };
    file.try_lock_shared()?;
    Ok(Some(file))
}

fn read_only(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem)
}

fn retry_open(path: &Path) -> io::Result<File> {
    let mut result = open(path);
    for _ in 0..10 {
        // Windows reports sharing and lock violations as OS errors from open.
        if !result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::Interrupted || matches!(e.raw_os_error(), Some(32 | 33))) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        result = open(path);
    }
    result
}

pub(super) fn for_update(root: &Path) -> Result<File, String> {
    let file = lock_path(root).and_then(|path| open(&path)).map_err(|e| format!("Could not open the Highstate update lock: {e}"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("Close SessionTools for this installation, then try the update again.".to_owned()),
        Err(TryLockError::Error(e)) => Err(format!("Could not lock this Highstate installation for update: {e}")),
    }
}
