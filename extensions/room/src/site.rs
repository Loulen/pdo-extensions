//! The remote sites the Écran partagé shows, in a frame. Many refuse it, and the
//! browser does not tell the page: the site's own headers are read first.

use std::sync::Arc;
use std::time::Duration;

use pdo_extension_kit::axum::http::{header, HeaderMap};
use url::{Host, Url};

/// What a site answered to a request, its redirections not followed.
pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
}

/// How the headers of an address are read; `Err` says why they could not be.
pub type Ask = Arc<dyn Fn(&Url) -> Result<Answer, String> + Send + Sync>;

const TIMEOUT: Duration = Duration::from_secs(15);
const REDIRECTIONS_MAX: usize = 10;

/// The address `text` names, `https://` when it does not say; `None` when it is
/// none.
pub fn address(text: &str) -> Option<Url> {
    let url = if text.contains("://") {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    };
    let url = url.ok()?;
    let named = url.domain().is_none_or(|name| name.contains('.')) || is_this_machine(&url);
    (url.has_host() && named).then_some(url)
}

/// Checks that a browser on the page of `pdo` (its public address) will show
/// `site` in a frame; otherwise why, for Claude to tell people.
pub fn check(site: &Url, pdo: &Url, ask: &Ask) -> Result<(), String> {
    let mut url = site.clone();
    for _ in 0..=REDIRECTIONS_MAX {
        acceptable(&url, pdo)?;
        let host = url.host_str().unwrap_or_default().to_string();
        let answer = ask(&url).map_err(|why| format!("{host} could not be reached: {why}."))?;
        if let Some(next) = redirection(&url, &answer) {
            url = next;
            continue;
        }
        if let Some(header) = refusal(&answer.headers, pdo) {
            return Err(format!(
                "{host} refuses to be shown inside another page ({header}). Say so, and offer \
                 what works instead: a screenshot of it, in a page you write with the image \
                 inlined as a data: URL, or the link for each person to open: {site}"
            ));
        }
        return match answer.status {
            404 | 410 | 500..=599 => {
                Err(format!("{host} answered with the error {}.", answer.status))
            }
            _ => Ok(()),
        };
    }
    Err(format!("{site} redirects too many times."))
}

/// The rules an address follows whatever it answers.
fn acceptable(url: &Url, pdo: &Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!(
            "{url} is not a site: its address must start with https://."
        ));
    }
    if url.origin() == pdo.origin() {
        return Err(format!(
            "{url} is an address of this PDO: show one of its screens by its link \
             (#/ext/…, #/runs/… or #/pages/…)."
        ));
    }
    if is_this_machine(url) {
        return Err(format!(
            "{url} is on this machine, and each person's browser would look for it on their own. \
             Mount the app as a page of PDO instead (`pdo page mount <name> --port <port>`), then \
             show its link, #/pages/<name>."
        ));
    }
    if url.scheme() == "http" && pdo.scheme() == "https" {
        return Err(format!(
            "{url} is not in HTTPS and this PDO is: browsers refuse to show the one inside the \
             other. Try its https:// address."
        ));
    }
    Ok(())
}

fn is_this_machine(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(Host::Ipv6(ip)) => {
            let v4 = ip.to_ipv4_mapped();
            ip.is_loopback()
                || ip.is_unspecified()
                || v4.is_some_and(|ip| ip.is_loopback() || ip.is_unspecified())
        }
        None => false,
    }
}

