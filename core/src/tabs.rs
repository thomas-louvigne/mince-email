//! The tabs: the mailbox, always the first, then the mails opened aside, the
//! settings and the rest. Each keeps what it shows (`T`) while another is in front.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Mailbox,
    /// A mail, by its subject.
    Mail(String),
    Settings,
    Contacts,
    /// A new version of the program.
    Update,
    /// A file of the configuration changed as text, by its name.
    File(String),
}

#[derive(Debug, Clone)]
struct Tab<T> { id: u32, kind: Kind, kept: Option<T> }

#[derive(Debug, Clone)]
pub struct Tabs<T> { all: Vec<Tab<T>>, at: usize, last: u32 }

impl<T> Default for Tabs<T> {
    fn default() -> Self { Self { all: vec![Tab { id: 0, kind: Kind::Mailbox, kept: None }], at: 0, last: 0 } }
}

impl<T> Tabs<T> {
    /// The place of the tab in front.
    pub fn at(&self) -> usize { self.at }

    pub fn kind(&self) -> &Kind { &self.all[self.at].kind }

    /// What names the tab in front whatever its place.
    pub fn id(&self) -> u32 { self.all[self.at].id }

    pub fn id_at(&self, at: usize) -> Option<u32> { self.all.get(at).map(|t| t.id) }

    pub fn kinds(&self) -> impl Iterator<Item = &Kind> { self.all.iter().map(|t| &t.kind) }

    /// Whether there is more than the mailbox.
    pub fn several(&self) -> bool { self.all.len() > 1 }

    /// A tab added behind the others; its place.
    pub fn add(&mut self, kind: Kind, kept: Option<T>) -> usize {
        self.last += 1;
        self.all.push(Tab { id: self.last, kind, kept });
        self.all.len() - 1
    }

    /// The tab `to` put in front, the one left keeping `leaving`: what `to` kept.
    pub fn go(&mut self, to: usize, leaving: Option<T>) -> Option<T> {
        self.all[self.at].kept = leaving;
        self.at = to.min(self.all.len() - 1);
        self.all[self.at].kept.take()
    }

    /// The place of the tab after the one in front, or before it.
    pub fn beside(&self, forward: bool) -> usize { (self.at + if forward { 1 } else { self.all.len() - 1 }) % self.all.len() }

    /// The tab `at` closed, not the mailbox. When it was in front: what the one
    /// before it kept, now in front.
    pub fn close(&mut self, at: usize) -> Option<Option<T>> {
        if at == 0 || at >= self.all.len() { return None; }
        self.all.remove(at);
        let front = self.at == at;
        if self.at >= at { self.at -= 1; }
        front.then(|| self.all[self.at].kept.take())
    }

    /// The tab in front is about another mail.
    pub fn rename(&mut self, subject: &str) { if let Kind::Mail(s) = &mut self.all[self.at].kind { *s = subject.into(); } }

    /// What the tabs behind keep forgotten when it is no longer `good`; a mail goes with its tab.
    pub fn forget(&mut self, good: impl Fn(&T) -> bool) {
        for at in (0..self.all.len()).rev().filter(|&i| i != self.at).collect::<Vec<_>>() {
            if self.all[at].kept.as_ref().is_some_and(|k| !good(k)) { self.all[at].kept = None; if matches!(self.all[at].kind, Kind::Mail(_)) { self.close(at); } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(s: &str) -> Kind { Kind::Mail(s.into()) }

    #[test]
    fn each_keeps_what_it_shows() {
        let mut t = Tabs::default();
        assert!(!t.several());
        let a = t.add(mail("a"), Some(1));
        assert_eq!((t.at(), t.go(a, Some(0)), t.kind()), (0, Some(1), &mail("a")));
        t.rename("b");
        assert_eq!((t.go(0, Some(1)), t.kinds().last()), (Some(0), Some(&mail("b"))));
        assert_eq!((t.beside(true), t.beside(false)), (1, 1));
    }

    #[test]
    fn closed() {
        let mut t = Tabs::default();
        for i in 1..4 { t.add(mail("x"), Some(i)); }
        assert!(t.close(0).is_none() && t.close(9).is_none());
        t.go(2, Some(0));
        let id = t.id();
        // One behind: the one in front stays there
        assert_eq!((t.close(1), t.at(), t.id()), (None, 1, id));
        assert_eq!((t.close(1), t.at(), t.kind()), (Some(Some(0)), 0, &Kind::Mailbox));
        assert_eq!(t.id_at(1), Some(3));
    }

    #[test]
    fn mails_gone_are_forgotten() {
        let mut t = Tabs::default();
        for i in 1..4 { t.add(mail("x"), Some(i)); }
        t.go(2, Some(9));
        t.forget(|k| *k != 1 && *k != 9);
        assert_eq!((t.kinds().count(), t.at()), (3, 1));
        assert_eq!(t.go(0, None), None);
    }
}
