//! Which requests to answer.
//!
//! The server has no password, so a web page from anywhere, open in the
//! same browser, might try to play your game behind your back. Two checks
//! stop it:
//!
//! 1. **The name it was asked for by** (`Host`). A hostile website can
//!    point its own name at your machine ("DNS rebinding"), so the server
//!    answers only to names no public website can have.
//! 2. **The page that's asking** (`Origin`). Browsers say which page a
//!    command comes from; only the server's own pages may send them.

use axum::http::{HeaderMap, header};

/// Whether to answer a request with `headers`: asked for by a safe name,
/// and not from another website's page.
pub fn allows(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).map(|v| v.to_str().unwrap_or("?"));
    let Some(host) = text(header::HOST) else {
        return false;
    };
    let own_page = |origin: &str| {
        let address = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"));
        address.is_some_and(|a| a.eq_ignore_ascii_case(host))
    };
    is_private_name(host) && text(header::ORIGIN).is_none_or(own_page)
}

/// Whether `host` (a name or address, maybe with a port) can't be a public
/// website: an IP address, a bare name with no dots like `localhost` or a
/// machine's own name, or a Tailscale MagicDNS name (only Tailscale can
/// hand out names under `ts.net`).
fn is_private_name(host: &str) -> bool {
    // "[::1]:8080" is an IPv6 address with a port.
    if let Some(rest) = host.strip_prefix('[') {
        let address = rest.split(']').next().unwrap_or_default();
        return address.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let name = host.split(':').next().unwrap_or_default();
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let bare = !name.is_empty() && !name.contains('.');
    bare || name.ends_with(".ts.net") || name.parse::<std::net::Ipv4Addr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(host: Option<&str>, origin: Option<&str>) -> bool {
        let mut headers = HeaderMap::new();
        if let Some(host) = host {
            headers.insert(header::HOST, host.parse().unwrap());
        }
        if let Some(origin) = origin {
            headers.insert(header::ORIGIN, origin.parse().unwrap());
        }
        allows(&headers)
    }

    #[test]
    fn names_only_your_own_machines_can_have_are_answered() {
        for host in [
            "localhost:8080",
            "127.0.0.1:8080",
            "[::1]:8080",
            "hydrogen:8080",
            "Hydrogen.tail1234.ts.net:8080",
            "hydrogen.tail1234.ts.net.",
            "100.101.102.103",
        ] {
            assert!(asked(Some(host), None), "{host}");
        }
    }

    #[test]
    fn names_a_website_could_have_are_not() {
        for host in [
            "evil.example:8080",
            "ts.net.evil.example",
            "[evil]",
            "",
            ":80",
            "evilts.net",
        ] {
            assert!(!asked(Some(host), None), "{host}");
        }
        assert!(!asked(None, None));
    }

    #[test]
    fn only_the_servers_own_pages_may_ask() {
        let host = Some("hydrogen:8080");
        assert!(asked(host, Some("http://hydrogen:8080")));
        assert!(asked(host, Some("https://hydrogen:8080")));
        for origin in ["https://evil.example", "http://hydrogen:9999", "null"] {
            assert!(!asked(host, Some(origin)), "{origin}");
        }
    }
}
