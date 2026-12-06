//! Our installer's receipt, `<root>\install.json`: `{"app","artifact","channel","method":"direct","root"}`
//! The app updates itself only when the receipt identifies this product, build channel and root.
//! Setup writes it, and the update helper preserves it when it replaces the installed folder.

use std::io::{ErrorKind, Write};
use std::path::Path;

use super::scheme::same_path;

/// The receipt's file name in the install root.
pub const RECEIPT: &str = "install.json";
/// Product and artifact shared by Windows setup receipts and the Windows debug updater.
pub const RECEIPT_APP: &str = "highstate";
pub const RECEIPT_ARTIFACT: &str = "desktop-rune";

/// Whether the requested path and channel have a matching setup receipt.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Receipt {
    Missing,
    Owned,
    /// The exact receipt older Highstate setups inherited. This never grants updater ownership.
    Legacy,
    Invalid,
}

/// Writes the receipt into a staged folder, naming its final install root.
pub fn write_receipt(staging: &Path, root: &Path, channel: &str) -> Result<(), String> {
    let receipt = serde_json::json!({ "app": RECEIPT_APP, "artifact": RECEIPT_ARTIFACT, "channel": channel, "method": "direct", "root": root.to_string_lossy() });
    let path = staging.join(RECEIPT);
    let error = |e| format!("couldn't write {}: {e}", path.display());
    let mut partial = tempfile::Builder::new().prefix(".install-").suffix(".partial").tempfile_in(staging).map_err(error)?;
    partial.write_all(receipt.to_string().as_bytes()).map_err(error)?;
    partial.persist(&path).map(drop).map_err(|e| error(e.error))
}

/// A receipt is owned only if it names this app, artifact, channel, method and install root.
pub fn receipt_status(root: &Path, channel: &str) -> Receipt {
    receipt_status_at(root, root, channel)
}

/// Reads a candidate bundle's receipt against its intended install root before a rename.
pub fn receipt_status_at(bundle: &Path, root: &Path, channel: &str) -> Receipt {
    let path = bundle.join(RECEIPT);
    match std::fs::symlink_metadata(&path) {
        Ok(info) if info.is_file() => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Receipt::Missing,
        _ => return Receipt::Invalid,
    }
    let Ok(bytes) = std::fs::read(path) else { return Receipt::Invalid };
    let Ok(receipt) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return Receipt::Invalid };
    let field = |name: &str| receipt.get(name).and_then(serde_json::Value::as_str);
    if field("artifact") != Some(RECEIPT_ARTIFACT)
        || field("method") != Some("direct")
        || !field("root").is_some_and(|r| same_path(Path::new(r), root))
    {
        return Receipt::Invalid;
    }
    match (field("app"), field("channel")) {
        (Some(RECEIPT_APP), Some(found)) if found == channel => Receipt::Owned,
        (Some("opencode"), Some("dev")) if receipt.as_object().is_some_and(|fields| fields.len() == 5) => Receipt::Legacy,
        _ => Receipt::Invalid,
    }
}
