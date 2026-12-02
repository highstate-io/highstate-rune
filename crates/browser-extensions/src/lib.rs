//! Pure-Rust (`#![forbid(unsafe_code)]`) MV3 browser extension verification, bounded unpacking,
//! SHA-256 tree integrity, compatibility classification, permissions review, and install staging.
//!
//! Extension loading and review rules:
//! - Manifest V2 extensions are classified as `Unsupported(ManifestV2)`.
//! - CRX3 verification checks every RSA-SHA256 and ECDSA-P256-SHA256 proof against canonical SPKI
//!   DER and binds the developer public key to the requested 32-char listing ID.
//! - ZIP unpacking checks every entry before writing, verifies CRC-32 and exact inflated lengths,
//!   forbids symlinks, encrypted entries, ZIP64, duplicate/colliding paths, and Windows device names
//!   (including superscript `COM¹..³` / `LPT¹..³` via `browser_policy::is_windows_device_name`).
//! - Store updates refuse version downgrades.
//! - All persisted extension metadata flows through the app's `highstate-storage` port (`StoredExtension`).

#![forbid(unsafe_code)]

pub mod crx;
#[cfg(not(target_arch = "wasm32"))]
pub mod icon;
#[cfg(not(target_arch = "wasm32"))]
pub mod integrity;
#[cfg(not(target_arch = "wasm32"))]
pub mod manager;
pub mod manifest;
pub mod review;
#[cfg(not(target_arch = "wasm32"))]
pub mod sources;
#[cfg(not(target_arch = "wasm32"))]
pub mod zip;

use serde::{Deserialize, Serialize};

/// Where an installed extension came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionSource {
    Store,
    Browser,
    Folder,
}

/// Supported extension web stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Chrome,
    Edge,
}

/// Extension record persisted in `highstate-storage` under `plugin.browser/extensions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredExtension {
    pub id: String,
    pub directory: String,
    pub enabled: bool,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grants: Option<ReviewedGrants>,
}

/// Feature area an extension declares that this browser does not support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionFeature {
    Native,
    PageSync,
    Shortcuts,
    SidePanel,
    Devtools,
    Signin,
    Network,
    BrowserData,
    Management,
    Settings,
    AddressBar,
    NewTab,
    Access,
    UserScripts,
    Other,
}

/// High-level compatibility verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityLevel {
    Supported,
    Partial,
    Unsupported,
}

/// Why an extension is marked `Unsupported`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedCause {
    /// Background script declares a fatal missing API (`readingList`, `tabGroups`, `gcm`, etc.).
    Startup,
    /// Manifest V2 extension refused by Chromium 156.
    ManifestV2,
    /// Required permission invokes a dangerous native Chromium capability not policed by our host
    /// (`debugger`, `proxy`). (`nativeMessaging`, `downloads`, and `management` are stripped from
    /// Chromium's C++ `PermissionsData` at load time and answered by inert stubs.)
    DisallowedPermission,
}

/// Compatibility classification for UI badges and review dialogs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionCompatibility {
    pub level: CompatibilityLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<UnsupportedCause>,
    #[serde(default)]
    pub missing: Vec<ExtensionFeature>,
}

/// Categories shown in the extension permission review, including host access, proxy and management
/// permissions, external connections, and web-accessible resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionAccess {
    AllSites,
    SomeSites,
    Cookies,
    Activity,
    Clipboard,
    Proxy,
    BlockRequests,
    ManageExtensions,
    ExternalConnect,
    WebAccessible,
}

/// Reviewed permission & host grant snapshot stored with an approved install.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedGrants {
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub externally_connectable: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub web_accessible_resources: Vec<String>,
}

/// Summary of an installed extension for Settings › Browser › Extensions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub changed: bool,
    pub compatibility: ExtensionCompatibility,
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
}

/// An extension discovered in another installed Chromium browser profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserExtensionCandidate {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub installed: bool,
    pub compatibility: ExtensionCompatibility,
    #[serde(default)]
    pub access: Vec<ExtensionAccess>,
}

/// Review payload presented to the user before approving an install or update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallReview {
    pub unsupported: bool,
    pub token: String,
    pub id: String,
    pub source: ExtensionSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<StoreKind>,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    pub compatibility: ExtensionCompatibility,
    pub grants: ReviewedGrants,
    pub sites: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<ReviewedGrants>,
}

/// Failure codes for extension installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallFailure {
    Manifest,
    Download,
    Load,
    Collision,
    Expired,
    Downgrade,
}

/// Result of staging or approving an extension install.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InstallResult {
    Installed { extension: Box<ProfileExtension> },
    Review(Box<InstallReview>),
    Failed { reason: InstallFailure, message: Option<String> },
}

/// Verified startup specification passed to `opencode-browser-engine --extension <id>:<sha256>:<dir>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedStartupSpec {
    pub id: String,
    pub sha256: String,
    pub dir: String,
}

impl VerifiedStartupSpec {
    pub fn cli_arg(&self) -> String {
        format!("{}:{}:{}", self.id, self.sha256, self.dir)
    }
}
