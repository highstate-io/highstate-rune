//! URL and local-path policy for system links and file viewers.

#![cfg_attr(target_arch = "wasm32", forbid(unsafe_code))]
#![cfg_attr(not(target_arch = "wasm32"), deny(unsafe_code))]

mod app_links;
mod local_fs;
mod local_path;
mod osc8_display;
pub mod preview;
mod workspace_root;
pub use app_links::{
    AppSchemeAction, AppSchemeSource, classify_app_link, is_confirmed_app_scheme_url,
    is_page_only_app_scheme, is_safe_os_external_url, is_strict_rfc3986_uri,
};
pub use local_fs::{
    LocalPathError, VerifiedLocalPath, is_local_fixed_drive, is_macos_bundle, resolve_local_root,
    reveal_in_file_manager, verify_local_path, verify_within_root,
};
pub use local_path::{
    is_allowed_local_reparse_tag, is_clsid_folder_name, is_macos_bundle_path, is_raw_unc_href,
    is_unc_or_device_path, is_unc_or_device_path_for, is_unix_autofs_path, safe_local_reveal_path,
};
pub use osc8_display::{Osc8Display, format_osc8_target, osc8_needs_confirm};
pub use workspace_root::{
    is_safe_local_workspace_root, is_safe_workspace_root, resolve_local_home,
    resolve_safe_local_workspace_root,
};
use workspace_root::path_within_root;

/// Origin of an allowed `http:` or `https:` destination without credentials.
pub fn destination_origin(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let (scheme, rest) = split_http_scheme(trimmed)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty()
        || authority.contains('\\')
        || authority.contains('@')
        || authority.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let host_port = parse_host_port(authority)?;
    Some(format!("{scheme}://{host_port}"))
}

/// Whether an HTTP(S) authority contains user information followed by a valid host and optional port.
pub fn is_http_with_credentials(input: &str) -> bool {
    let trimmed = input.trim();
    let Some((_, rest)) = split_http_scheme(trimmed) else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((_, host_port)) = authority.rsplit_once('@') else { return false };
    parse_host_port(host_port).is_some()
}

pub fn is_file_scheme(input: &str) -> bool {
    let trimmed = input.trim();
    trimmed.len() >= 5 && trimmed.as_bytes()[..5].eq_ignore_ascii_case(b"file:")
}

/// Whether `stem` (the part before the first `.`, ignoring trailing spaces) is a reserved Windows
/// DOS device name, including the superscript port forms `COM¹`–`COM³` and `LPT¹`–`LPT³`.
pub fn is_windows_device_name(stem: &str) -> bool {
    let trimmed = stem.trim_end();
    let mut chars = trimmed.chars();
    let prefix: String = chars.by_ref().take(3).map(|c| c.to_ascii_lowercase()).collect();
    if matches!(prefix.as_str(), "com" | "lpt")
        && let Some(digit) = chars.next()
        && chars.next().is_none()
        && matches!(digit, '0'..='9' | '\u{00B9}' | '\u{00B2}' | '\u{00B3}')
    {
        return true;
    }
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "con" | "conin$" | "conout$" | "prn" | "aux" | "nul"
    )
}

/// Decode a `file://` URL with an empty host and a single leading slash in its raw path.
/// Ignore the query and fragment. Reject encoded separators, malformed escapes, invalid UTF-8,
/// and control characters. Resolve dot components lexically; reject invalid platform paths
/// and attempts to go above the root.
pub fn local_file_path(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() < 8 || !trimmed.as_bytes()[..7].eq_ignore_ascii_case(b"file://") {
        return None;
    }
    let after = &trimmed[7..];
    let raw_path = after.split(['?', '#']).next().unwrap_or(after);
    // Empty authority requires a single leading slash (`file:///...`); reject `file://host/...` and `file:////unc/...`.
    if !raw_path.starts_with('/') || raw_path.starts_with("//") {
        return None;
    }
    if contains_escaped_sep_or_nul(raw_path) {
        return None;
    }
    let decoded = percent_decode(raw_path)?;
    if decoded.chars().any(char::is_control) {
        return None;
    }
    let normalized = decoded.replace('\\', "/");
    if cfg!(windows) {
        resolve_windows_file_path(&normalized)
    } else {
        resolve_unix_file_path(&normalized)
    }
}

