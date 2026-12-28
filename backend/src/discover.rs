//! The servers of an address: those its provider publishes (the files Thunderbird
//! reads, for nearly every provider), else the usual names that answer. Only the
//! domain is told to others, never the address.

use crate::server::Connect;
use mince_core::account::{Account, Security, Server};
use mince_core::wire::Suggestion;
use std::thread;

/// The account of `email`, all but its password.
pub fn suggest(network: &dyn Connect, email: &str) -> Suggestion {
    let guessed = Account::guess(email);
    let domain = guessed.email.rsplit_once('@').map_or(String::new(), |(_, d)| d.to_lowercase());
    // It becomes a part of addresses on the web
    let valid = domain.contains('.') && domain.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'));
    if guessed.is_known() || !valid { return Suggestion { sure: guessed.is_known(), account: guessed }; }
    if let Some(account) = published(network, &guessed, &domain).or_else(|| hosted(network, &guessed, &domain)) { return Suggestion { account, sure: true }; }
    answering(network, guessed, &domain)
}

/// What the domain says itself, else what Mozilla knows of it.
fn published(network: &dyn Connect, base: &Account, domain: &str) -> Option<Account> {
    let places = [
        format!("https://autoconfig.{domain}/mail/config-v1.1.xml"), format!("https://{domain}/.well-known/autoconfig/mail/config-v1.1.xml"),
        format!("https://autoconfig.thunderbird.net/v1.1/{domain}"),
    ];
    thread::scope(|s| places.each_ref().map(|url| s.spawn(move || read(base, &network.page(url)?))).map(|t| t.join().ok().flatten())).into_iter().flatten().next()
}

/// A domain of one's own has its mails at a provider: the one that receives them.
fn hosted(network: &dyn Connect, base: &Account, domain: &str) -> Option<Account> {
    let answer: serde_json::Value = serde_json::from_str(&network.page(&format!("https://cloudflare-dns.com/dns-query?type=MX&name={domain}"))?).ok()?;
    // `10 mx1.provider.com.`
    let host = answer["Answer"].as_array()?.iter().filter(|a| a["type"] == 15).find_map(|a| Some(a["data"].as_str()?.split_whitespace().nth(1)?.trim_end_matches('.').to_lowercase()))?;
    // `provider.com`, or `provider.co.uk`: never `co.uk`, whose owner would be given the password
    let provider = mince_core::site::domain(&host).filter(|d| *d != domain)?;
    let there = Account::guess(&format!("x@{provider}"));
    if there.is_known() { return Some(Account { imap: there.imap, smtp: there.smtp, server_keeps_sent: there.server_keeps_sent, ..base.clone() }); }
    published(network, base, provider)
}

/// The usual names, those that answer first.
fn answering(network: &dyn Connect, mut account: Account, domain: &str) -> Suggestion {
    let find = |names: [&str; 2], ports: &[(u16, Security)]| {
        let places: Vec<Server> = ports.iter().flat_map(|(port, security)| [format!("{}.{domain}", names[0]), format!("{}.{domain}", names[1]), domain.to_string()].map(|h| Server::new(&h, *port, *security))).collect();
        thread::scope(|s| {
            let tried: Vec<_> = places.iter().map(|p| s.spawn(move || network.answers(&p.host, p.port))).collect();
            places.iter().zip(tried).fold(None, |found: Option<Server>, (p, t)| { let yes = t.join().unwrap_or(false); found.or_else(|| yes.then(|| p.clone())) })
        })
    };
    let imap = find(["imap", "mail"], &[(993, Security::Tls), (143, Security::StartTls)]);
    let smtp = find(["smtp", "mail"], &[(465, Security::Tls), (587, Security::StartTls)]);
    let sure = imap.is_some() && smtp.is_some();
    if let Some(s) = imap { account.imap = s; }
    if let Some(s) = smtp { account.smtp = s; }
    Suggestion { account, sure }
}

/// The servers of a file of Mozilla's format; none when it has no encrypted ones.
fn read(base: &Account, xml: &str) -> Option<Account> {
    let file = roxmltree::Document::parse(xml).ok()?;
    let server = |tag: &str, kind: &str| file.descendants().filter(|n| n.has_tag_name(tag) && n.attribute("type") == Some(kind)).find_map(|n| {
        let value = |name: &str| n.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).map(str::trim);
        let security = match value("socketType")? { "SSL" => Security::Tls, "STARTTLS" => Security::StartTls, _ => return None };
        let host = filled(value("hostname")?, &base.email);
        let valid = !host.is_empty() && host.chars().all(|c| c.is_alphanumeric() || "-.".contains(c));
        valid.then_some(())?;
        Some((Server::new(&host, value("port")?.parse().ok()?, security), filled(value("username").unwrap_or_default(), &base.email)))
    });
    let ((imap, login), (smtp, _)) = (server("incomingServer", "imap")?, server("outgoingServer", "smtp")?);
    Some(Account { server_keeps_sent: imap.host == "imap.gmail.com", imap, smtp, login: if login == base.email { String::new() } else { login }, ..base.clone() })
}

