//! The install's registration on Windows: what `register` writes, `refresh` updates after an
//! update, and `unregister` takes away.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{EXE, Product};

pub(crate) mod folders;
mod process;
mod receipt;
mod registry;
mod scheme;
mod shortcut;

pub use process::{close_running, running_under};
pub use receipt::{RECEIPT, has_receipt, installed_by_setup, write_receipt};
use scheme::{SchemeWrite, may_write_scheme, same_path};

/// Where the setup installs `p` by default: `%LOCALAPPDATA%\Programs\<folder>`.
pub fn default_root(p: &Product) -> Option<PathBuf> {
    Some(folders::user_programs()?.join(p.folder()))
}

/// Other builds of the app installed for the user, which share its settings and caches.
pub fn other_installs(p: &Product) -> Vec<String> {
    registry::other_entries(p)
}

/// The root `p`'s uninstall entry names, when it's installed.
pub fn installed_root(p: &Product) -> Option<PathBuf> {
    registry::entry_root(p)
}

/// Registers the install at `root`: the Start menu shortcut (and, when asked, the desktop
/// shortcut), the uninstall entry, the app's URL scheme and its notification identity. The
/// registered copy can also repair its own scheme and toast activator at launch.
pub fn register(p: &Product, root: &Path, desktop_shortcut: bool) -> Result<Vec<String>, String> {
    let exe = root.join(EXE);
    if !exe.is_file() {
        return Err(format!("{} has no {EXE}", root.display()));
    }
    let workdir = folders::profile().unwrap_or_else(|| root.to_path_buf());
    let start = folders::programs().ok_or("no Start menu folder")?.join(link_name(p));
    shortcut::create(&start, &exe, p.id(), p.name(), &workdir)?;
    if desktop_shortcut {
        let desktop = folders::desktop().ok_or("no Desktop folder")?.join(link_name(p));
        shortcut::create(&desktop, &exe, p.id(), p.name(), &workdir)?;
    }
    registry::write_entry(p, root, size_kb(root))?;
    registry::write_scheme(p.scheme(), p.name(), &exe)?;
    registry::write_identity(p, root)?;
    folders::associations_changed();
    Ok(Vec::new())
}

/// Refresh the installed version, size and notification identity after an update.
/// Portable and development copies have no registration to refresh.
pub fn refresh(p: &Product, root: &Path) -> Result<Vec<String>, String> {
    if !registry::entry_root(p).is_some_and(|r| same_path(&r, root)) {
        return Ok(Vec::new());
    }
    registry::write_entry(p, root, size_kb(root))?;
    registry::write_identity(p, root)?;
    Ok(Vec::new())
}

/// Where a running copy stands: the registered install (`root` is its folder), which the setup
/// named for toasts, or another copy (a zip, a build folder, a harness run). It only reads: a
/// launch writes no registration, so a copy's toasts show under whatever the setup (or, for a
/// proof, its script) registered for its id. Call it off the UI thread, after the first frame.
pub fn settle_identity(p: &Product, root: &Path) -> Identity {
    if registry::entry_root(p).is_some_and(|r| same_path(&r, root)) {
        return Identity::Installed;
    }
    Identity::Copy
}

/// Restores the registered install's URL scheme when it is missing or starts another program.
/// Only the install the uninstall entry names writes it, under its own name and outside a scratch
/// `RUNE_DIRS_ROOT` run: another copy (a zip, a build folder, a harness run, the exe renamed)
/// never touches the user's registration (`scheme::may_write_scheme`). Returns what it changed,
/// for the log. Call it off the UI thread.
pub fn repair_scheme(p: &Product, root: &Path) -> Option<String> {
    let exe = root.join(EXE);
    let running = std::env::current_exe().ok();
    let dirs_root = std::env::var_os("RUNE_DIRS_ROOT");
    let entry_root = registry::entry_root(p);
    let command = registry::scheme_command(p.scheme());
    let write = SchemeWrite {
        exe_name: running.as_deref().and_then(Path::file_name),
        dirs_root: dirs_root.as_deref(),
        entry_root: entry_root.as_deref(),
        root,
        exe_present: exe.is_file(),
        command: command.as_deref(),
    };
    if !may_write_scheme(&write) {
        return None;
    }
    registry::write_scheme(p.scheme(), p.name(), &exe).ok()?;
    folders::associations_changed();
    Some(format!("pointed {}:// at {}", p.scheme(), exe.display()))
}

/// Repair old registered installs that were upgraded without running setup.
/// Apply the same ownership checks as scheme repair, even if the scheme is current.
pub fn repair_toast_activator(p: &Product, root: &Path) -> Result<Option<String>, String> {
    let exe = root.join(EXE);
    let running = std::env::current_exe().ok();
    let dirs_root = std::env::var_os("RUNE_DIRS_ROOT");
    let entry_root = registry::entry_root(p);
    let registration = SchemeWrite {
        exe_name: running.as_deref().and_then(Path::file_name),
        dirs_root: dirs_root.as_deref(),
        entry_root: entry_root.as_deref(),
        root,
        exe_present: exe.is_file(),
        command: None,
    };
    if !scheme::owns_registration(&registration) || registry::toast_activator_is_current(p, &exe) {
        return Ok(None);
    }
    registry::write_identity(p, root)?;
    Ok(Some(format!("registered the toast activator for {}", exe.display())))
}

/// What `settle_identity` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    /// The registered install: its scheme and toast identity are the setup's.
    Installed,
    /// Another copy.
    Copy,
}

/// Takes away everything `register` wrote outside `root`: the shortcuts (and a taskbar pin to the
/// app), the uninstall entry, the app's scheme while it still points into `root`, and the
/// notification identity and toasts. Returns the changes for the uninstall log.
pub fn unregister(p: &Product, root: &Path) -> Vec<String> {
    let mut done = Vec::new();
    let exe = root.join(EXE);
    let links = [folders::programs(), folders::desktop(), folders::taskbar_pins()];
    for link in links.into_iter().flatten().map(|dir| dir.join(link_name(p))) {
        let ours = shortcut::target_of(&link).is_some_and(|t| same_path(&t, &exe));
        if ours && std::fs::remove_file(&link).is_ok() {
            done.push(format!("removed {}", link.display()));
        }
    }
    done.extend(registry::remove_entry(p));
    done.extend(registry::remove_scheme_if_ours(p.scheme(), root));
    done.extend(registry::remove_identity(p));
    done.extend(registry::remove_toast_activator(p, root));
    if clear_notifications(p) {
        done.push(format!("cleared {}'s notifications from the notification center", p.id()));
    }
    folders::associations_changed();
    done
}

/// Takes the app's toasts out of the notification center, which keeps them after the app goes.
fn clear_notifications(p: &Product) -> bool {
    use windows::UI::Notifications::ToastNotificationManager;
    let id = windows::core::HSTRING::from(p.id());
    ToastNotificationManager::History().and_then(|h| h.ClearWithId(&id)).is_ok()
}

/// Removes `dir` and everything in it, retrying while a scanner or an exiting process still
/// holds a file. True once it's gone.
pub fn remove_dir(dir: &Path) -> bool {
    for _ in 0..40 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

fn link_name(p: &Product) -> String {
    format!("{}.lnk", p.name())
}

/// What the install takes on disk, for Apps & features.
fn size_kb(root: &Path) -> u32 {
    fn walk(dir: &Path) -> u64 {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => walk(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        }).sum()
    }
    u32::try_from(walk(root) / 1024).unwrap_or(u32::MAX)
}
