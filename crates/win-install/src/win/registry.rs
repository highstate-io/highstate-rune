//! The install's keys, all under `HKEY_CURRENT_USER`: its Apps & features entry, the app's URL
//! scheme, and its notification identity.

use std::path::{Path, PathBuf};

use windows_registry::CURRENT_USER;

use crate::product::FAMILY;
use crate::{EXE, HOMEPAGE, PUBLISHER, Product};

/// The toast icon the install folder ships (the release zip carries it beside the app).
pub const NOTIFICATION_ICON: &str = "notification-icon.png";

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn entry_key(p: &Product) -> String {
    format!(r"{UNINSTALL}\{}", p.id())
}

/// Apps & features' entry: the name, version, publisher, icon and size, and the app itself as
/// the uninstaller (`--uninstall`; `--quiet` for a silent one). The entry has no Modify or
/// Repair: the setup installs over an install.
pub fn write_entry(p: &Product, root: &Path, size_kb: u32) -> Result<(), String> {
    let key = CURRENT_USER.create(entry_key(p)).map_err(|e| format!("uninstall entry: {e}"))?;
    let exe = root.join(EXE);
    let exe = exe.to_string_lossy();
    let strings = [
        ("DisplayName", p.name().to_owned()),
        ("DisplayVersion", p.version().to_owned()),
        ("DisplayIcon", format!("{exe},0")),
        ("Publisher", PUBLISHER.to_owned()),
        ("InstallLocation", root.to_string_lossy().into_owned()),
        ("UninstallString", format!("\"{exe}\" --uninstall")),
        ("QuietUninstallString", format!("\"{exe}\" --uninstall --quiet")),
        ("URLInfoAbout", HOMEPAGE.to_owned()),
    ];
    for (name, value) in strings {
        key.set_string(name, value).map_err(|e| format!("uninstall entry {name}: {e}"))?;
    }
    for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", size_kb)] {
        key.set_u32(name, value).map_err(|e| format!("uninstall entry {name}: {e}"))?;
    }
    Ok(())
}

/// The other builds of the app installed for the user (another channel, a pull request's build):
/// their uninstall entries' keys, which share the product's id up to its first channel suffix.
pub fn other_entries(p: &Product) -> Vec<String> {
    let family = p.family();
    let Ok(key) = CURRENT_USER.open(UNINSTALL) else { return Vec::new() };
    let Ok(names) = key.keys() else { return Vec::new() };
    names.filter(|name| name != p.id() && (name == family || name.starts_with(&format!("{family}.")))).collect()
}

/// Whether an uninstall entry of any build of the app names `root` as its install location.
pub fn entry_at(root: &Path) -> bool {
    let Ok(key) = CURRENT_USER.open(UNINSTALL) else { return false };
    let Ok(names) = key.keys() else { return false };
    names
        .filter(|name| name == FAMILY || name.starts_with(&format!("{FAMILY}.")))
        .any(|name| key.open(&name).and_then(|entry| entry.get_string("InstallLocation")).is_ok_and(|location| super::scheme::same_path(Path::new(&location), root)))
}

pub fn entry_root(p: &Product) -> Option<PathBuf> {
    let location = CURRENT_USER.open(entry_key(p)).ok()?.get_string("InstallLocation").ok()?;
    (!location.is_empty()).then(|| PathBuf::from(location))
}

pub fn remove_entry(p: &Product) -> Option<String> {
    let key = entry_key(p);
    CURRENT_USER.open(&key).ok()?;
    CURRENT_USER.remove_tree(&key).ok().map(|()| format!("removed HKCU\\{key}"))
}

/// Points `scheme` at `exe`: a link on it starts the app with the link as its argument.
pub fn write_scheme(scheme: &str, name: &str, exe: &Path) -> Result<(), String> {
    let exe = exe.to_string_lossy();
    let key = CURRENT_USER.create(format!(r"Software\Classes\{scheme}")).map_err(|e| format!("{scheme}: {e}"))?;
    let err = |e: windows::core::Error| format!("{scheme}: {e}");
    key.set_string("", format!("URL:{name}")).map_err(err)?;
    key.set_string("URL Protocol", "").map_err(err)?;
    key.create("DefaultIcon").and_then(|k| k.set_string("", format!("\"{exe}\",0"))).map_err(err)?;
    key.create(r"shell\open\command").and_then(|k| k.set_string("", format!("\"{exe}\" \"%1\""))).map_err(err)?;
    Ok(())
}

