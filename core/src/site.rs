//! The sites addresses lead to: which belong to the same owner, and the links that
//! pretend to lead to another.

/// The server an address names, without its port.
fn host(url: &str) -> String {
    // Browsers read `\` as `/`
    let place = url.split_once("://").map_or(url, |(_, rest)| rest).split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let place = place.rsplit('@').next().unwrap_or_default();
    let port = place.rfind(':').filter(|at| place[at + 1..].chars().all(|c| c.is_ascii_digit()));
    place[..port.unwrap_or(place.len())].trim_end_matches('.').to_ascii_lowercase()
}

/// The domain someone bought that `host` is of: `p.co.uk` for `mx1.p.co.uk`, by the public
/// list of what domains are sold under. None for `co.uk` itself, nor for a number.
pub fn domain(host: &str) -> Option<&str> {
    if host.parse::<std::net::IpAddr>().is_ok() { return None; }
    psl::domain_str(host)
}

/// Whether the password of the server `known` may go to `url` too: the same server, or one of
/// the same domain, as the `p42-contacts.icloud.com` that `contacts.icloud.com` sends to.
pub fn same_site(known: &str, url: &str) -> bool {
    let (a, b) = (host(known), host(url));
    a == b || domain(&a).is_some_and(|d| Some(d) == domain(&b))
}

/// Whether a link may be kept in a text: to the web, or to write a mail.
pub fn is_web_or_mail(url: &str) -> bool {
    ["http://", "https://", "mailto:"].iter().any(|s| url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s)))
}

/// Whether the link to `url` shows, in its `text`, the address of another site.
/// `shop.org` alone is no address: many honest links go through a site that counts them.
pub fn is_feigned(text: &str, url: &str) -> bool {
    // Signs without a width would hide the address
    let text: String = text.chars().filter(|c| !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}')).collect::<String>().to_lowercase();
    let shown = text.split_whitespace().map(|w| w.trim_start_matches(|c: char| !c.is_alphanumeric())).find(|w| ["http://", "https://", "www."].iter().any(|s| w.starts_with(s)));
    shown.is_some_and(|s| !same_site(s, url)) && !url.get(..7).is_some_and(|u| u.eq_ignore_ascii_case("mailto:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_stay_on_their_site() {
        for (known, url) in [("https://dav.org", "https://dav.org/a"), ("https://dav.org:8443/x", "https://DAV.org./y"), ("https://contacts.icloud.com", "https://p42-contacts.icloud.com:443/1"), ("https://dav.org", "https://www.dav.org"),
            ("https://a.b.co.uk", "https://c.b.co.uk"), ("https://10.0.0.1:1", "https://10.0.0.1:2/"), ("http://localhost:1", "http://localhost:2")] {
            assert!(same_site(known, url), "{url}");
        }
        for (known, url) in [("https://contacts.icloud.com", "https://evil.org/icloud.com"), ("https://icloud.com", "https://icloud.com@evil.org"), ("https://icloud.com", "https://evil.org\\.icloud.com"), ("https://icloud.com", "https://noticloud.com"),
            ("https://a.co.uk", "https://b.co.uk"), ("https://a.asso.fr", "https://b.asso.fr"), ("https://a.github.io", "https://b.github.io"), ("https://10.0.0.1", "https://9.0.0.1"), ("https://dav.org", "http://localhost"), ("https://a.com", "https://com"), ("https://a.com", "")] {
            assert!(!same_site(known, url), "{url}");
        }
    }

    #[test]
    fn links_that_pretend() {
        for (text, url) in [("https://www.bank.fr", "https://evil.org"), ("See HTTPS://bank.fr/x now", "https://bank.fr.evil.org"), ("www.bank.fr", "https://bank.fr@evil.org"), ("(https://bank.fr)", "https://evil.org\\@bank.fr"),
            ("ht\u{200b}tps://bank.fr", "https://evil.org"), ("https://bank.fr", "http://10.0.0.1")] {
            assert!(is_feigned(text, url), "{text} {url}");
        }
        for (text, url) in [("https://bank.fr", "https://www.bank.fr/login"), ("Click here", "https://evil.org"), ("Booking.com", "https://click.tracker.net"), ("", "https://a.org"), ("https://bank.fr", "MAILTO:a@b.org")] {
            assert!(!is_feigned(text, url), "{text} {url}");
        }
    }
}
