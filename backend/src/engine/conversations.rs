//! A conversation that follows its first mail, when the settings say so: tagged as it
//! is, and out of the spam when it is not there.

use super::acts::Trace;
use super::*;
use mince_core::wire::Action;

/// Where a mail is not filed: one only there gets no tag, and tells nothing of its answers.
const ASIDE: [FolderKind; 3] = [FolderKind::Junk, FolderKind::Trash, FolderKind::Drafts];

fn same(a: &Envelope, b: &Envelope) -> bool { a.id == b.id || !a.message_id.is_empty() && a.message_id == b.message_id }

impl Engine {
    /// The places of a mail, its copies too.
    fn places(&self, id: &MailId) -> Result<Vec<(MailId, FolderKind)>> {
        let here = self.store.folders()?.into_iter().find(|f| f.account == id.account && f.name == id.folder).map(|f| (id.clone(), f.kind));
        Ok(here.into_iter().chain(self.store.copies(id)?.into_iter().map(|c| (c.id, c.kind))).collect())
    }

    /// Where it is filed, if it is somewhere.
    fn filed(&self, id: &MailId) -> Result<Option<MailId>> { Ok(self.places(id)?.into_iter().find(|(_, k)| !ASIDE.contains(k)).map(|(id, _)| id)) }

    /// Where it is in the spam, if it is only there.
    fn only_spam(&self, id: &MailId) -> Result<Option<MailId>> {
        if self.filed(id)?.is_some() { return Ok(None); }
        Ok(self.places(id)?.into_iter().find(|(_, k)| *k == FolderKind::Junk).map(|(id, _)| id))
    }

    /// `ids`, and the rest of the conversations whose first mail is one of them, when
    /// `action` is for all of them.
    pub(super) fn with_answers(&self, ids: &[MailId], action: &Action) -> Result<Vec<MailId>> {
        let (s, mut all) = (self.settings(), ids.to_vec());
        let tags = matches!(action, Action::Tag(_, true));
        if !(tags && s.tag_conversations || *action == Action::NotSpam && s.unspam_conversations) { return Ok(all); }
        for id in ids {
            let Some(e) = self.store.envelope(id)? else { continue };
            let thread = self.store.conversation(&e)?;
            if !thread.first().is_some_and(|first| same(first, &e)) { continue; }
            for answer in thread.iter().filter(|a| !same(a, &e)) {
                let place = if tags { self.filed(&answer.id)? } else { self.only_spam(&answer.id)? };
                all.extend(place.filter(|p| !all.contains(p)));
            }
        }
        Ok(all)
    }

    /// The mails that just arrived made to follow the first of their conversation; those
    /// taken out of the spam. Only these: what the user did to the others stays.
    // shortcut: a mail put in the spam by another program looks like one that arrives there,
    // and comes back; to tell them apart, remember the Message-IDs that left a folder.
    pub(super) fn follow_first(&self, arrived: &[Envelope]) -> Result<Vec<Envelope>> {
        let (s, mut freed) = (self.settings(), vec![]);
        if !s.tag_conversations && !s.unspam_conversations { return Ok(freed); }
        for e in arrived {
            let thread = self.store.conversation(e)?;
            let Some(first) = thread.first().filter(|f| !same(f, e)) else { continue };
            if self.filed(&first.id)?.is_none() { continue; }
            let mut place = self.filed(&e.id)?;
            if s.unspam_conversations && let Some(spam) = self.only_spam(&e.id)? {
                let mut trace = Trace::default();
                self.perform(&[spam], &Action::NotSpam, &mut trace)?;
                place = trace.moved.pop().map(|(_, new)| new);
                if let Some(id) = &place { freed.extend(self.store.envelope(id)?); }
            }
            let (Some(place), true) = (place, s.tag_conversations) else { continue };
            for tag in first.tags.iter().filter(|t| !e.tags.contains(t)) {
                self.perform(std::slice::from_ref(&place), &Action::Tag(tag.clone(), true), &mut Trace::default())?;
            }
        }
        Ok(freed)
    }
}