/// `scheme`'s command (`shell\open\command`) when it's registered as a URL protocol; `None` for a
/// missing key or one without `URL Protocol`, which `repair_scheme` writes again.
pub fn scheme_command(scheme: &str) -> Option<String> {
    let key = CURRENT_USER.open(format!(r"Software\Classes\{scheme}")).ok()?;
    key.get_string("URL Protocol").ok()?;
    key.open(r"shell\open\command").and_then(|k| k.get_string("")).ok()
}

/// Removes the app's scheme only while its handler points into this install.
pub fn remove_scheme_if_ours(scheme: &str, root: &Path) -> Option<String> {
    let path = format!(r"Software\Classes\{scheme}");
    let command = CURRENT_USER.open(format!(r"{path}\shell\open\command")).ok()?.get_string("").ok()?;
    let root = root.to_string_lossy().trim_end_matches('\\').to_lowercase();
    if !command.to_lowercase().trim_start_matches('"').starts_with(&format!("{root}\\")) {
        return None;
    }
    CURRENT_USER.remove_tree(&path).ok().map(|()| format!("removed HKCU\\{path}"))
}

/// The toast identity and COM activator for the installed executable. Write the
/// local server before publishing its CLSID on the AppUserModelID.
pub fn write_identity(p: &Product, root: &Path) -> Result<(), String> {
    let key = CURRENT_USER.create(identity_key(p)).map_err(|e| format!("notification identity: {e}"))?;
    key.set_string("DisplayName", p.name()).map_err(|e| format!("notification identity name: {e}"))?;
    let icon = root.join(NOTIFICATION_ICON);
    if icon.is_file() {
        key.set_string("IconUri", icon.to_string_lossy()).map_err(|e| format!("notification identity icon: {e}"))?;
    } else {
        key.remove_value("IconUri").ok();
    }
    let clsid = p.toast_activator();
    let class = CURRENT_USER.create(toast_class_key(&clsid)).map_err(|e| format!("toast activator class: {e}"))?;
    let server = class.create("LocalServer32").map_err(|e| format!("toast activator server: {e}"))?;
    let exe = root.join(EXE);
    let exe = exe.to_string_lossy();
    server.set_string("ServerExecutable", exe.as_ref()).map_err(|e| format!("toast activator executable: {e}"))?;
    server.set_string("", format!("\"{exe}\" --toast-activated")).map_err(|e| format!("toast activator command: {e}"))?;
    key.set_string("CustomActivator", clsid).map_err(|e| format!("notification activator: {e}"))
}

pub(super) fn toast_activator_is_current(p: &Product, exe: &Path) -> bool {
    let clsid = p.toast_activator();
    let current = CURRENT_USER.open(identity_key(p)).and_then(|key| key.get_string("CustomActivator"));
    if !current.is_ok_and(|value| value.eq_ignore_ascii_case(&clsid)) {
        return false;
    }
    let Ok(server) = CURRENT_USER.open(format!(r"{}\LocalServer32", toast_class_key(&clsid))) else {
        return false;
    };
    server.get_string("ServerExecutable").is_ok_and(|value| super::scheme::same_path(Path::new(&value), exe))
        && server.get_string("").is_ok_and(|value| {
            value.strip_prefix('"').and_then(|value| value.split_once('"')).is_some_and(|(program, args)| {
                super::scheme::same_path(Path::new(program), exe) && args == " --toast-activated"
            })
        })
}

fn toast_class_key(clsid: &str) -> String {
    format!(r"Software\Classes\CLSID\{clsid}")
}

fn identity_key(p: &Product) -> String {
    format!(r"Software\Classes\AppUserModelId\{}", p.id())
}

/// Remove the local server only if it still points at the uninstalling copy.
pub fn remove_toast_activator(p: &Product, root: &Path) -> Option<String> {
    let path = toast_class_key(&p.toast_activator());
    let executable = CURRENT_USER.open(format!(r"{path}\LocalServer32")).ok()?.get_string("ServerExecutable").ok()?;
    if !super::scheme::same_path(Path::new(&executable), &root.join(EXE)) {
        return None;
    }
    CURRENT_USER.remove_tree(&path).ok().map(|()| format!("removed HKCU\\{path}"))
}

/// The identity the install registered for its toasts, and the notification settings Windows
/// keeps for it.
pub fn remove_identity(p: &Product) -> Vec<String> {
    [
        format!(r"Software\Classes\AppUserModelId\{}", p.id()),
        format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{}", p.id()),
    ]
    .into_iter()
    .filter(|key| CURRENT_USER.open(key).is_ok() && CURRENT_USER.remove_tree(key).is_ok())
    .map(|key| format!("removed HKCU\\{key}"))
    .collect()
}
