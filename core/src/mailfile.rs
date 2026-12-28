//! A mail as an org-mode or Markdown file: the drafts, the mails sent and those
//! received kept in the synced folder. Its fields are org keywords (`#+TO:`) or a
//! YAML front matter; the rest is its text.

use crate::compose::{literal, Draft};
use crate::foreign::tamed;
use crate::mail::{join_addresses, Mail};
use crate::Format;

/// A file read or to write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MailFile {
    /// The fields by name (`to`, `message_id`), in order; a field may be repeated.
    pub fields: Vec<(String, String)>,
    pub body: String,
}

/// The fields known: an org file may start with other keywords, which are its text.
const FIELDS: &[&str] = &["title", "account", "from", "to", "cc", "bcc", "date", "message_id", "references", "attachment", "html"];

impl MailFile {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.fields.iter().filter(|(k, _)| k == name).map(|(_, v)| v.clone()).collect()
    }

    fn set(&mut self, name: &str, value: &str) {
        // On one line: a line break would start another field
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if !value.is_empty() { self.fields.push((name.into(), value)); }
    }

    pub fn write(&self, format: Format) -> String {
        let mut out = String::new();
        match format {
            Format::Org => for (k, v) in &self.fields { out.push_str(&format!("#+{}: {v}\n", k.to_uppercase())); },
            Format::Markdown => {
                out.push_str("---\n");
                // In double quotes, whatever the value holds
                for (k, v) in &self.fields { out.push_str(&format!("{k}: \"{}\"\n", v.replace('\\', "\\\\").replace('"', "\\\""))); }
                out.push_str("---\n");
            }
        }
        format!("{out}\n{}", self.body)
    }

    pub fn read(text: &str, format: Format) -> Self {
        let mut file = Self::default();
        let lines: Vec<&str> = text.split('\n').collect();
        let mut n = 0;
        match format {
            Format::Org => for l in &lines {
                let Some((k, v)) = l.strip_prefix("#+").and_then(|l| l.split_once(':')) else { break };
                let k = k.to_lowercase();
                if !FIELDS.contains(&k.as_str()) { break; }
                file.fields.push((k, v.trim().into()));
                n += 1;
            },
            Format::Markdown => if let Some((inside, after)) = crate::frontmatter::lines(text) {
                file.fields = inside.iter().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), unquote(v.trim()))).collect();
                n = after;
            },
        }
        // The blank line after the fields
        if n > 0 && lines.get(n).is_some_and(|l| l.trim().is_empty()) { n += 1; }
        file.body = lines[n.min(lines.len())..].join("\n");
        file
    }
}

fn unquote(v: &str) -> String {
    let Some(inner) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else { return v.trim_matches('\'').to_string() };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() { out.push(if c == '\\' { chars.next().unwrap_or('\\') } else { c }); }
    out
}

impl Draft {
    /// The file of the draft, in its own format.
    pub fn to_file(&self) -> String {
        let mut f = MailFile { body: self.body.clone(), ..MailFile::default() };
        for (name, value) in [("title", &self.subject), ("account", &self.account), ("to", &self.to), ("cc", &self.cc), ("bcc", &self.bcc)] { f.set(name, value); }
        f.set("references", &self.references.join(" "));
        for a in &self.attachments { f.fields.push(("attachment".into(), a.clone())); }
        f.set("html", if self.html { "yes" } else { "no" });
        f.write(self.format)
    }

    pub fn from_file(text: &str, format: Format) -> Self {
        let f = MailFile::read(text, format);
        let field = |name: &str| f.get(name).unwrap_or_default().to_string();
        Self {
            account: field("account"), to: field("to"), cc: field("cc"), bcc: field("bcc"), subject: field("title"),
            references: field("references").split_whitespace().map(str::to_string).collect(),
            attachments: f.all("attachment"), html: field("html") != "no", format, body: f.body.clone(),
        }
    }
}