/// Whether a local file URL names a safe workspace root or a path beneath it. On native
/// platforms, check existing path components against the physical root without following
/// symlinks or junctions; the target need not exist. On wasm32 the check is lexical only.
pub fn file_url_within(input: &str, roots: &[String]) -> bool {
    if roots.is_empty() {
        return false;
    }
    let Some(target) = local_file_path(input) else { return false };
    roots.iter().any(|root| path_within_root(&target, root))
}

mod network;
pub use network::{
    is_local_or_loopback_host, is_public_http_url, is_public_ip, is_public_ipv4, is_public_ipv6,
    loopback_host,
};

fn split_http_scheme(input: &str) -> Option<(&'static str, &str)> {
    if input.len() >= 7 && input.as_bytes()[..7].eq_ignore_ascii_case(b"http://") {
        return Some(("http", &input[7..]));
    }
    if input.len() >= 8 && input.as_bytes()[..8].eq_ignore_ascii_case(b"https://") {
        return Some(("https", &input[8..]));
    }
    None
}

fn parse_host_port(authority: &str) -> Option<String> {
    if authority.starts_with('[') {
        let end = authority.find(']')?;
        let ipv6 = &authority[1..end];
        if ipv6.is_empty() || !ipv6.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
            return None;
        }
        let tail = &authority[end + 1..];
        if tail.is_empty() {
            return Some(authority[..=end].to_ascii_lowercase());
        }
        let port_str = tail.strip_prefix(':')?;
        let port: u16 = port_str.parse().ok()?;
        return Some(format!("[{}]:{port}", ipv6.to_ascii_lowercase()));
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, "")) => (h, None),
        Some((h, p)) => (h, Some(p.parse::<u16>().ok()?)),
        None => (authority, None),
    };
    if host.is_empty() || host.contains(':') || host.chars().any(|c| matches!(c, '/' | '\\' | '?' | '#' | '@' | '[' | ']') || c.is_whitespace() || c.is_control()) {
        return None;
    }
    match port {
        Some(p) => Some(format!("{}:{p}", host.to_ascii_lowercase())),
        None => Some(host.to_ascii_lowercase()),
    }
}

fn contains_escaped_sep_or_nul(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'%' {
            let pair = [bytes[i + 1].to_ascii_lowercase(), bytes[i + 2].to_ascii_lowercase()];
            if matches!(&pair, b"2f" | b"5c" | b"00") {
                return true;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    false
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn resolve_windows_file_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'/' || !bytes[1].is_ascii_alphabetic() || bytes[2] != b':' {
        return None;
    }
    if bytes.len() > 3 && bytes[3] != b'/' {
        return None;
    }
    let drive = bytes[1] as char;
    let rest = if bytes.len() > 3 { &path[4..] } else { "" };
    let mut stack: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop()?;
            continue;
        }
        if !valid_windows_segment(seg) {
            return None;
        }
        stack.push(seg);
    }
    if stack.is_empty() {
        Some(format!("{drive}:"))
    } else {
        Some(format!("{drive}:/{}", stack.join("/")))
    }
}

fn valid_windows_segment(seg: &str) -> bool {
    if seg.contains(':') || seg.ends_with('.') || seg.ends_with(' ') {
        return false;
    }
    let stem = seg.split('.').next().unwrap_or(seg);
    !is_windows_device_name(stem)
}

fn resolve_unix_file_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let mut stack: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop()?;
            continue;
        }
        stack.push(seg);
    }
    Some(format!("/{}", stack.join("/")))
}
