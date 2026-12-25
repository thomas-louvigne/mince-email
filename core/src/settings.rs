//! The settings (`settings.yaml`). One missing from the file has its default value.

use crate::contact::CardServer;
use crate::layout::Layout;
use crate::mail::Address;
use crate::tags::Colors;
use crate::Format;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The language of the interface: `en`, `fr`, or a file of `languages/`.
    pub language: String,
    /// A built-in theme or a file of `themes/`.
    pub theme: String,
    /// A built-in profile of shortcuts or a file of `keybindings/`.
    pub keybindings: String,
    /// The format new mails are written in.
    pub format: Format,
    /// Mails are sent as HTML (with their text), else as text alone.
    pub send_html: bool,
    /// The file of `signatures/` put under the new mails of the accounts that have none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    /// The mails of the last days are also files of the synced folder: how many
    /// days, 0 for none.
    pub recent_days: u32,
    /// The format of those files.
    pub recent_format: Format,
    /// The folder of the drafts, the mails sent, the signatures and the mails
    /// kept; empty: `Mails` in the user's documents.
    pub folder: String,
    /// The folder attachments were last saved in, proposed for the next ones;
    /// empty, or gone: the downloads of the system.
    pub downloads: String,
    /// Minutes between two looks at the folders other than the inbox, which is watched.
    pub sync_minutes: u32,
    pub notifications: bool,
    /// Look for a new version of the program at start.
    pub check_updates: bool,
    /// The new version the user does not want: not offered again.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub skipped_version: String,
    /// Seconds a mail sent waits before it leaves, so that it can be taken back; 0: none.
    pub undo_send_seconds: u32,
    /// Show the images mails load from the Internet: it tells their senders they are read.
    pub remote_images: bool,
    /// The addresses whose mails show them all the same.
    pub image_senders: Vec<String>,
    /// The name of the browser that opens the links; empty, or no longer installed: that of the system.
    pub browser: String,
    /// A link of a mail followed is told: seen and heard.
    pub link_feedback: bool,
    /// Mails grouped by conversation.
    pub conversations: bool,
    /// The tags of the first mail of a conversation are put on its answers.
    pub tag_conversations: bool,
    /// The answers to a first mail that is not a spam are taken out of the spam.
    pub unspam_conversations: bool,
    /// Who writes to the user is put in the contacts.
    pub collect_contacts: bool,
    /// The contacts under their labels, else one after the other.
    pub contacts_by_label: bool,
    /// The mail read beside the list (three columns), else in its place (two).
    pub beside: bool,
    /// A mail is marked read when it is opened.
    pub mark_read: bool,
    pub line_numbers: bool,
    /// The size of the text in the window, in pixels.
    pub font_size: u32,
    /// The widths of the left, middle and right columns, in percent of the screen.
    pub widths: [u16; 3],
    pub layout: Layout,
    /// The server of the contacts, when there is one.
    #[serde(skip_serializing_if = "is_none")]
    pub contacts: CardServer,
    /// The colours of the tags, by their names: one of `tags::COLORS`.
    #[serde(skip_serializing_if = "Colors::is_empty")]
    pub tag_colors: Colors,
}

fn is_none(server: &CardServer) -> bool { !server.is_set() }

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(), theme: "metro".into(), keybindings: "classic".into(),
            format: Format::Markdown, send_html: true, signature: String::new(), recent_days: 30, recent_format: Format::Org, folder: String::new(), downloads: String::new(),
            sync_minutes: 5, notifications: true, check_updates: true, skipped_version: String::new(), undo_send_seconds: 10, remote_images: false, image_senders: vec![], browser: String::new(), link_feedback: true, conversations: true, tag_conversations: false, unspam_conversations: false, collect_contacts: false, contacts_by_label: false, beside: true, mark_read: true,
            line_numbers: false, font_size: 15, widths: [18, 30, 17], layout: Layout::usual(), contacts: CardServer::default(), tag_colors: Colors::new(),
        }
    }
}

impl Settings {
    /// The settings of a file, and what is wrong with it: then the defaults are used.
    pub fn read(yaml: &str) -> (Self, Option<String>) {
        if yaml.trim().is_empty() { return (Self::default(), None); }
        match serde_yaml_ng::from_str::<Self>(yaml) {
            Ok(mut s) => { s.fit(); (s, None) }
            Err(e) => (Self::default(), Some(e.to_string())),
        }
    }

    pub fn write(&self) -> Result<String, String> { serde_yaml_ng::to_string(self).map_err(|e| e.to_string()) }

    /// Whether the mails of `sender` show their remote images.
    pub fn shows_images_of(&self, sender: &Address) -> bool { self.image_senders.iter().any(|s| sender.same(s)) }

    /// Values typed by hand brought back to what the interface can show.
    pub fn fit(&mut self) {
        self.layout.complete();
        self.font_size = self.font_size.clamp(8, 40);
        self.sync_minutes = self.sync_minutes.max(1);
        self.undo_send_seconds = self.undo_send_seconds.min(60);
        for w in &mut self.widths { *w = (*w).clamp(8, 40); }
        // Room left for the mail itself
        while self.widths.iter().sum::<u16>() > 80 { for w in &mut self.widths { *w = (*w).saturating_sub(1).max(8); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Frame;

    #[test]
    fn missing_settings_are_the_defaults() {
        assert_eq!(Settings::read(" "), (Settings::default(), None));
        let (s, wrong) = Settings::read("recent_days: 7\nformat: org\nlayout:\n  left: [mails]\n");
        assert_eq!((s.recent_days, s.format, s.send_html, s.link_feedback, wrong), (7, Format::Org, true, true, None));
        assert_eq!(s.layout.left, [Frame::Mails, Frame::Actions, Frame::Folders]);
        assert_eq!(Settings::read(&s.write().unwrap()).0, s);
    }

    #[test]
    fn a_wrong_file_is_told() {
        let (s, wrong) = Settings::read("recent_days: many");
        assert_eq!(s, Settings::default());
        assert!(wrong.unwrap().contains("recent_days"));
    }

    #[test]
    fn senders_whose_images_are_shown() {
        let (s, _) = Settings::read("image_senders: [Ann@x.org]");
        let of = |email: &str| s.shows_images_of(&Address::new("Ann", email));
        assert!(of("ann@X.org") && !of("ann@x.org.evil.com") && !of(""));
    }

    #[test]
    fn values_fit_the_screen() {
        let (s, _) = Settings::read("font_size: 900\nwidths: [90, 90, 90]\nsync_minutes: 0");
        assert_eq!((s.font_size, s.sync_minutes), (40, 1));
        assert!(s.widths.iter().sum::<u16>() <= 80);
    }
}
