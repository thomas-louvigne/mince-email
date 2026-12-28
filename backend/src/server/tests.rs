//! The IMAP spoken over a real connection, to a small server written here.

mod web;

use super::*;
use mince_core::account::{Security, Server as Address};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

type Mails = BTreeMap<u32, (BTreeSet<String>, Vec<u8>)>;

struct Host { capabilities: &'static str, folders: Mutex<BTreeMap<String, Mails>>, said: Mutex<Vec<String>> }

/// A server with two mails in its inbox, and an account for it.
fn host(capabilities: &'static str) -> (Arc<Host>, Account) {
    let mail = |flags: &[&str], raw: &str| (flags.iter().map(|f| f.to_string()).collect(), raw.as_bytes().to_vec());
    let inbox = [(3, mail(&["\\Seen"], "Subject: a\r\n\r\nline) {3}\r\n")), (7, mail(&["\\Flagged", "\\Answered"], "Subject: b\r\n\r\né"))].into();
    let host = Arc::new(Host { capabilities, folders: Mutex::new([("INBOX".to_string(), inbox), ("My trash".to_string(), Mails::new())].into()), said: Mutex::default() });
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let account = Account { email: "me@x.org".into(), imap: Address::new("127.0.0.1", listener.local_addr().unwrap().port(), Security::None), ..Account::default() };
    let served = host.clone();
    std::thread::spawn(move || for stream in listener.incoming().flatten() { let host = served.clone(); std::thread::spawn(move || { let _ = host.serve(stream); }); });
    (host, account)
}

impl Host {
    fn serve(&self, mut out: TcpStream) -> std::io::Result<()> {
        let mut input = BufReader::new(out.try_clone()?);
        let mut folder = String::new();
        write!(out, "* OK ready\r\n")?;
        loop {
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 { return Ok(()); }
            let line = line.trim_end();
            let (tag, command) = line.split_once(' ').unwrap_or((line, ""));
            self.said.lock().unwrap().push(command.to_string());
            let mut folders = self.folders.lock().unwrap();
            let words: Vec<&str> = command.split(' ').collect();
            let quoted = |n: usize| command.split('"').nth(n * 2 + 1).unwrap_or_default().to_string();
            match words.as_slice() {
                ["LOGIN", ..] if quoted(1) != "secret" => { write!(out, "{tag} NO wrong password\r\n")?; continue; }
                ["LOGIN", ..] => {}
                ["CAPABILITY"] => write!(out, "* CAPABILITY IMAP4rev1 {}\r\n", self.capabilities)?,
                ["LIST", ..] => write!(out, "* LIST (\\HasNoChildren) \"/\" INBOX\r\n* LIST (\\Trash) \"/\" \"My trash\"\r\n* LIST (\\Noselect) \"/\" \"[Top]\"\r\n")?,
                ["SELECT", ..] => {
                    folder = quoted(0);
                    let Some(mails) = folders.get(&folder) else { write!(out, "{tag} NO no such folder\r\n")?; continue; };
                    write!(out, "* {} EXISTS\r\n* 0 RECENT\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 42] ok\r\n", mails.len())?;
                }
                ["UID", "FETCH", uids, what @ ..] => for (n, (uid, (flags, raw))) in folders[&folder].iter().enumerate() {
                    if *uids != "1:*" && !uids.split(',').any(|u| u == uid.to_string()) { continue; }
                    if what.concat().contains("BODY.PEEK[]") {
                        write!(out, "* {} FETCH (UID {uid} BODY[] {{{}}}\r\n", n + 1, raw.len())?;
                        out.write_all(raw)?;
                        write!(out, ")\r\n")?;
                    } else { write!(out, "* {} FETCH (UID {uid} FLAGS ({}))\r\n", n + 1, flags.iter().cloned().collect::<Vec<_>>().join(" "))?; }
                },
                ["CREATE", ..] => { folders.insert(quoted(0), Mails::new()); }
                ["RENAME", ..] => { let mails = folders.remove(&quoted(0)).unwrap(); folders.insert(quoted(1), mails); }
                ["DELETE", ..] => { folders.remove(&quoted(0)).unwrap(); }
                ["UNSUBSCRIBE", ..] => {}
                ["SUBSCRIBE", ..] => { write!(out, "{tag} NO not here\r\n")?; continue; }
                ["UID", "STORE", uids, how, flag] => for uid in uids.split(',') {
                    let flags = &mut folders.get_mut(&folder).unwrap().get_mut(&uid.parse().unwrap()).unwrap().0;
                    let flag = flag.trim_matches(['(', ')']);
                    if how.starts_with('+') { flags.insert(flag.into()); } else { flags.remove(flag); }
                },
                ["UID", how @ ("MOVE" | "COPY"), uids, ..] => for uid in uids.split(',') {
                    let uid = uid.parse().unwrap();
                    let mail = folders[&folder][&uid].clone();
                    if *how == "MOVE" { folders.get_mut(&folder).unwrap().remove(&uid); }
                    folders.get_mut(&quoted(0)).unwrap().insert(uid + 100, mail);
                },
                ["UID", "EXPUNGE", uid] => { folders.get_mut(&folder).unwrap().remove(&uid.parse().unwrap()); }
                ["APPEND", ..] => {
                    let size: usize = command.rsplit('{').next().unwrap().trim_end_matches('}').parse().unwrap();
                    write!(out, "+ go on\r\n")?;
                    let mut raw = vec![0; size + 2];
                    input.read_exact(&mut raw)?;
                    raw.truncate(size);
                    folders.get_mut(&quoted(0)).unwrap().insert(1, (["\\Seen".to_string()].into(), raw));
                }
                ["IDLE"] => {
                    write!(out, "+ idling\r\n* 3 EXISTS\r\n")?;
                    let mut done = String::new();
                    input.read_line(&mut done)?;
                }
                _ => { write!(out, "{tag} BAD what?\r\n")?; continue; }
            }
            write!(out, "{tag} OK done\r\n")?;
        }
    }