/// The file of a mail received; `body`, its text already in `format`, else its
/// plain text is used. `date` as shown.
pub fn received(mail: &Mail, body: Option<&str>, date: &str, format: Format) -> String {
    let e = &mail.envelope;
    let mut f = MailFile { body: body.map_or_else(|| literal(&mail.text, format), str::to_string), ..MailFile::default() };
    let (from, to, cc) = (e.from.to_string(), join_addresses(&e.to), join_addresses(&e.cc));
    for (name, value) in [("title", e.subject.as_str()), ("account", &e.id.account), ("from", &from), ("to", &to), ("cc", &cc), ("date", date), ("message_id", &e.message_id)] {
        f.set(name, &tamed(value, format));
    }
    for a in &mail.attachments { f.set("attachment", &tamed(&a.name, format)); }
    f.write(format)
}

/// The file name of a mail: the same on every computer, so the synced folder
/// holds it once. Its day, its subject, and a few characters of its `Message-ID`.
pub fn file_name(day: &str, subject: &str, message_id: &str, format: Format) -> String {
    let mut slug = String::new();
    for c in crate::names::fold(subject).chars() {
        if c.is_alphanumeric() { slug.push(c); } else if !slug.ends_with('-') && !slug.is_empty() { slug.push('-'); }
    }
    let slug: String = slug.chars().take(50).collect();
    let slug = slug.trim_end_matches('-');
    // FNV-1a: the same everywhere and in every version, unlike the hashes of `std`
    let hash = message_id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{day}-{}{}{:08x}.{}", slug, if slug.is_empty() { "" } else { "-" }, hash as u32, format.ext())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn drafts_come_back_as_written() {
        for format in Format::ALL {
            let d = Draft {
                account: "work".into(), to: "\"Lee, B\" <b@b.org>".into(), cc: "c@c.org".into(), bcc: String::new(),
                subject: "A \"b\": c \\ d".into(), references: vec!["a@x".into(), "b@x".into()],
                attachments: vec!["/tmp/a  b.pdf".into(), "/tmp/c.png".into()], format, html: false, body: "Hi\n\n- [ ] x\n".into(),
            };
            assert_eq!(Draft::from_file(&d.to_file(), format), d, "{}", d.to_file());
        }
    }

    #[test]
    fn a_file_without_fields_is_all_text() {
        for (format, text) in [(Format::Org, "#+begin_src\nx\n#+end_src"), (Format::Markdown, "Hello\n---\nx")] {
            let d = Draft::from_file(text, format);
            assert_eq!((d.body.as_str(), d.html), (text, true));
        }
        assert_eq!(Draft::from_file("---\ntitle: plain\n---\nx", Format::Markdown).subject, "plain");
    }

    #[test]
    fn a_field_cannot_bring_another() {
        let d = Draft { subject: "x\n#+BCC: spy@x.org".into(), ..Draft::default() };
        assert_eq!(Draft::from_file(&d.to_file(), Format::Org).bcc, "");
    }

    #[test]
    fn mails_received_as_files() {
        let text = received(&testing::mail("* item"), None, "2026-12-17 10:00", Format::Org);
        assert_eq!(text, "#+TITLE: Lunch\n#+ACCOUNT: work\n#+FROM: Ann <ann@example.org>\n#+TO: Me <me@example.org>\n#+DATE: 2026-12-17 10:00\n#+MESSAGE_ID: m1@example.org\n\n- item");
        assert!(received(&testing::mail("x"), Some("**b**"), "", Format::Markdown).ends_with("---\n\n**b**"));
    }

    #[test]
    fn file_names_are_stable() {
        let name = file_name("2026-12-17", "Re: Déjeuner, demain ?", "a@b", Format::Org);
        assert_eq!(name, file_name("2026-12-17", "Re: Déjeuner, demain ?", "a@b", Format::Org));
        assert!(name.starts_with("2026-12-17-re-dejeuner-demain-") && name.ends_with(".org"), "{name}");
        assert_ne!(name, file_name("2026-12-17", "Re: Déjeuner, demain ?", "c@b", Format::Org));
        assert!(!file_name("d", "../../x", "", Format::Markdown).contains('/'));
    }
}
