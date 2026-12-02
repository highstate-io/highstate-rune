//! Legacy internal links must not be handed to the system browser.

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
    if href.starts_with(ARTIFACT_ROUTE) {
        return true;
    }
    let (Some(server), Some(link)) = (
        crate::destination_origin(server_url),
        crate::destination_origin(href),
    ) else {
        return false;
    };
    fn path(url: &str) -> &str {
        url.trim()
            .split_once("://")
            .and_then(|(_, rest)| rest.find('/').map(|i| &rest[i..]))
            .unwrap_or("")
            .split(['?', '#'])
            .next()
            .unwrap_or("")
    }
    server.eq_ignore_ascii_case(&link)
        && path(href).starts_with(&format!(
            "{}{ARTIFACT_ROUTE}",
            path(server_url).trim_end_matches('/')
        ))
}
