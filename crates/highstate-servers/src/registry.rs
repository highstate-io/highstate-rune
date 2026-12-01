//! The servers the app knows, as plain values:
//! each [`ServerConn`]'s key, endpoint and credentials, which of them is this computer's, the
//! names lists show, and how the provided and saved lists merge into the ones Home shows.

use highstate_kit::servers::key::{ServerKey, normalize_server_url};
pub use highstate_kit::servers::{HttpBase, loopback_origin};
use serde_json::{Value, json};

use crate::plugin_server::PluginStatus;

/// A connection to the app's sidecar, a server added by address, or a plugin server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ServerConn {
    /// The app's own local service.
    Sidecar { http: HttpBase, display_name: Option<String>, label: Option<String> },
    /// A server added by URL. See [`http_to_json`] for its saved representation.
    Http { http: HttpBase, auth_token: Option<bool>, display_name: Option<String>, label: Option<String> },
    /// A server whose plugin reports its status and supplies its endpoint when ready.
    Plugin { key: ServerKey, plugin: String, status: PluginStatus, managed: bool, display_name: Option<String>, label: Option<String> },
}

impl ServerConn {
    pub fn http_server(url: &str) -> Option<ServerConn> {
        Some(ServerConn::Http { http: HttpBase::new(normalize_server_url(url)?), auth_token: None, display_name: None, label: None })
    }

    /// Return the fixed sidecar key, the HTTP endpoint's URL, or the plugin's supplied key.
    pub fn key(&self) -> ServerKey {
        match self {
            ServerConn::Sidecar { .. } => ServerKey::sidecar(),
            ServerConn::Http { http, .. } => ServerKey::new(&http.url),
            ServerConn::Plugin { key, .. } => key.clone(),
        }
    }

    /// True only for the app's sidecar.
    pub fn builtin(&self) -> bool {
        matches!(self, ServerConn::Sidecar { .. })
    }

    /// Return the HTTP endpoint, or `None` if the plugin has not reported the server ready.
    pub fn http(&self) -> Option<&HttpBase> {
        match self {
            ServerConn::Sidecar { http, .. } | ServerConn::Http { http, .. } => Some(http),
            ServerConn::Plugin { status: PluginStatus::Ready { http }, .. } => Some(http),
            ServerConn::Plugin { .. } => None,
        }
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            ServerConn::Sidecar { display_name, .. } | ServerConn::Http { display_name, .. } | ServerConn::Plugin { display_name, .. } => display_name.as_deref(),
        }
    }

    /// The badge a row shows beside the name (`WSL`, `SSH`).
    pub fn label(&self) -> Option<&str> {
        match self {
            ServerConn::Sidecar { label, .. } | ServerConn::Http { label, .. } | ServerConn::Plugin { label, .. } => label.as_deref(),
        }
    }

    /// The plugin re-resolves the endpoint (a tunnel), so the connection may drop and return.
    pub fn managed(&self) -> bool {
        matches!(self, ServerConn::Plugin { managed: true, .. })
    }

    /// The sidecar is always local. An HTTP connection is local only if its URL and the
    /// app's own URL both have a [`loopback_origin`] with the same scheme and port.
    /// Plugin connections are never classified as local here.
    pub fn local(&self, own_url: Option<&str>) -> bool {
        if self.builtin() {
            return true;
        }
        let (ServerConn::Http { http, .. }, Some(own)) = (self, own_url) else { return false };
        loopback_origin(&http.url).is_some_and(|origin| Some(origin) == loopback_origin(own))
    }

    /// Separate the credentials identifying a controller from those used to probe its endpoint.
    pub fn credentials(&self) -> Credentials {
        match self {
            ServerConn::Plugin { status, .. } => Credentials { controller: String::new(), auth: status.http().map(HttpBase::credentials) },
            ServerConn::Http { http, .. } => Credentials { controller: http.credentials(), auth: Some(http.credentials()) },
            ServerConn::Sidecar { http, .. } => Credentials { controller: String::new(), auth: Some(http.credentials()) },
        }
    }
}

/// What a server's controller is bound to. An HTTP controller keeps the endpoint it started with
/// (`controller` is its credentials), so new credentials need a new one; the sidecar and contributed
/// servers move their transport in place (`controller` is empty). `auth` is what health checks probe;
/// None while a plugin server isn't ready.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Credentials {
    pub controller: String,
    pub auth: Option<String>,
}

/// Use the display name unless ignored or absent. Otherwise use the endpoint URL without
/// its HTTP(S) prefix or trailing slashes, or an empty string if no endpoint is ready.
pub fn server_name(conn: &ServerConn, ignore_display_name: bool) -> String {
    if let Some(name) = conn.display_name().filter(|_| !ignore_display_name) {
        return name.to_owned();
    }
    let url = conn.http().map(|h| h.url.as_str()).unwrap_or("");
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_owned()
}