fn redirection(url: &Url, answer: &Answer) -> Option<Url> {
    if !matches!(answer.status, 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let location = answer.headers.get(header::LOCATION)?.to_str().ok()?;
    url.join(location).ok()
}

/// The header by which a site refuses to be in a frame of `pdo`, as a browser
/// reads it: `frame-ancestors` first, and only without it `X-Frame-Options`.
fn refusal(headers: &HeaderMap, pdo: &Url) -> Option<String> {
    let policies = values(headers, header::CONTENT_SECURITY_POLICY);
    let ancestors: Vec<Vec<&str>> = policies.iter().filter_map(|p| frame_ancestors(p)).collect();
    if !ancestors.is_empty() {
        return ancestors
            .into_iter()
            .find(|sources| !sources.iter().any(|source| allows(source, pdo)))
            .map(|sources| {
                let sources = match sources.as_slice() {
                    [] => "'none'".to_string(),
                    [first] => first.to_string(),
                    [first, ..] => format!("{first} …"),
                };
                format!("Content-Security-Policy: frame-ancestors {sources}")
            });
    }
    values(headers, header::X_FRAME_OPTIONS)
        .into_iter()
        .find(|option| ["deny", "sameorigin"].contains(&option.to_ascii_lowercase().as_str()))
        .map(|option| format!("X-Frame-Options: {option}"))
}

/// The values of a header that takes a list, sent once or several times.
fn values(headers: &HeaderMap, name: header::HeaderName) -> Vec<String> {
    headers
        .get_all(name)
        .iter()
        .flat_map(|value| {
            let text = String::from_utf8_lossy(value.as_bytes()).into_owned();
            text.split(',')
                .map(|one| one.trim().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn frame_ancestors(policy: &str) -> Option<Vec<&str>> {
    policy.split(';').find_map(|directive| {
        let mut words = directive.split_ascii_whitespace();
        let name = words.next()?;
        name.eq_ignore_ascii_case("frame-ancestors")
            .then(|| words.collect())
    })
}

/// Whether the source `source` of a `frame-ancestors` names `pdo`.
fn allows(source: &str, pdo: &Url) -> bool {
    let source = source.to_ascii_lowercase();
    if source == "*" {
        return true;
    }
    // `'none'`, and `'self'`: the site is never at the origin of PDO.
    if source.starts_with('\'') {
        return false;
    }
    let (scheme, rest) = match source.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => match source.strip_suffix(':') {
            Some(scheme) => return scheme_allows(scheme, pdo),
            None => ("https", source.as_str()),
        },
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, Some(port)),
        _ => (authority, None),
    };
    let mine = pdo.host_str().unwrap_or_default();
    let host_allows = match host.strip_prefix('*') {
        Some("") => true,
        Some(suffix) => mine.ends_with(suffix),
        None => host == mine,
    };
    let port_allows = match port {
        Some("*") => true,
        Some(port) => pdo
            .port_or_known_default()
            .is_some_and(|p| p.to_string() == port),
        None => pdo.port().is_none(),
    };
    scheme_allows(scheme, pdo) && host_allows && port_allows
}

fn scheme_allows(scheme: &str, pdo: &Url) -> bool {
    scheme == pdo.scheme() || (scheme == "http" && pdo.scheme() == "https")
}

/// Asks the site itself, as a browser that opens the address would.
pub fn over_the_network() -> Ask {
    use ureq::tls::{RootCerts, TlsConfig};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(TIMEOUT))
        .user_agent("Mozilla/5.0 (compatible; PDO Room)")
        .accept("text/html,application/xhtml+xml,*/*;q=0.8")
        .tls_config(
            TlsConfig::builder()
                // The certificates this machine trusts, a company's included.
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    Arc::new(move |url| {
        let answer = agent.get(url.as_str()).call().map_err(|e| match e {
            ureq::Error::HostNotFound => "no site has this name".to_string(),
            ureq::Error::Timeout(_) => "it did not answer in time".to_string(),
            other => other.to_string(),
        })?;
        Ok(Answer {
            status: answer.status().as_u16(),
            headers: answer.headers().clone(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn headers(of: &[(&'static str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in of {
            headers.append(*name, value.parse().unwrap());
        }
        headers
    }

    #[test]
    fn an_address_is_recognised_with_or_without_its_scheme() {
        assert_eq!(
            address("fr.wikipedia.org/wiki/WebRTC").unwrap().as_str(),
            "https://fr.wikipedia.org/wiki/WebRTC"
        );
        assert_eq!(address("http://example.org").unwrap().scheme(), "http");
        assert_eq!(address("localhost:3000").unwrap().port(), Some(3000));
        for text in ["", "ROOM-7", "a page", "#/settings", "https://"] {
            assert_eq!(address(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_address_of_this_machine_is_refused_however_it_is_written() {
        let pdo = url("http://pdo.example:5272");
        for text in [
            "http://localhost:3000/a",
            "https://app.localhost",
            "http://LOCALHOST.",
            "http://127.0.0.1:8080",
            "http://127.1",
            "http://2130706433/",
            "http://0.0.0.0:3000",
            "http://[::1]:3000",
            "http://[::ffff:127.0.0.1]",
        ] {
            let why = acceptable(&url(text), &pdo).unwrap_err();
            assert!(why.contains("pdo page mount"), "{text}: {why}");
        }
        assert!(acceptable(&url("http://192.168.1.5:3000"), &pdo).is_ok());
    }

    #[test]
    fn http_is_refused_on_a_pdo_in_https_alone() {
        let site = url("http://example.org");
        assert!(acceptable(&site, &url("http://pdo.example")).is_ok());
        let why = acceptable(&site, &url("https://pdo.example")).unwrap_err();
        assert!(why.contains("not in HTTPS"), "{why}");
        assert!(acceptable(&url("ftp://example.org"), &url("http://pdo.example")).is_err());
    }

    #[test]
    fn pdo_itself_is_no_site() {
        let pdo = url("https://pdo.example");
        let why = acceptable(&url("https://pdo.example/runs/1/review"), &pdo).unwrap_err();
        assert!(why.contains("by its link"), "{why}");
    }

    #[test]
    fn a_refusal_is_read_as_a_browser_does() {
        let pdo = url("https://pdo.example.org:8443");
        let refused = |of: &[(&'static str, &str)]| refusal(&headers(of), &pdo);
        const CSP: &str = "content-security-policy";
        const XFO: &str = "x-frame-options";
        for of in [
            [(XFO, "DENY")],
            [(XFO, "SameOrigin")],
            [(XFO, "sameorigin, sameorigin")],
            [(CSP, "default-src *; Frame-Ancestors 'none'")],
            [(CSP, "frame-ancestors 'self' https://other.org")],
            [(CSP, "frame-ancestors")],
            // Another port, another host, one policy of two.
            [(CSP, "frame-ancestors https://pdo.example.org")],
            [(CSP, "frame-ancestors https://*.pdo.example.org:*")],
            [(CSP, "frame-ancestors *, frame-ancestors 'self'")],
        ] {
            assert!(refused(&of).is_some(), "{of:?}");
        }
        for of in [
            vec![],
            vec![(XFO, "ALLOW-FROM https://other.org")],
            vec![(CSP, "default-src 'none'")],
            vec![(
                "content-security-policy-report-only",
                "frame-ancestors 'none'",
            )],
            vec![(CSP, "frame-ancestors *")],
            vec![(CSP, "frame-ancestors https:")],
            vec![(CSP, "frame-ancestors 'self' *.example.org:8443")],
            vec![(CSP, "frame-ancestors http://pdo.example.org:*")],
            // The policy alone counts when both are there.
            vec![(XFO, "DENY"), (CSP, "frame-ancestors https:")],
        ] {
            assert_eq!(refused(&of), None, "{of:?}");
        }
    }

    #[test]
    fn the_headers_come_from_the_site_and_its_redirections_are_not_followed() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let site = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let read = socket.read(&mut request).unwrap();
            let answer = "HTTP/1.1 302 Found\r\nLocation: /b\r\nX-Frame-Options: DENY\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            socket.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        let answer = over_the_network()(&url(&format!("http://{address}/a"))).unwrap();
        assert_eq!(answer.status, 302);
        assert_eq!(answer.headers["x-frame-options"], "DENY");
        assert!(site.join().unwrap().starts_with("GET /a HTTP/1.1\r\n"));
    }
}
