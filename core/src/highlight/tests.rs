use super::*;

/// The pieces as the window's HTML writes them, to read them at a glance.
fn html(nodes: &[Node]) -> String {
    nodes.iter().map(|n| match n {
        Node::Text(t) => t.clone(),
        Node::Span { class, children } => format!("<{class}>{}</>", html(children)),
    }).collect()
}

#[test]
fn a_headline_in_pieces() {
    let d = Format::Org;
    assert_eq!(html(&line("** Écrire *vite* :a:", d)),
        "<h2><h-stars><h-lead>*</>*</> Écrire <em-b><mk>*</>vite<mk>*</></> <tags>:<tag-t>a</>:</></>");
}

#[test]
fn links_in_pieces() {
    let d = Format::Org;
    assert_eq!(html(&line("voir [[Page][texte]] [[Rien]]", d)),
        "voir <link><mk>[[<link-t>Page</>][</><link-d>texte</><mk>]]</></> <link><mk>[[</><link-t>Rien</><mk>]]</></>");
    let md = Format::Markdown;
    assert_eq!(html(&line("[t](Ma%20page.md) `x`", md)),
        "<link><mk>[</><link-d>t</><mk>](<link-t>Ma%20page.md</>)</></> <md-code>`x`</>");
}

#[test]
fn footnotes_in_pieces() {
    let d = Format::Org;
    assert_eq!(html(&line("Voir[fn:1].", d)), "Voir<fn>[fn:1]</>.");
    assert_eq!(html(&line("[fn:1] La *note*", d)), "<fn fn-def>[fn:1]</> La <em-b><mk>*</>note<mk>*</></>");
    let md = Format::Markdown;
    assert_eq!(html(&line("[^1]: Note[^2]", md)), "<fn fn-def>[^1]:</> Note<fn>[^2]</>");
}

#[test]
fn timestamps_in_pieces() {
    let d = Format::Org;
    assert_eq!(html(&line("- <2026-11-24 Tue 14:05-15:00 +1w> [[P]] [2026-11-24 mar.]", d)),
        "- <ts><mk><</><ts-date>2026-11-24</> <ts-day>Tue</> <ts-time>14:05-15:00</> <ts-rest>+1w</><mk>></></> \
         <link><mk>[[</><link-t>P</><mk>]]</></> <ts ts-off><mk>[</><ts-date>2026-11-24</> <ts-day>mar.</><mk>]</></>");
    let md = Format::Markdown;
    assert!(html(&line("# a <2026-11-24>", md)).contains("<ts><mk><</><ts-date>2026-11-24</><mk>></></>"));
}

#[test]
fn dates_with_slashes_are_not_italic() {
    let d = Format::Org;
    for date in ["le 12/05/26", "12/05/2026", "(2026/05/12)", "du 12/05/2026 au 13/06/2026"] {
        assert_eq!(html(&line(date, d)), date);
    }
    assert_eq!(html(&line("*/vu/* le 12/05/26", d)), "<em-b><mk>*</><em-i><mk>/</>vu<mk>/</></><mk>*</></> le 12/05/26");
}

#[test]
fn emphasis_over_several_lines() {
    let page = |text: &str, format| {
        let cut = lines(&text.split('\n').collect::<Vec<_>>(), format, |_| false);
        cut.iter().map(|l| html(l)).collect::<Vec<_>>().join("\n")
    };
    let md = |t: &str| page(t, Format::Markdown);
    assert_eq!(md("- un **gras\n  et\nfin** x"), "- un <em-b><mk>**</>gras</>\n<em-b>  et</>\n<em-b>fin<mk>**</></> x");
    for (m, class) in [("*", "em-i"), ("_", "em-i"), ("__", "em-b"), ("~~", "em-s")] {
        assert_eq!(md(&format!("{m}a\nb{m}")), format!("<{class}><mk>{m}</>a</>\n<{class}>b<mk>{m}</></>"));
    }
    assert_eq!(md("`a\nb`"), "<md-code>`a</>\n<md-code>b`</>");
    assert_eq!(md("> **a\n> b**"), "<md-quote>> <em-b><mk>**</>a</></>\n<md-quote><em-b>> b<mk>**</></></>");
    let org = |t: &str| page(t, Format::Org);
    for (m, class) in [("*", "em-b"), ("/", "em-i"), ("_", "em-u"), ("+", "em-s")] {
        assert_eq!(org(&format!("x {m}a\nb{m}.")), format!("x <{class}><mk>{m}</>a</>\n<{class}>b<mk>{m}</></>."));
    }
    // Not over a blank line, a headline, another item, a table…
    for t in ["**a\n\nb**", "**a\n# b**", "- **a\n- b**", "* **a\n* b**", "**a\n| b**", "**a\n> b**", "**a\n---\nb**"] {
        assert!(!md(t).contains("em-"), "{t}");
    }
    // … nor two line breaks in org-mode, in code, or within words
    for t in ["/a\nb\nc/", "- /a\n- b/", "/a\n#+x\nb/", "/a\n: b/", "#+begin_src c\n/a\nb/\n#+end_src", "a_b\nc_d", "/home\n/etc x", "le 12/05\n13/06"] {
        assert!(!org(t).contains("em-"), "{t}: {}", org(t));
    }
    // A link is read on its line only
    assert!(!org("[[a][b\nc]]").contains("link"));
}

#[test]
fn markdown_lines() {
    let md = Format::Markdown;
    assert_eq!(html(&line("---", md)), "<kw>---</>");
    assert_eq!(html(&line("- [x] fait", md)), "- <done>[x]</> fait");
    let text = "---\ntitle: x\n---\n```\ncode\n```\nfin";
    let code = code_lines(&text.split('\n').collect::<Vec<_>>(), text);
    assert_eq!((code.get(&1), code.get(&4), code.get(&6)), (Some(&"kw"), Some(&"md-code"), None));
}

#[test]
fn quote_and_comment_blocks() {
    let lines = ["a", "#+BEGIN_QUOTE", "cité", "#+end_quote", "#+begin_comment", "caché", "#+end_comment", "#+begin_quote", "jamais fermé"];
    let b = block_lines(&lines);
    assert_eq!((b.get(&0), b.get(&1), b[&2], b.get(&3)), (None, None, "blk-quote", None));
    assert_eq!((b.get(&4), b[&5], b.get(&6)), (None, "blk-comment", None));
    assert!(!b.contains_key(&7) && !b.contains_key(&8));
}
