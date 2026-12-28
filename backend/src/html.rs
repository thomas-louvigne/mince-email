//! The HTML of the mails received: cleaned to be shown, or made into text,
//! org-mode or Markdown. It is written by strangers: nothing of it runs, and it
//! loads nothing from the Internet unless the user asks.

use html2text::render::{TaggedLine, TextDecorator};
use mail_parser::decoders::html::html_to_text;
use mince_core::compose::literal;
use mince_core::foreign::tamed;
use mince_core::site::is_web_or_mail;
use mince_core::Format;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

mod harm;

/// HTML safe to show.
pub struct Clean {
    pub html: String,
    /// Images of the Internet were left out.
    pub blocked: bool,
}

/// The style a mail may set: nothing that leaves its place. What loads a file is left out by `safe_style`.
const STYLES: &[&str] = &[
    "color", "background-color", "font-family", "font-size", "font-style", "font-weight", "line-height", "letter-spacing",
    "text-align", "text-decoration", "text-transform", "vertical-align", "white-space", "width", "max-width", "height", "max-height",
    "margin", "margin-top", "margin-right", "margin-bottom", "margin-left", "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
    "border", "border-top", "border-right", "border-bottom", "border-left", "border-color", "border-radius", "border-collapse", "border-spacing", "display",
    "background", "background-image", "background-clip", "-webkit-background-clip", "background-position", "background-repeat", "background-size", "float", "table-layout",
];

/// The functions a style may call. Any other could load a file: `image-set("https://…")`.
const FUNCTIONS: &[&str] = &["rgb", "rgba", "hsl", "hsla", "linear-gradient", "radial-gradient", "repeating-linear-gradient", "repeating-radial-gradient", "calc", "min", "max", "clamp"];

/// `style` without the declarations that could load a file, but for `url()` when `remote`;
/// and whether an image of the Internet was left out.
fn safe_style(style: &str, remote: bool) -> (String, bool) {
    let mut blocked = false;
    // A `;` in a text or an address cuts too, which is safe: every piece is checked, whatever it is part of
    let kept: Vec<String> = style.split(';').filter(|piece| {
        let lower = piece.to_ascii_lowercase();
        let calls: Vec<&str> = lower.match_indices('(').map(|(at, _)| {
            lower[..at].rsplit(|c: char| !c.is_alphanumeric() && c != '-' && c != '_').next().unwrap_or_default()
        }).collect();
        if !remote && calls.contains(&"url") && lower.contains("http") { blocked = true; }
        // An escape can write the name of a function otherwise
        !piece.contains('\\') && calls.iter().all(|f| f.is_empty() || FUNCTIONS.contains(f) || (remote && *f == "url"))
    }).map(|piece| match piece.split_once(':') {
        // `Margin` is as good as `margin` for a browser, not for the list above
        Some((name, value)) => format!("{}:{value}", name.to_ascii_lowercase()),
        None => piece.to_string(),
    }).collect();
    (kept.join(";"), blocked)
}

/// `source` cleaned. `remote`: the images of the Internet are kept; `inline`:
/// the `data:` addresses of the images of the mail itself, by their `cid:`.
pub fn clean(source: &str, remote: bool, inline: HashMap<String, String>) -> Clean {
    if harm::is_meant(source) {
        return Clean { html: format!("<div style=\"white-space:pre-wrap\">{}</div>", mince_core::html::escape(&html_to_text(source))), blocked: false };
    }
    let blocked = Arc::new(AtomicBool::new(false));
    let found = blocked.clone();
    let html = ammonia::Builder::default()
        .add_tags(["font", "center", "u"])
        .add_generic_attributes(["style", "align", "valign", "width", "height", "bgcolor", "color", "border", "cellpadding", "cellspacing", "background"])
        .filter_style_properties(STYLES.iter().copied().collect::<HashSet<_>>())
        .url_schemes(["http", "https", "mailto", "cid", "data"].into())
        .url_relative(ammonia::UrlRelative::Deny)
        .attribute_filter(move |tag, attribute, value| match (tag, attribute) {
            ("img", "src") | (_, "background") => {
                let lower = value.trim().to_ascii_lowercase();
                if lower.starts_with("data:image/") { return Some(value.into()); }
                if let Some(cid) = lower.starts_with("cid:").then(|| &value.trim()[4..]) { return inline.get(cid).map(|data| data.clone().into()); }
                if remote && (lower.starts_with("https://") || lower.starts_with("http://")) { return Some(value.into()); }
                found.store(true, Relaxed);
                None
            }
            // `cid:` and `data:` are for images
            (_, "href" | "cite") if !is_web_or_mail(value.trim()) => None,
            (_, "style") => {
                let (style, left_out) = safe_style(value, remote);
                if left_out { found.store(true, Relaxed); }
                Some(style.into())
            }
            _ => Some(value.into()),
        })
        .clean(source).to_string();
    Clean { html, blocked: blocked.load(Relaxed) }
}

/// The columns texts are wrapped at.
const WIDTH: usize = 100;

