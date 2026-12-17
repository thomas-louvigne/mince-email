//! The two formats a page can be written in, told by its extension: org-mode
//! (`.org`) and Markdown (`.md`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Org,
    Markdown,
}

impl Format {
    pub const ALL: [Format; 2] = [Format::Org, Format::Markdown];

    /// The extension of its files, without the dot.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Org => "org",
            Format::Markdown => "md",
        }
    }

    /// The format of the extension `ext` (without the dot, any case).
    pub fn from_ext(ext: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.ext().eq_ignore_ascii_case(ext))
    }

    /// The format of the file `path`, from its extension.
    pub fn of_path(path: &str) -> Option<Self> {
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let (_, ext) = file.rsplit_once('.')?;
        Self::from_ext(ext)
    }

    /// As the settings write it: `org` or `markdown`.
    pub fn id(self) -> &'static str {
        match self {
            Format::Org => "org",
            Format::Markdown => "markdown",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.id() == id)
    }

    /// The character a headline starts with, once per level: `*` (org-mode) or `#`.
    pub fn heading_mark(self) -> char {
        match self {
            Format::Org => '*',
            Format::Markdown => '#',
        }
    }

    /// The level of the headline starting `line` (`** Titre`, `## Titre`), if it is
    /// one: its marks followed by a space, the end of the line or of the text.
    /// An org-mode line starting with `# ` is a comment, not a headline.
    pub fn heading_level(self, line: &[char]) -> Option<usize> {
        let mark = self.heading_mark();
        let n = line.iter().take_while(|&&c| c == mark).count();
        (n > 0 && matches!(line.get(n), Some(' ' | '\n') | None)).then_some(n)
    }

    /// `heading_level` of a line given as a string.
    pub fn heading_level_of(self, line: &str) -> Option<usize> {
        let mark = self.heading_mark();
        let n = line.chars().take_while(|&c| c == mark).count();
        (n > 0 && matches!(line.chars().nth(n), Some(' ' | '\n') | None)).then_some(n)
    }
}

/// `name` without a page extension (`Note.md` → (`Note`, Markdown)), when it has one.
pub fn split_ext(name: &str) -> Option<(&str, Format)> {
    let (stem, ext) = name.rsplit_once('.')?;
    let format = Format::from_ext(ext)?;
    (!stem.trim().is_empty()).then_some((stem, format))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_of_files() {
        assert_eq!(Format::of_path("/a/b/Note.md"), Some(Format::Markdown));
        assert_eq!(Format::of_path("C:\\x\\Note.ORG"), Some(Format::Org));
        assert_eq!(Format::of_path("/a/b.md/Note"), None);
        assert_eq!(Format::of_path("notes.txt"), None);
        assert_eq!(split_ext("Note.md"), Some(("Note", Format::Markdown)));
        assert_eq!(split_ext("v1.2"), None);
        assert_eq!(split_ext(".md"), None);
        let c = |s: &str| s.chars().collect::<Vec<char>>();
        assert_eq!(Format::Markdown.heading_level(&c("## Titre")), Some(2));
        assert_eq!(Format::Markdown.heading_level(&c("#tag")), None);
        assert_eq!(Format::Org.heading_level(&c("# commentaire")), None);
        assert_eq!(Format::Org.heading_level_of("*** x"), Some(3));
        assert_eq!(Format::Org.heading_level_of("*gras*"), None);
    }

    #[test]
    fn ids_and_headlines() {
        for f in Format::ALL { assert_eq!(Format::from_id(f.id()), Some(f)); }
        assert_eq!(Format::from_id("txt"), None);
        assert_eq!(Format::Org.heading_level_of("** Titre"), Some(2));
        assert_eq!(Format::Org.heading_level_of("**gras**"), None);
        assert_eq!(Format::Markdown.heading_level_of("#"), Some(1));
        assert_eq!(Format::Org.heading_level_of("# commentaire"), None);
    }
}
