//! Legacy internal links must not be handed to the system browser.

use url::Url;

const ARTIFACT_ROUTE: &str = "/api/experimental/artifacts/";

pub fn is_preview_scheme(input: &str) -> bool {
    let t = input.trim();
    t.len() >= 11 && t.as_bytes()[..11].eq_ignore_ascii_case(b"oc-preview:")
}

pub fn is_workspace_scheme(input: &str) -> bool {
    let t = input.trim();
    t.len() >= 10 && t.as_bytes()[..10].eq_ignore_ascii_case(b"workspace:")
}

pub fn is_artifact_scheme(input: &str) -> bool {
    let t = input.trim();
    t.len() >= 9 && t.as_bytes()[..9].eq_ignore_ascii_case(b"artifact:")
}

/// Recognize the artifact route on this server (including a server under a path prefix).
pub fn is_artifact_link(href: &str, server_url: &str) -> bool {
    let href = href.trim();
    if href.starts_with(ARTIFACT_ROUTE) {
        return true;
    }
    let (Some(server), Some(link)) = (http_url(server_url), http_url(href)) else {
        return false;
    };
    server.origin() == link.origin()
        && link
            .path()
            .strip_prefix(server.path().trim_end_matches('/'))
            .is_some_and(|path| path.starts_with(ARTIFACT_ROUTE))
}

fn http_url(input: &str) -> Option<Url> {
    // Keep the existing credential-free HTTP(S) gate before normalizing for comparison.
    crate::destination_origin(input)?;
    Url::parse(input.trim()).ok()
}