/// `source` as a plain text.
pub fn to_text(source: &str) -> String { render(source, Markup(None)) }

/// `source` written in `format`.
pub fn to_markup(source: &str, format: Format) -> String { render(source, Markup(Some(format))) }

fn render(source: &str, markup: Markup) -> String {
    let format = markup.0;
    if harm::is_meant(source) {
        let text = html_to_text(source).trim().to_string();
        return format.map_or(text.clone(), |f| literal(&text, f));
    }
    let text = html2text::config::with_decorator(markup).raw_mode(true).no_link_wrapping()
        .string_from_read(source.as_bytes(), WIDTH).unwrap_or_default();
    // Layouts made of tables leave many blank lines
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines().map(str::trim_end) {
        blank = if line.trim().is_empty() { blank + 1 } else { 0 };
        if blank < 2 { out.push_str(line); out.push('\n'); }
    }
    format.map_or_else(|| out.trim().to_string(), |f| tamed(out.trim(), f))
}

/// Writes the markup of a format; none of a plain text.
#[derive(Clone)]
struct Markup(Option<Format>);

impl Markup {
    fn pick(&self, org: &str, markdown: &str) -> String {
        match self.0 { Some(Format::Org) => org, Some(Format::Markdown) => markdown, None => "" }.to_string()
    }
}

thread_local! {
    /// The address of the link being written: Markdown puts it after the text.
    static LINK: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) };
}

impl TextDecorator for Markup {
    type Annotation = ();

    fn decorate_link_start(&mut self, url: &str) -> (String, ()) {
        // A link that runs something, or opens a file, is only its text; a line break would start another line
        let url: String = if is_web_or_mail(url.trim()) { url.trim().chars().filter(|c| !c.is_control()).collect() } else { String::new() };
        LINK.with_borrow_mut(|l| l.push(url.clone()));
        if url.is_empty() { return (String::new(), ()); }
        (self.pick(&format!("[[{}][", url.replace(['[', ']'], "")), "["), ())
    }

    fn decorate_link_end(&mut self) -> String {
        let url = LINK.with_borrow_mut(Vec::pop).unwrap_or_default();
        if url.is_empty() { return String::new(); }
        self.pick("]]", &format!("](<{}>)", url.replace(['<', '>'], "")))
    }

    fn decorate_em_start(&self) -> (String, ()) { (self.pick("/", "*"), ()) }
    fn decorate_em_end(&self) -> String { self.pick("/", "*") }
    fn decorate_strong_start(&self) -> (String, ()) { (self.pick("*", "**"), ()) }
    fn decorate_strong_end(&self) -> String { self.pick("*", "**") }
    fn decorate_strikeout_start(&self) -> (String, ()) { (self.pick("+", "~~"), ()) }
    fn decorate_strikeout_end(&self) -> String { self.pick("+", "~~") }
    fn decorate_code_start(&self) -> (String, ()) { (self.pick("=", "`"), ()) }
    fn decorate_code_end(&self) -> String { self.pick("=", "`") }
    fn decorate_preformat_first(&self) {}
    fn decorate_preformat_cont(&self) {}
    fn decorate_image(&mut self, _src: &str, title: &str) -> (String, ()) { (title.to_string(), ()) }

    fn header_prefix(&self, level: usize) -> String {
        match self.0 { Some(f) => format!("{} ", f.heading_mark().to_string().repeat(level)), None => String::new() }
    }

