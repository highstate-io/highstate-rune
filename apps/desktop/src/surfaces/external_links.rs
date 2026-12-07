//! External link routing for the native and browser shells.
use crate::{App, servers::runtime};
use browser_policy::{
    AppSchemeAction, classify_app_link, destination_origin, is_file_scheme, is_http_with_credentials,
};
use highstate_kit::servers::ServerKey;
use rune::Tx;
use url::Url;

const ARTIFACT_ROUTE: &str = "/api/experimental/artifacts/";

fn is_root_relative(href: &str) -> bool {
    href.strip_prefix('/').is_some_and(|path| !path.starts_with(['/', '\\']))
}

impl App {
    pub(crate) fn link_server(&self, sid: Option<&str>) -> ServerKey {
        // The visible session's route identifies its server even if a parked tab shares its ID.
        if let crate::Route::Session { id, server } = &*self.route
            && sid == Some(id.as_str())
        {
            return server.clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let owner = sid.and_then(|id| runtime::session_server_key(self, id));
        #[cfg(target_arch = "wasm32")]
        let owner = self.tabs
            .iter()
            .find(|tab| tab.kind == crate::tabs::TabKind::Session && sid == Some(tab.id.as_str()))
            .map(|tab| tab.server.clone());
        owner.unwrap_or_else(|| runtime::active(self).clone())
    }

    /// Catch artifact URLs without a scheme before they can be classified as files.
    pub(crate) fn is_root_relative_artifact_link(&self, sid: Option<&str>, href: &str) -> bool {
        let href = href.trim();
        is_root_relative(href) && self.is_server_artifact_link(sid, href)
    }

    pub(crate) fn is_server_artifact_link(&self, sid: Option<&str>, href: &str) -> bool {
        let href = href.trim();
        // Keep recognizing the unmounted route even without a known server.
        (is_root_relative(href) && Url::parse(&format!("https://localhost{href}"))
            .is_ok_and(|url| url.path().starts_with(ARTIFACT_ROUTE)))
            || ((is_root_relative(href) || destination_origin(href).is_some())
                && self.is_artifact_for_server(&self.link_server(sid), href))
    }

    /// `href` is a root-relative reference or a validated absolute HTTP(S) URL.
    fn is_artifact_for_server(&self, key: &ServerKey, href: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let live = runtime::live_server_for_key(self, key);
        #[cfg(target_arch = "wasm32")]
        let live = match &*self.source {
            crate::Source::Live { server, .. } if key == runtime::active(self) => Some(server.clone()),
            _ => None,
        };
        let server = live.or_else(|| {
            runtime::listed().into_iter().find(|entry| &entry.key == key).map(|entry| entry.server)
        });
        let base = server.as_ref().map_or_else(|| key.as_str(), |server| server.base.as_str());
        let Ok(base) = Url::parse(base) else { return false };
        let Ok(link) = base.join(href) else { return false };
        base.origin() == link.origin()
            && link.path().strip_prefix(base.path().trim_end_matches('/'))
                .is_some_and(|path| path.starts_with(ARTIFACT_ROUTE))
    }

    pub(crate) fn external_url_allowed_for_session(&self, sid: Option<&str>, url: &str) -> bool {
        let Some(origin) = destination_origin(url) else {
            return false;
        };
        let key = self.link_server(sid);
        if self.is_artifact_for_server(&key, url.trim()) {
            return false;
        }
        if cfg!(not(target_arch = "wasm32")) && !key.is_sidecar() {
            return url::Url::parse(&origin)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .is_some_and(|host| {
                    !browser_policy::is_local_or_loopback_host(host.trim_matches(['[', ']']))
                });
        }
        true
    }

    pub(crate) fn route_web_or_app_link(
        &mut self,
        sid: Option<&str>,
        href: &str,
        agent: bool,
        tx: &mut Tx,
    ) {
        let trimmed = href.trim();
        if agent
            || trimmed.is_empty()
            || is_file_scheme(trimmed)
            || browser_policy::preview::is_artifact_scheme(trimmed)
            || browser_policy::preview::is_preview_scheme(trimmed)
            || browser_policy::preview::is_workspace_scheme(trimmed)
            || self.is_root_relative_artifact_link(sid, trimmed)
        {
            return;
        }
        let is_http = trimmed
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
            || trimmed
                .get(..8)
                .is_some_and(|s| s.eq_ignore_ascii_case("https://"));
        if is_http {
            if is_http_with_credentials(trimmed) {
                crate::status_toast::fail(
                    self,
                    highstate_i18n::t!("plugin.browser.refused.credentials").to_owned(),
                    String::new(),
                );
                return;
            }
            if destination_origin(trimmed).is_none() {
                return;
            }
            if self.live() {
                if self.external_url_allowed_for_session(sid, trimmed) {
                    crate::open_in::open_external(tx, trimmed);
                } else {
                    crate::status_toast::fail(
                        self,
                        highstate_i18n::t!("rune.browser.menu.pageUnavailable").to_owned(),
                        String::new(),
                    );
                }
            }
            return;
        }

        // Non-HTTP(S) scheme: validate the ORIGINAL string without trimming away unsafe characters.
        match classify_app_link(href) {
            // Safe `mailto:` links open directly in the OS mail client, which displays every recipient in its compose window.
            Some(AppSchemeAction::Mail) => {
                if self.live() {
                    crate::open_in::open_external(tx, href);
                }
            }
            Some(AppSchemeAction::Copy) => {
                tx.copy(href.to_owned());
                crate::status_toast::say(
                    self,
                    highstate_i18n::t!("common.copied").to_owned(),
                    String::new(),
                );
            }
            None => {}
        }
    }
}
