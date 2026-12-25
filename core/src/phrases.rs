//! What an empty inbox and an empty folder of spam say: a phrase taken at random among
//! those of a file of the user's, one on each line, else among those of the program.

use crate::i18n::Texts;
use crate::wire::ConfigFile;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phrases { pub inbox: Vec<String>, pub spam: Vec<String> }

impl Phrases {
    /// Those `text` gives for each file: what it holds, `None` when there is no such file.
    pub fn read(texts: &Texts, text: impl Fn(ConfigFile) -> Option<String>) -> Self {
        let of = |which| lines(&text(which).unwrap_or_else(|| built_in(texts, which)));
        Self { inbox: of(ConfigFile::InboxPhrases), spam: of(ConfigFile::SpamPhrases) }
    }
}

/// The phrases of the program, as the file `which` starts.
pub fn built_in(texts: &Texts, which: ConfigFile) -> String {
    texts.get(if which == ConfigFile::SpamPhrases { "phrases_spam" } else { "phrases_inbox" }).into()
}

fn lines(text: &str) -> Vec<String> { text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect() }

/// The one of `all` that the number `luck` gives; `None` when the user left none.
pub fn one(all: &[String], luck: usize) -> Option<&str> { all.get(luck.checked_rem(all.len())?).map(String::as_str) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_of_each_in_both_languages() {
        for code in ["en", "fr"] {
            let p = Phrases::read(&Texts::built_in(code), |_| None);
            for all in [&p.inbox, &p.spam] {
                assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 10, "{code}");
            }
            assert_ne!(p.inbox, p.spam);
        }
    }

    #[test]
    fn those_of_the_user() {
        let p = Phrases::read(&Texts::default(), |f| (f == ConfigFile::SpamPhrases).then(|| "One\r\n\n  Two \n".into()));
        assert_eq!((p.spam.as_slice(), p.inbox.len()), (["One".to_string(), "Two".into()].as_slice(), 10));
        assert_eq!([0, 1, 2, usize::MAX].map(|n| one(&p.spam, n)), [Some("One"), Some("Two"), Some("One"), Some("Two")]);
        assert_eq!(one(&[], 3), None);
    }
}