    fn quote_prefix(&self) -> String { "> ".into() }
    fn unordered_item_prefix(&self) -> String { "- ".into() }
    fn ordered_item_prefix(&self, i: i64) -> String { format!("{i}. ") }
    fn make_subblock_decorator(&self) -> Self { self.clone() }
    fn finalise(&mut self, _links: Vec<String>) -> Vec<TaggedLine<()>> { vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(source: &str, remote: bool) -> (String, bool) {
        let c = clean(source, remote, [("a".to_string(), "data:image/png;base64,eA==".to_string())].into());
        (c.html, c.blocked)
    }

    #[test]
    fn nothing_runs() {
        for bad in ["<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "<a href='javascript:alert(1)'>x</a>", "<iframe src='https://x'></iframe>",
            "<form action='https://x'><input name=p></form>", "<a href='data:text/html,x'>x</a>", "<svg onload=alert(1)>", "<meta http-equiv=refresh content='0;url=https://x'>",
            "<style>@import 'https://x'</style>", "<link rel=stylesheet href='https://x'>", "<object data='https://x'></object>"] {
            let out = cleaned(bad, true).0;
            for word in ["alert", "https://x", "data:text", "<form", "<input", "onload"] { assert!(!out.contains(word), "{bad} → {out}"); }
        }
    }

    #[test]
    fn remote_images_only_when_asked() {
        let source = "<p style='color: red; background: url(https://t/1.png); position: fixed'>x</p><img src='https://t/2.png'><img src='cid:a'>";
        let (out, blocked) = cleaned(source, false);
        assert!(blocked && !out.contains("https://t"), "{out}");
        assert!(out.contains("data:image/png") && !out.contains("position"), "{out}");
        let (out, blocked) = cleaned(source, true);
        assert!(!blocked && out.contains("https://t/2.png") && out.contains("https://t/1.png"), "{out}");
        assert_eq!(cleaned("<p>x</p>", false), ("<p>x</p>".into(), false));
        assert!(!cleaned("<img src='cid:gone'>", false).0.contains("src"));
    }

    #[test]
    fn backgrounds_are_remote_images_too() {
        let source = "<table><tr><td background='https://t/1.png' style='padding: 4px; background-image: url(https://t/2.png)'>x</td></tr></table>";
        let (out, blocked) = cleaned(source, false);
        assert!(blocked && !out.contains("https://t") && out.contains("padding"), "{out}");
        let (out, blocked) = cleaned(source, true);
        assert!(!blocked && out.contains("https://t/1.png") && out.contains("https://t/2.png"), "{out}");
        for bad in ["background: URL(https://t/1)", "background: url('https://t/1')", "background: u\\72l(https://t/1)", "background: image-set('https://t/1' 1x)",
            "background: -webkit-image-set(url(https://t/1) 1x)", "color: red/*;*/; background: src('https://t/1')", "color: 'a;b'; background: linear-gradient(red, red), url(https://t/1)",
            "background: url(https://t/1;2)", "color: red/*;*/ background: image('https://t/1')", "background: url(//t/1)", "background: é-url(https://t/1)"] {
            let out = cleaned(&format!("<p style=\"{bad}\">x</p>"), false).0;
            assert!(!out.contains("//t") && !out.contains("t/1"), "{bad} → {out}");
        }
    }

    #[test]
    fn text_painted_by_its_background_is_seen() {
        let out = cleaned("<p style='Margin:0;color:transparent;background:linear-gradient(to right,#ccc,#ccc) !important;background-clip:text !important'>x</p>", false).0;
        assert!(out.contains("linear-gradient") && out.contains("background-clip:text") && out.contains("margin:0"), "{out}");
    }

    #[test]
    fn ordinary_mails_keep_their_look() {
        let out = cleaned("<table width=600 bgcolor='#fff'><tr><td style='padding: 4px'><a href='https://a.org'>a</a></td></tr></table>", false).0;
        assert!(out.contains("width=\"600\"") && out.contains("padding") && out.contains("href=\"https://a.org\"") && out.contains("noopener"), "{out}");
    }

    #[test]
    fn made_into_org_and_markdown() {
        let source = "<h1>T</h1><p>a <b>b</b> <i>c</i> <a href='https://a.org/x'>link</a></p><ul><li>one</li></ul><blockquote>said</blockquote>";
        let org = to_markup(source, Format::Org);
        assert!(org.contains("* T") && org.contains("*b* /c/ [[https://a.org/x][link]]") && org.contains("- one") && org.contains("> said"), "{org}");
        let md = to_markup(source, Format::Markdown);
        assert!(md.contains("# T") && md.contains("**b** *c* [link](<https://a.org/x>)"), "{md}");
        let text = to_text(source);
        assert!(text.contains("a b c link") && !text.contains('*'), "{text}");
    }

    #[test]
    fn nothing_runs_from_a_file() {
        let source = "<p><a href='elisp:(x)'>Bill</a> <a href='/etc/passwd'>b</a> <a href='https://a.org/\n#+INCLUDE: x'>c</a> <a href='MAILTO:a@b.org'>d</a></p><p>#+INCLUDE: '~/.ssh/id'</p><p>[[shell:id]]</p><p># Local Variables:</p>";
        for (format, d) in [(Format::Org, "[[MAILTO:a@b.org][d]]"), (Format::Markdown, "[d](<MAILTO:a@b.org>)")] {
            let out = to_markup(source, format);
            assert!(out.starts_with("Bill b ") && out.contains(d), "{out}");
            for bad in ["elisp", "passwd", "Local Variables:"] { assert!(!out.contains(bad), "{out}"); }
            if format == Format::Org { assert!(!out.lines().any(|l| l.trim_start().starts_with("#+")) && !out.contains("[[shell"), "{out}"); }
        }
        let trap = format!("{}#+INCLUDE: x", "<div>".repeat(1000));
        assert!(!to_markup(&trap, Format::Org).starts_with("#+"));
    }

    #[test]
    fn a_mail_made_to_harm_is_a_text() {
        let trap = format!("{}<style>p {{ color: red }}</style>Hello &amp; Zo&eacute;<script>x</script>", "<div>".repeat(100_000));
        assert_eq!(to_text(&trap), "Hello & Zoé");
        assert_eq!(cleaned(&trap, true).0, "<div style=\"white-space:pre-wrap\">Hello &amp; Zoé</div>");
    }

    #[test]
    fn blank_lines_collapse() {
        assert_eq!(to_text("<p>a</p><p>&nbsp;</p><p></p><p>&nbsp;</p><p>b</p>").matches('\n').count(), 2);
    }
}
