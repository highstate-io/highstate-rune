//! The verified archive is staged, not installed. A process with the database promotes the
//! record only when that same tree is observed at the install path. Profiles from older builds
//! that wrote `rune.installedRelease` at staging without `rune.stagedBundle` keep working: when
//! the newly installed version runs, `engine::read_installed_sha` matches `rune.installedRelease`
//! as before without reporting a false `Installed`, and if the old build never swapped, the
//! running old version mismatches `rune.installedRelease` and stages cleanly.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::super::engine::{self, NAMESPACE};
use super::bundle::{self, BundleId};

const STAGE: &str = "rune.stagedBundle";
const INSTALL: &str = "rune.installedBundle";
const APPLY_FAILED: &str = "apply-failed.json";

#[derive(Serialize, Deserialize)]
pub(crate) struct Release {
    pub version: String,
    pub sha256: String,
    pub bundle: BundleId,
    /// Sibling folder name beside `root` when routed around an obstructed `.ready-<sha256>`.
    #[serde(default)]
    pub dir: Option<String>,
}

impl Release {
    /// Returns the staged directory path beside `root`, validating any recorded sibling name.
    pub(super) fn staged_path(&self, root: &Path) -> PathBuf {
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let base = format!(".{name}.ready-{}", self.sha256);
        if let Some(dir) = self.dir.as_deref()
            && (dir == base || dir.starts_with(&format!("{base}-")))
            && !dir.contains(['/', '\\', '\0', ':'])
            && !dir.contains("..")
        {
            return root.parent().unwrap_or(root).join(dir);
        }
        super::beside(root, &format!("ready-{}", self.sha256))
    }
}

#[derive(Serialize, Deserialize)]
struct ApplyFailure {
    version: String,
    error: String,
    #[serde(default, skip_serializing_if = "ApplyFailureKind::is_publish")]
    kind: ApplyFailureKind,
}

#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
enum ApplyFailureKind {
    #[default]
    Publish,
    SessionToolsLock,
}

impl ApplyFailureKind {
    fn is_publish(&self) -> bool {
        *self == Self::Publish
    }
}

pub(super) fn staged() -> Option<Release> {
    read(STAGE)
}

fn read(key: &str) -> Option<Release> {
    serde_json::from_value(highstate_platform::storage::read_json(NAMESPACE, key)?).ok()
}

pub(super) fn stage(path: &Path, version: &str, sha256: &str) -> Result<(), String> {
    let bundle = bundle::identify(path).map_err(|e| format!("could not identify staged bundle: {e}"))?;
    let dir = path.file_name().map(|n| n.to_string_lossy().into_owned());
    highstate_platform::storage::write_json(NAMESPACE, STAGE, &serde_json::json!(Release { version: version.into(), sha256: sha256.into(), bundle, dir }));
    Ok(())
}

pub(super) fn staged_dir_if_matches(root: &Path, version: &str, sha256: &str) -> Option<PathBuf> {
    let r = read(STAGE)?;
    if r.version != version || r.sha256 != sha256 {
        return None;
    }
    let path = r.staged_path(root);
    bundle::matches_id(&path, &r.bundle).then_some(path)
}

pub(super) fn at(root: &Path) -> Option<Release> {
    if let Some(r) = read(STAGE).filter(|r| bundle::matches_id(root, &r.bundle)) {
        let r = record_install(root, r);
        highstate_platform::storage::delete(NAMESPACE, STAGE);
        return Some(r);
    }
    read(INSTALL).filter(|r| bundle::matches_id(root, &r.bundle))
}

fn record_install(root: &Path, mut release: Release) -> Release {
    // FAT32/exFAT file IDs can change on rename. Store the identity at the
    // actual install path so later launches need not hash the executable.
    release.bundle.file_id = bundle::current_file_id(root);
    highstate_platform::storage::write_json(NAMESPACE, INSTALL, &serde_json::json!(release));
    engine::record_installed(&release.version, &release.sha256);
    release
}

/// Recover only an archive identity that can be tied to the running install.
/// A naked `rune.installedRelease` from the other profile is not proof.
pub(super) fn recover_standalone_identity(root: &Path, running_version: &str, previous: Option<&Path>) {
    let valid_digest = |release: &Release| release.version == running_version
        && release.sha256.len() == 64 && release.sha256.bytes().all(|byte| byte.is_ascii_hexdigit());
    if let Some(current) = at(root) {
        if valid_digest(&current) {
            if engine::read_installed_sha(running_version).as_deref() != Some(current.sha256.as_str()) {
                engine::record_installed(&current.version, &current.sha256);
            }
        } else {
            highstate_platform::storage::delete(NAMESPACE, engine::INSTALLED_RELEASE);
        }
        return;
    }
    let recovered = previous.and_then(highstate_storage::native::saved_windows_updater_receipts)
        .and_then(|receipts| {
            [receipts.staged, receipts.installed].into_iter().flatten()
                .filter_map(|json| serde_json::from_str::<Release>(&json).ok())
                .find(|release| valid_digest(release) && bundle::matches_id(root, &release.bundle))
        });
    if let Some(release) = recovered {
        record_install(root, release);
    } else {
        highstate_platform::storage::delete(NAMESPACE, engine::INSTALLED_RELEASE);
    }
}

pub(crate) fn record_apply_failure(updates: &Path, version: &str, error: &str) {
    record_failure(updates, version, error, ApplyFailureKind::Publish);
}

pub(crate) fn record_lock_refusal(updates: &Path, version: &str, error: &str) {
    record_failure(updates, version, error, ApplyFailureKind::SessionToolsLock);
}

fn record_failure(updates: &Path, version: &str, error: &str, kind: ApplyFailureKind) {
    std::fs::create_dir_all(updates).ok();
    let payload = serde_json::to_vec(&ApplyFailure { version: version.into(), error: error.into(), kind }).unwrap_or_default();
    std::fs::write(updates.join(APPLY_FAILED), payload).ok();
}

pub(crate) fn clear_apply_failure(updates: &Path) {
    std::fs::remove_file(updates.join(APPLY_FAILED)).ok();
}

pub(super) fn take_apply_failure(updates: &Path, running_version: &str, installed_version: Option<&str>) -> Option<String> {
    let path = updates.join(APPLY_FAILED);
    let raw = std::fs::read(&path).ok()?;
    std::fs::remove_file(&path).ok();
    let f: ApplyFailure = serde_json::from_slice(&raw).ok()?;
    if f.kind.is_publish() && (f.version == running_version || installed_version == Some(f.version.as_str())) {
        return None;
    }
    eprintln!("updater: previous helper couldn't install {}: {}", f.version, f.error);
    Some(highstate_i18n::t!("rune.updater.applyFailed", version = &f.version, why = crate::plain_error(&f.error)).to_string())
}
