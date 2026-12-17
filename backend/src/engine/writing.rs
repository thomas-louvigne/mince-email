//! The mails written: started, kept as drafts, sent, and filed in the sent folder.

use super::*;

impl Engine {
    // Writing

    pub fn synced(&self) -> Synced { Synced(self.paths.synced(&self.settings())) }

    /// A new mail from `account` (the first one when there is none such).
    pub fn new_draft(&self, account: &str) -> Result<Draft> { self.started(account, Draft::new) }

    pub fn reply(&self, mail: &Mail, all: bool, quoted: &Quoted) -> Result<Draft> {
        let accounts = self.accounts();
        let mine: Vec<String> = accounts.iter().map(|a| a.email.clone()).collect();
        self.started(&answering(&accounts, &mail.envelope), |start| Draft::reply(start, mail, all, &mine, quoted))
    }

    /// `mail` sent on to someone else, its attachments with it.
    pub fn forward(&self, mail: &Mail, header: &str) -> Result<Draft> {
        let mut draft = self.started(&answering(&self.accounts(), &mail.envelope), |start| Draft::forward(start, mail, header))?;
        if !mail.attachments.is_empty() {
            draft.attachments = self.save_attachments(&mail.envelope.id, None, &self.forwarded().place())?.iter().map(|p| p.display().to_string()).collect();
        }
        Ok(draft)
    }

    pub(super) fn started(&self, account: &str, make: impl FnOnce(Start) -> Draft) -> Result<Draft> {
        let accounts = self.accounts();
        let a = accounts.iter().find(|a| a.name == account).or(accounts.first()).ok_or(Error::Config("error_no_account"))?;
        let s = self.settings();
        Ok(make(Start { account: &a.name, format: s.format, html: s.send_html, signature: &self.synced().signature(&a.signature) }))
    }

    pub fn drafts(&self) -> Vec<Saved> { self.synced().drafts() }

    pub fn save_draft(&self, file: Option<&str>, draft: &Draft) -> Result<String> {
        let name = self.synced().save_draft(file, draft)?;
        self.forwarded().keep(draft);
        Ok(name)
    }

    pub fn delete_draft(&self, file: &str) -> Result<()> {
        let (gone, left): (Vec<_>, Vec<_>) = self.drafts().into_iter().partition(|s| s.file == file);
        self.synced().delete_draft(file)?;
        for s in gone { self.forwarded().drop_those_of(&s.draft, &left); }
        Ok(())
    }

    pub(super) fn forwarded(&self) -> Forwarded { Forwarded(self.paths.cache.join("forwarded")) }

    /// `draft` sent, after the time the settings leave to take it back: false when it
    /// was. Its file is removed once it has left. What could not be done after that
    /// (the copy in the sent folder…) is told by an event: sending it again would be worse.
    pub fn send(&self, file: Option<&str>, draft: &Draft) -> Result<bool> {
        let account = self.account(&draft.account)?;
        let message = smtp::message(draft, &account)?;
        let ticket = self.outbox.enter();
        self.remember(acts::Step::Sending(ticket));
        if !self.outbox.wait(ticket, std::time::Duration::from_secs(self.settings().undo_send_seconds.into())) { return Ok(false); }
        let sent = self.deliver(file, draft, &account, &message);
        self.outbox.left(sent.is_ok());
        sent.map(|()| true)
    }

    /// The mails about to leave sent now, before the program ends; false when one could not.
    pub fn finish_sending(&self) -> bool { self.outbox.flush() }

    pub(super) fn deliver(&self, file: Option<&str>, draft: &Draft, account: &Account, message: &lettre::Message) -> Result<()> {
        self.network.send(account, &self.secrets.get(&account.name)?, message)?;
        let raw = message.formatted();
        let id = parse::envelope(MailId::default(), Default::default(), &raw).message_id;
        let after = [
            self.synced().keep_sent(draft, &id),
            file.map_or_else(|| { self.forwarded().drop_those_of(draft, &self.drafts()); Ok(()) }, |f| self.delete_draft(f)),
            self.file_sent(account, draft, &raw),
        ];
        for e in after.into_iter().filter_map(std::result::Result::err) { self.tell(Event::Failed(account.name.clone(), e)); }
        self.tell(Event::Changed);
        Ok(())
    }

    /// The copy in the sent folder of the server, and the mail answered marked so.
    pub(super) fn file_sent(&self, account: &Account, draft: &Draft, raw: &[u8]) -> Result<()> {
        let inbox = if account.only_sends() { self.account(&account.inbox_of)? } else { account.clone() };
        // Sent through another server, that of the inbox knows nothing of it
        let kept = inbox.server_keeps_sent && (&inbox.smtp, inbox.login()) == (&account.smtp, account.login());
        let mut server = self.connect(&inbox.name)?;
        if let Some(sent) = self.store.folder_of(&inbox.name, FolderKind::Sent)? {
            if !kept { server.append(&sent, raw)?; }
            sync::folder(&mut *server, &self.store, &inbox.name, &sent, &|| ())?;
        }
        let Some(answered) = draft.references.last() else { return Ok(()) };
        let probe = Envelope { id: MailId { account: inbox.name.clone(), ..MailId::default() }, message_id: answered.clone(), ..Envelope::default() };
        if let Some(e) = self.store.conversation(&probe)?.into_iter().find(|e| e.message_id == *answered && !e.flags.answered) {
            self.same_numbers(&mut *server, &inbox.name, &e.id.folder)?;
            server.set_flag(&e.id.folder, &[e.id.uid], Flag::Answered, true)?;
            self.store.mark(&e.id, Flag::Answered, true)?;
        }
        Ok(())
    }
}
