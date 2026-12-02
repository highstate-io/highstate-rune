//! OS link routing for the desktop shell.
use crate::App;
use browser_policy::{
    AppSchemeAction, AppSchemeSource, classify_app_link, destination_origin, is_file_scheme,
    is_http_with_credentials,
};
use rune::Tx;

impl App {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn link_server(&self, sid: Option<&str>) -> highstate_kit::servers::ServerKey {
        sid.and_then(|id| crate::servers::runtime::server_for_session(self, id))
            .unwrap_or_else(|| crate::servers::runtime::active(self).clone())
    }

    pub(crate) fn external_url_allowed_for_session(&self, sid: Option<&str>, url: &str) -> bool {
        let Some(origin) = destination_origin(url) else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !self.link_server(sid).is_sidecar() {
            return url::Url::parse(&origin)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .is_some_and(|host| {
                    !browser_policy::is_local_or_loopback_host(host.trim_matches(['[', ']']))
                });
        }
        let _ = (sid, origin);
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
        {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(srv) =
            crate::servers::runtime::live_server_for_key(self, &self.link_server(sid))
            && browser_policy::preview::is_artifact_link(trimmed, &srv.base)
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
        match classify_app_link(href, AppSchemeSource::Conversation) {
            // Safe `mailto:` links open directly in the OS mail client, which displays every recipient in its compose window.
            Some(AppSchemeAction::Mail) => {
                if self.live() {
                    crate::open_in::open_external(tx, href);
                }
            }
            Some(AppSchemeAction::Open | AppSchemeAction::Copy) => {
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
