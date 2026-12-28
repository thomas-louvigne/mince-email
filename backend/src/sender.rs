//! Who sent a mail: what the server that received it checked of its sender
//! (SPF, DKIM and DMARC, in `Authentication-Results`, RFC 8601).

use mail_parser::Message;

/// Whether the server says that the sender may be a false one. A server that says nothing is
/// no proof of either.
pub fn is_doubtful(message: &Message) -> bool {
    let all: Vec<String> = message.headers_raw().filter(|(name, _)| name.eq_ignore_ascii_case("Authentication-Results")).map(|(_, value)| without_comments(value).to_ascii_lowercase()).collect();
    let by = |value: &str| value.split(';').next().and_then(|s| s.split_whitespace().next()).unwrap_or_default().to_string();
    // The first is of the last server; one of another name may have been written by the sender
    let Some(server) = all.first().map(|v| by(v)) else { return false };
    let results: Vec<(String, String)> = all.iter().filter(|v| by(v) == server).flat_map(|v| v.split(';').skip(1)).filter_map(|r| {
        // `dkim/1 = pass header.d=x.org`
        let (method, result) = r.split_once('=')?;
        Some((method.split('/').next()?.trim().to_string(), result.split_whitespace().next()?.to_string()))
    }).collect();
    let says = |methods: &[&str], wanted: &[&str]| results.iter().any(|(m, r)| methods.contains(&m.as_str()) && wanted.contains(&r.as_str()));
    // DMARC alone is about the address shown
    if says(&["dmarc"], &["fail"]) { return true; }
    !says(&["dmarc", "dkim", "spf"], &["pass"]) && says(&["dkim", "spf"], &["fail", "softfail"])
}

/// `value` without what is in parentheses, which anyone may have a part in.
fn without_comments(value: &str) -> String {
    let mut depth = 0usize;
    value.chars().filter(|c| match c {
        '(' => { depth += 1; false }
        ')' => { depth = depth.saturating_sub(1); false }
        _ => depth == 0,
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doubtful(headers: &[&str]) -> bool {
        let raw = format!("{}From: a@bank.fr\r\n\r\nx", headers.iter().map(|h| format!("Authentication-Results: {h}\r\n")).collect::<String>());
        is_doubtful(&mail_parser::MessageParser::default().parse(raw.as_bytes()).unwrap())
    }

    #[test]
    fn what_the_server_says() {
        for bad in [&["mx.org; spf=pass smtp.mailfrom=evil.org; dmarc=fail (p=none) header.from=bank.fr"][..], &["mx.org 1;\r\n\tdkim=none;\r\n\tSPF=SoftFail"], &["mx.org; dkim/1 = fail"],
            // Each check in a header of its own
            &["mx.org; dkim=pass header.d=evil.org", "mx.org; dmarc=fail"],
            // Written by the sender
            &["mx.org; spf=fail", "evil.org; dmarc=pass; spf=pass"], &["mx.org; spf=fail (; dmarc=pass; )"]] {
            assert!(doubtful(bad), "{bad:?}");
        }
        for good in [&[][..], &["mx.org; none"], &["mx.org; dmarc=pass; spf=fail"], &["mx.org; spf=fail; dkim=pass"], &["mx.org; spf=none; dkim=none"], &["mx.org; spf=pass (dmarc=fail)"], &["mx.org; spf=pass", "evil.org; dmarc=fail"], &[""]] {
            assert!(!doubtful(good), "{good:?}");
        }
    }
}