/// Label for switchers and titles. A custom name takes precedence. Otherwise this computer's
/// server uses its reported hostname or `this_computer`; other servers use their address.
pub fn server_label(conn: &ServerConn, current: bool, hostname: Option<&str>, this_computer: &str) -> String {
    if let Some(name) = conn.display_name() {
        return name.to_owned();
    }
    if current {
        return hostname.filter(|h| !h.is_empty()).unwrap_or(this_computer).to_owned();
    }
    server_name(conn, false)
}

/// Return a list-row label for another server when at least two servers are listed.
pub fn server_tag(all: usize, current: bool, label: impl FnOnce() -> String) -> Option<String> {
    (all >= 2 && !current).then(label)
}

/// Show `this_computer` beside the app's own server unless its label already matches.
pub fn server_hint(current: bool, label: &str, this_computer: &str) -> Option<String> {
    (current && label != this_computer).then(|| this_computer.to_owned())
}

/// Keep provided servers in input order. Merge saved entries by key and append new keys.
pub fn resolve_server_list(provided: &[ServerConn], stored: &[ServerConn]) -> Vec<ServerConn> {
    let mut list: Vec<ServerConn> = Vec::new();
    for conn in provided {
        match list.iter_mut().find(|c| c.key() == conn.key()) {
            Some(slot) => *slot = conn.clone(),
            None => list.push(conn.clone()),
        }
    }
    for conn in stored {
        match list.iter_mut().find(|c| c.key() == conn.key()) {
            Some(slot) => *slot = overlay(slot, conn),
            None => list.push(conn.clone()),
        }
    }
    list
}

/// A saved HTTP entry inherits the existing password, display name, and label when absent.
fn overlay(existing: &ServerConn, stored: &ServerConn) -> ServerConn {
    let ServerConn::Http { http, auth_token, display_name, label } = stored else { return stored.clone() };
    let base = existing.http().cloned().unwrap_or_default();
    let http = HttpBase { url: http.url.clone(), password: http.password.clone().or(base.password) };
    let display_name = display_name.clone().or_else(|| existing.display_name().map(str::to_owned));
    let label = label.clone().or_else(|| existing.label().map(str::to_owned));
    ServerConn::Http { http, auth_token: *auth_token, display_name, label }
}

/// A saved HTTP server can be removed only if no source provides its key.
pub fn can_remove_server(key: &ServerKey, provided: &[ServerConn], stored: &[ServerConn]) -> bool {
    if provided.iter().any(|c| c.key() == *key) {
        return false;
    }
    stored.iter().any(|c| matches!(c, ServerConn::Http { http, .. } if http.url == key.as_str()))
}

/// Return visible servers. If all are hidden, show the sidecar or, failing that, the first entry.
pub fn resolve_visible_servers(servers: &[ServerConn], hidden: impl Fn(&ServerKey) -> bool) -> Vec<ServerConn> {
    let visible: Vec<ServerConn> = servers.iter().filter(|c| !hidden(&c.key())).cloned().collect();
    if !visible.is_empty() || servers.is_empty() {
        return visible;
    }
    vec![servers.iter().find(|c| c.builtin()).unwrap_or(&servers[0]).clone()]
}

/// Read a saved HTTP entry, normalizing its URL. Also accept older entries stored as a URL
/// string or as an object with top-level `url` and optional `password`.
pub fn http_from_json(v: &Value) -> Option<ServerConn> {
    if let Some(url) = v.as_str() {
        return ServerConn::http_server(url);
    }
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let http = if v.get("http").is_some() { &v["http"] } else { v };
    let url = normalize_server_url(http["url"].as_str()?)?;
    let http = HttpBase { url, password: text(&http["password"]) };
    Some(ServerConn::Http { http, auth_token: v["authToken"].as_bool(), display_name: text(&v["displayName"]), label: text(&v["label"]) })
}

/// Write an HTTP entry as `{"type":"http","http":{"url":…}}`, with optional `http.password`.
/// Include `authToken`, `displayName`, and `label` at the top level when present. Skip other variants.
pub fn http_to_json(conn: &ServerConn) -> Option<Value> {
    let ServerConn::Http { http, auth_token, display_name, label } = conn else { return None };
    let mut base = json!({ "url": http.url });
    if let Some(p) = &http.password {
        base["password"] = json!(p);
    }
    let mut v = json!({ "type": "http", "http": base });
    if let Some(t) = auth_token {
        v["authToken"] = json!(t);
    }
    if let Some(n) = display_name {
        v["displayName"] = json!(n);
    }
    if let Some(l) = label {
        v["label"] = json!(l);
    }
    Some(v)
}
