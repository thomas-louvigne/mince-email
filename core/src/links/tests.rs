use super::*;

/// What the links of `text` lead to, as the pages are read.
fn scanned(text: &str, format: Format) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (vec![], 0);
    while i < chars.len() { match link_starting(&chars, i, format) { Some(f) => { i = f.end; out.push(f.target); } None => i += 1 } }
    out
}

#[test]
fn scans_org_links() {
    assert_eq!(scanned("a [[ Page ][x]] [[P::*T]] [[*T]] [[b|c]] [[ouvert", Format::Org), vec![
        "Page", "P::*T", "*T", "b|c",
    ]);
    // Not a Markdown link in org-mode
    assert!(scanned("[t](Page.md)", Format::Org).is_empty());
}

#[test]
fn scans_extended_links() {
    assert_eq!(scanned("[[Page|texte]] [[Page#Mon titre]] [[#id]] [[https://a.b/#x]]", Format::Markdown), vec![
        "Page", "Page::*Mon titre", "#id",
        "https://a.b/#x",
    ]);
    assert_eq!(scanned("[t](Ma%20page.md) [u](./P.org#mon-titre) [v](<Deux mots.md>) ![i](a.png) [w](https://x.y) [z](assets/a.pdf)", Format::Markdown), vec![
        "Ma page.md", "P.org::*mon titre",
        "Deux mots.md", "https://x.y", "./assets/a.pdf",
    ]);
    assert_eq!(percent_encode("a b(1)"), "a%20b%281%29");
    assert_eq!(write(Format::Org, "../assets/a b.png", "", true), "[[../assets/a b.png]]");
    assert_eq!(write(Format::Org, "f.pdf", "f", false), "[[f.pdf][f]]");
    assert_eq!(write(Format::Markdown, "../assets/a b.png", "", true), "![](../assets/a%20b.png)");
    assert_eq!(write(Format::Markdown, "f.pdf", "f", false), "[f](f.pdf)");
    assert_eq!(percent_decode("%C3%A9t%C3%A9%2"), "été%2");
}

#[test]
fn links_as_written() {
    let c: Vec<char> = "[[a]] [[b][c d]]".chars().collect();
    assert_eq!(link_at(&c, 0), Some(Link { start: 0, end: 5, target: (2, 3), description: None }));
    assert_eq!(link_at(&c, 6), Some(Link { start: 6, end: 16, target: (8, 9), description: Some((11, 14)) }));
    assert_eq!(link_at(&c, 1), None);
}

#[test]
fn targets_are_pages_or_files() {
    assert_eq!(file_target("../assets/a.png"), Some("../assets/a.png"));
    assert_eq!(file_target("file:notes.pdf"), Some("notes.pdf"));
    assert_eq!(file_target("~/doc.pdf"), Some("~/doc.pdf"));
    assert_eq!(file_target("Page"), None);
}

#[test]
fn splits_page_and_place() {
    assert_eq!(split("Recettes::*Desserts"), ("Recettes", Some("*Desserts")));
    assert_eq!(split(" Recettes :: cible "), ("Recettes", Some("cible")));
    assert_eq!(split("Recettes::"), ("Recettes", None));
    assert_eq!(split("Recettes"), ("Recettes", None));
    assert_eq!(split("*Desserts"), ("", Some("*Desserts")));
    assert_eq!(split("#id"), ("", Some("#id")));
}
