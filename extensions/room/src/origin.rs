//! Where a WebSocket comes from: no browser applies CORS to one, so a page of
//! another site could open one with the person's session, and send or hear
//! sound. The core refuses it already, for every extension; Room, which carries
//! voices, does not rely on it alone.
//!
//! By the same rule: the browser says it in `Sec-Fetch-Site`, or only in
//! `Origin`. A request with neither is no browser's.

use pdo_extension_kit::axum::http::{header, HeaderMap};
use url::Url;

/// The other origins the operator trusts, as the core reads them.
const TRUSTED: &str = "PDO_ALLOWED_WS_ORIGINS";

/// Whether a request with `headers` comes from a page of another site than the
/// PDO people open at `public_url`.
pub fn is_foreign(headers: &HeaderMap, public_url: &Url) -> bool {
    let trusted = std::env::var(TRUSTED).unwrap_or_default();
    let trusted = trusted.split(',').map(str::trim).filter(|o| !o.is_empty());
    foreign(headers, public_url, trusted)
}

fn foreign<'a>(
    headers: &HeaderMap,
    public_url: &Url,
    mut trusted: impl Iterator<Item = &'a str>,
) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let origin = text(header::ORIGIN).map(|origin| origin.trim_end_matches('/'));
    if let Some(origin) = origin {
        let is = |own: &str| own.trim_end_matches('/').eq_ignore_ascii_case(origin);
        let host = text(header::HOST).unwrap_or_default();
        if is(&public_url.origin().ascii_serialization())
            || ["http", "https"]
                .iter()
                .any(|s| is(&format!("{s}://{host}")))
            || trusted.any(is)
        {
            return false;
        }
    }
    match text(header::HeaderName::from_static("sec-fetch-site")) {
        Some(site) => !matches!(site, "same-origin" | "none"),
        None => origin.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_of_pdo_or_no_page_at_all_is_at_home() {
        let public = Url::parse("https://pdo.example.net/").unwrap();
        for (site, origin, is) in [
            (None, None, false),
            (Some("same-origin"), None, false),
            (Some("cross-site"), None, true),
            (Some("same-site"), Some("https://app.example.net"), true),
            (None, Some("https://evil.example"), true),
            (None, Some("null"), true),
            (None, Some("https://pdo.example.net"), false),
            (None, Some("http://localhost:5272"), false),
            (Some("cross-site"), Some("https://trusted.example"), false),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, "localhost:5272".parse().unwrap());
            if let Some(site) = site {
                headers.insert("sec-fetch-site", site.parse().unwrap());
            }
            if let Some(origin) = origin {
                headers.insert(header::ORIGIN, origin.parse().unwrap());
            }
            let trusted = ["https://trusted.example"].into_iter();
            assert_eq!(
                foreign(&headers, &public, trusted),
                is,
                "{site:?} {origin:?}"
            );
        }
    }
}