    fn uids(&self, folder: &str) -> Vec<u32> { self.folders.lock().unwrap()[folder].keys().copied().collect() }

    fn was_told(&self, start: &str) -> bool { self.said.lock().unwrap().iter().any(|c| c.starts_with(start)) }
}

#[test]
fn folders_and_mails_are_read() {
    let (host, account) = host("UIDPLUS MOVE IDLE");
    let mut s = Network.server(&account, "secret").unwrap();
    let folders = s.folders().unwrap();
    assert_eq!(folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["INBOX", "My trash"]);
    assert!(folders[1].attributes.contains(&"\\Trash".to_string()));
    assert_eq!((folders[0].sign, s.validity("INBOX").unwrap()), (Some('/'), 42));
    let state = s.state("INBOX").unwrap();
    assert_eq!((state.validity, state.flags.len()), (42, 2));
    assert_eq!((state.flags[&3], state.flags[&7]), (Flags { seen: true, ..Flags::default() }, Flags { starred: true, answered: true, ..Flags::default() }));
    assert_eq!(s.state("My trash").unwrap().flags.len(), 0);
    let mails = s.fetch("INBOX", &[7, 3, 99]).unwrap();
    assert_eq!(mails, [(3, b"Subject: a\r\n\r\nline) {3}\r\n".to_vec()), (7, "Subject: b\r\n\r\né".as_bytes().to_vec())]);
    assert!(s.fetch("INBOX", &[]).unwrap().is_empty());
    assert!(matches!(s.state("Nowhere"), Err(Error::Server(_))));
    assert!(!host.was_told("UID STORE"), "reading changes nothing");
}

#[test]
fn flags_moves_and_deletions() {
    let (host, account) = host("UIDPLUS MOVE IDLE");
    let mut s = Network.server(&account, "secret").unwrap();
    s.set_flag("INBOX", &[7], Flag::Seen, true).unwrap();
    s.set_flag("INBOX", &[7], Flag::Starred, false).unwrap();
    assert_eq!(s.state("INBOX").unwrap().flags[&7], Flags { seen: true, answered: true, ..Flags::default() });
    s.judge("INBOX", &[7], false).unwrap();
    assert!(host.was_told("UID STORE 7 -FLAGS ($Junk)") && host.was_told("UID STORE 7 +FLAGS ($NotJunk)"));
    s.move_to("INBOX", &[7], "My trash").unwrap();
    s.delete("My trash", &[107]).unwrap();
    s.append("My trash", b"Subject: c\r\n\r\nx").unwrap();
    assert_eq!((host.uids("INBOX"), host.uids("My trash")), (vec![3], vec![1]));
    assert!(s.state("My trash").unwrap().flags[&1].seen);
    s.wait("INBOX", Duration::from_secs(5)).unwrap();
    assert!(host.was_told("IDLE"));
}

#[test]
fn several_copied_to_a_new_folder() {
    let (host, account) = host("UIDPLUS MOVE");
    let mut s = Network.server(&account, "secret").unwrap();
    s.create(None, "&AMk-t&AOk- 2026").unwrap();
    s.create(Some("&AMk-t&AOk- 2026"), "May").unwrap();
    assert!(host.uids("&AMk-t&AOk- 2026/May").is_empty());
    s.rename("&AMk-t&AOk- 2026/May", "June").unwrap();
    s.remove("June").unwrap();
    assert!(!host.folders.lock().unwrap().keys().any(|f| f.contains("June") || f.contains("May")));
    s.set_flag("INBOX", &[3, 7], Flag::Starred, true).unwrap();
    s.copy("INBOX", &[3, 7], "&AMk-t&AOk- 2026").unwrap();
    assert_eq!((host.uids("&AMk-t&AOk- 2026"), host.uids("INBOX")), (vec![103, 107], vec![3, 7]));
    assert!(s.state("INBOX").unwrap().flags.values().all(|f| f.starred));
}

#[test]
fn a_server_of_old() {
    let (host, account) = host("");
    let mut s = Network.server(&account, "secret").unwrap();
    s.move_to("INBOX", &[3], "My trash").unwrap();
    // Copied, then marked deleted: nothing of others is expunged, and it is seen as gone
    assert!(!host.was_told("EXPUNGE") && !host.was_told("UID EXPUNGE") && !host.was_told("UID MOVE"));
    assert_eq!(host.uids("My trash"), [103]);
    assert_eq!(s.state("INBOX").unwrap().flags.keys().copied().collect::<Vec<_>>(), [7]);
    s.wait("INBOX", Duration::from_millis(1)).unwrap();
}

#[test]
fn connections_refused() {
    let (_host, account) = host("");
    assert_eq!(Network.server(&account, "nope").err(), Some(Error::Login("wrong password".into())));
    let far = Account { imap: Address::new("mail.example.org", 143, Security::None), ..account.clone() };
    assert_eq!(Network.server(&far, "secret").err(), Some(Error::Config("account_not_encrypted")));
    let closed = Account { imap: Address::new("127.0.0.1", 1, Security::None), ..account.clone() };
    assert!(matches!(Network.server(&closed, "secret").err(), Some(Error::Network(_))));
    let plain = Account { imap: Address { security: Security::Tls, ..account.imap.clone() }, ..account };
    assert!(Network.server(&plain, "secret").is_err());
}
