//! A pinned tab stays on its own site: another address typed over it opens in a tab of its own.

use ardia_state::tabs::Tab;

use crate::window::search_cut::host_of;

/// Whether `going_to` is another site than the one `tab` is pinned to.
///
/// The whole host counts, so a Google search doesn't take over a pinned Gmail.
pub fn leaves_pinned_site(tab: &Tab, going_to: &str) -> bool {
    if !tab.is_pinned() || starts_with_scheme(going_to, "javascript") {
        return false;
    }
    let Some(home) = tab.pinned_url.as_deref() else {
        return false;
    };
    let web = |url| starts_with_scheme(url, "https") || starts_with_scheme(url, "http");
    web(home) && !(web(going_to) && site(home) == site(going_to))
}

fn starts_with_scheme(url: &str, scheme: &str) -> bool {
    url.split_once(':')
        .is_some_and(|(found, _)| found.eq_ignore_ascii_case(scheme))
}

fn site(url: &str) -> String {
    let host = host_of(url).to_ascii_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardia_state::ids::{ProfileId, TabId, WindowId};
    use ardia_state::model::TabPin;

    fn tab(pinned_to: Option<&str>) -> Tab {
        let mut tab = Tab::new(
            TabId::new("t"),
            WindowId::new("w"),
            ProfileId::new("default"),
            "",
            0,
        );
        tab.pin = pinned_to.map(|_| TabPin::TILE);
        tab.pinned_url = pinned_to.map(str::to_owned);
        tab
    }

    #[test]
    fn another_site_leaves_and_the_same_site_stays() {
        let youtube = tab(Some("https://www.youtube.com/"));
        for away in [
            "https://studio.example/",
            "https://www.google.com/search?q=cats",
            "ardia://history",
        ] {
            assert!(leaves_pinned_site(&youtube, away), "{away}");
        }
        for here in [
            "https://youtube.com/watch?v=1",
            "http://www.YouTube.com",
            "javascript:alert(1)",
        ] {
            assert!(!leaves_pinned_site(&youtube, here), "{here}");
        }
        let gmail = tab(Some("https://mail.google.com/mail/u/0/"));
        assert!(leaves_pinned_site(&gmail, "https://www.google.com/search?q=a"));
    }

    #[test]
    fn a_tab_that_is_not_pinned_goes_anywhere() {
        assert!(!leaves_pinned_site(&tab(None), "https://studio.example/"));
    }
}
