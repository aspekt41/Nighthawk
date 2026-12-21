//! The pages, built into the program, and which one to send.

use axum::http::{HeaderMap, header};

/// The two layouts. They use the same API and the same scripts for
/// talking to it and drawing the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Desktop,
    Phone,
}

/// The cookie that remembers a layout chosen with the switch link.
const COOKIE: &str = "layout";

impl Layout {
    pub fn html(self) -> &'static str {
        match self {
            Layout::Desktop => include_str!("../page/desktop.html"),
            Layout::Phone => include_str!("../page/phone.html"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Layout::Desktop => "desktop",
            Layout::Phone => "phone",
        }
    }

    fn named(name: &str) -> Option<Layout> {
        [Layout::Desktop, Layout::Phone]
            .into_iter()
            .find(|l| l.name() == name)
    }

    /// The `Set-Cookie` value that remembers this layout for a year.
    pub fn cookie(self) -> String {
        format!(
            "{COOKIE}={}; Path=/; Max-Age=31536000; SameSite=Lax",
            self.name()
        )
    }

    /// The layout for a browser: the one it chose before, or a guess from
    /// what it says it is. Only a guess, since browsers don't always tell
    /// the truth (iPads often say they're Macs), so every page can switch.
    pub fn for_browser(headers: &HeaderMap) -> Layout {
        let text = |name| {
            let value = headers.get(name).and_then(|v| v.to_str().ok());
            value.unwrap_or_default()
        };
        let chosen = text(header::COOKIE).split(';').find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            Layout::named(value).filter(|_| name == COOKIE)
        });
        let agent = text(header::USER_AGENT);
        let phone = ["Mobi", "Android", "iPhone"]
            .iter()
            .any(|w| agent.contains(w));
        chosen.unwrap_or(if phone {
            Layout::Phone
        } else {
            Layout::Desktop
        })
    }
}

/// A script or style sheet the pages load: its type and text.
pub fn file(name: &str) -> Option<(&'static str, &'static str)> {
    const JS: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    Some(match name {
        "api.js" => (JS, include_str!("../page/api.js")),
        "map.js" => (JS, include_str!("../page/map.js")),
        "panels.js" => (JS, include_str!("../page/panels.js")),
        "desktop.js" => (JS, include_str!("../page/desktop.js")),
        "phone.js" => (JS, include_str!("../page/phone.js")),
        "common.css" => (CSS, include_str!("../page/common.css")),
        "desktop.css" => (CSS, include_str!("../page/desktop.css")),
        "phone.css" => (CSS, include_str!("../page/phone.css")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1";
    const ANDROID: &str = "Mozilla/5.0 (Linux; Android 16; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36";
    const LINUX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:148.0) Gecko/20100101 Firefox/148.0";

    fn layout(agent: &str, cookie: &str) -> Layout {
        let mut headers = HeaderMap::new();
        headers.insert(header::USER_AGENT, agent.parse().unwrap());
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        Layout::for_browser(&headers)
    }

    #[test]
    fn phones_get_the_phone_page_and_computers_the_desktop_one() {
        assert_eq!(layout(IPHONE, ""), Layout::Phone);
        assert_eq!(layout(ANDROID, ""), Layout::Phone);
        assert_eq!(layout(LINUX, ""), Layout::Desktop);
        assert_eq!(Layout::for_browser(&HeaderMap::new()), Layout::Desktop);
    }

    #[test]
    fn a_chosen_layout_beats_the_guess() {
        assert_eq!(layout(IPHONE, "a=b; layout=desktop"), Layout::Desktop);
        assert_eq!(layout(LINUX, "layout=phone"), Layout::Phone);
        assert_eq!(
            layout(LINUX, "layout=toaster; other=phone"),
            Layout::Desktop
        );
    }

    #[test]
    fn everything_the_pages_load_is_built_in() {
        for page in [Layout::Desktop, Layout::Phone] {
            let html = page.html();
            // Each `/page/NAME"` in the page must be a file there is.
            for rest in html.split("/page/").skip(1) {
                let name = rest.split('"').next().unwrap();
                assert!(file(name).is_some(), "{name}");
            }
            assert!(html.contains("/page/"));
        }
        assert_eq!(file("secret.txt"), None);
    }
}