fn filled(text: &str, email: &str) -> String {
    let (local, domain) = email.rsplit_once('@').unwrap_or((email, ""));
    text.replace("%EMAILADDRESS%", email).replace("%EMAILLOCALPART%", local).replace("%EMAILDOMAIN%", domain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Fake;

    fn file(socket: &str) -> String {
        format!("<clientConfig version=\"1.1\"><emailProvider id=\"p\">
            <incomingServer type=\"pop3\"><hostname>pop.p.net</hostname><port>995</port><socketType>SSL</socketType></incomingServer>
            <incomingServer type=\"imap\"><hostname>in.p.net</hostname><port>993</port><socketType>{socket}</socketType><username>%EMAILLOCALPART%</username></incomingServer>
            <outgoingServer type=\"smtp\"><hostname>out.%EMAILDOMAIN%</hostname><port>587</port><socketType>STARTTLS</socketType><username>%EMAILADDRESS%</username></outgoingServer>
        </emailProvider></clientConfig>")
    }

    fn with(pages: &[(&str, &str)], open: &[(&str, u16)]) -> Fake {
        let fake = Fake::new();
        fake.world().pages = pages.iter().map(|(u, p)| (u.to_string(), p.to_string())).collect();
        fake.world().open = open.iter().map(|(h, p)| (h.to_string(), *p)).collect();
        fake
    }

    #[test]
    fn published_by_the_domain_or_known_of_mozilla() {
        for url in ["https://autoconfig.own.org/mail/config-v1.1.xml", "https://own.org/.well-known/autoconfig/mail/config-v1.1.xml", "https://autoconfig.thunderbird.net/v1.1/own.org"] {
            let s = suggest(&with(&[(url, &file("SSL"))], &[]), "me@own.org");
            assert!(s.sure, "{url}");
            assert_eq!((s.account.imap, s.account.smtp), (Server::new("in.p.net", 993, Security::Tls), Server::new("out.own.org", 587, Security::StartTls)));
            assert_eq!((s.account.login.as_str(), s.account.email.as_str()), ("me", "me@own.org"));
        }
    }

    #[test]
    fn a_domain_of_ones_own_at_a_provider() {
        let mx = |host: &str| format!("{{\"Answer\":[{{\"type\":5,\"data\":\"x\"}},{{\"type\":15,\"data\":\"10 {host}.\"}}]}}");
        let dns = "https://cloudflare-dns.com/dns-query?type=MX&name=own.org";
        let s = suggest(&with(&[(dns, &mx("aspmx.l.google.com"))], &[]), "me@own.org");
        assert_eq!((s.sure, s.account.imap.host.as_str(), s.account.server_keeps_sent, s.account.email.as_str()), (true, "imap.gmail.com", true, "me@own.org"));
        let s = suggest(&with(&[(dns, &mx("mx1.p.co.uk")), ("https://autoconfig.thunderbird.net/v1.1/p.co.uk", &file("SSL"))], &[]), "me@own.org");
        assert_eq!(s.account.imap.host, "in.p.net");
    }

    #[test]
    fn the_owner_of_a_suffix_is_never_asked() {
        let dns = "https://cloudflare-dns.com/dns-query?type=MX&name=shop.co.uk";
        let answer = "{\"Answer\":[{\"type\":15,\"data\":\"10 mail.shop.co.uk.\"}]}";
        let s = suggest(&with(&[(dns, answer), ("https://autoconfig.co.uk/mail/config-v1.1.xml", &file("SSL"))], &[]), "me@shop.co.uk");
        assert!(!s.sure && s.account.imap.host.ends_with(".shop.co.uk"), "{:?}", s.account);
    }

    #[test]
    fn else_the_names_that_answer() {
        let s = suggest(&with(&[], &[("mail.own.org", 993), ("own.org", 465), ("mail.own.org", 587)]), "me@own.org");
        assert_eq!((s.sure, s.account.imap.host.as_str(), s.account.smtp), (true, "mail.own.org", Server::new("own.org", 465, Security::Tls)));
        let s = suggest(&with(&[], &[]), "me@own.org");
        assert_eq!((s.sure, s.account.imap.host.as_str()), (false, "imap.own.org"));
    }

    #[test]
    #[ignore = "asks the real Internet: cargo test real_domains -- --ignored --nocapture"]
    fn real_domains() {
        for (domain, host) in [("gandi.net", "gandi"), ("mozilla.org", "imap.gmail.com"), ("mailbox.org", "imap.mailbox.org"), ("outlook.com", "")] {
            let start = std::time::Instant::now();
            let s = suggest(&crate::server::Network, &format!("someone@{domain}"));
            println!("{domain}: {} in {:?}, IMAP {:?}, SMTP {:?}", s.sure, start.elapsed(), s.account.imap, s.account.smtp);
            assert!(s.account.imap.host.contains(host));
        }
    }

    #[test]
    fn nothing_dangerous_is_taken() {
        let url = "https://autoconfig.thunderbird.net/v1.1/own.org";
        for page in [file("plain"), "<a".into(), file("SSL").replace("in.p.net", "a/b c")] { assert!(!suggest(&with(&[(url, &page)], &[]), "me@own.org").sure, "{page}"); }
        for email in ["me", "me@", "me@a/b.org", "me@a..org"] { assert!(!suggest(&with(&[], &[]), email).sure); }
        assert!(suggest(&with(&[], &[]), "me@gmail.com").sure);
    }
}
