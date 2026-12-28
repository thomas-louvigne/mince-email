//! The attachments saved in a chosen folder, and drawn; the remote images.

use super::*;
use crate::testing::pictures;

#[test]
fn attachments_saved_where_the_user_chose() {
    let b = bench();
    let other = b.engine.paths.downloads.with_file_name("Other");
    assert_eq!(b.engine.downloads(), b.engine.paths.downloads);
    assert_eq!(b.engine.download(&all(&b), None, &other).unwrap(), [other.join("notes.txt")]);
    assert_eq!((b.engine.downloads(), b.engine.files.settings().0.downloads), (other.clone(), other.display().to_string()));
    // Gone, it is no longer proposed
    std::fs::remove_dir_all(&other).unwrap();
    assert_eq!(b.engine.downloads(), b.engine.paths.downloads);
}

#[test]
fn attachments_drawn() {
    let b = bench();
    b.fake.world().put("INBOX", pictures());
    b.engine.sync_all();
    let id = inbox(&b).into_iter().find(|e| e.subject == "Photos").unwrap().id;
    let size = |i| b.engine.preview(&id, i).map(|p| (p.width(), p.height()));
    assert_eq!((size(0), size(1)), (Ok((40, 20)), Ok((600, 1200))));
    for none in [2, 3, 9] { assert_eq!(size(none), Err(Error::Config("no_preview"))); }
}

#[test]
fn remote_images_of_a_sender() {
    let b = bench();
    let blocked = |id: &MailId| b.engine.open(id, false).unwrap().blocked_images;
    assert!(blocked(&all(&b)));
    for _ in 0..2 { assert_eq!(b.engine.always_show_images(&all(&b)), Ok("ann@x.org".into())); }
    assert_eq!(b.engine.files.settings().0.image_senders, ["ann@x.org"]);
    assert!(!blocked(&all(&b)));
    // The server says that another sent it
    let false_one = ["Authentication-Results: mx.x.org; dmarc=fail\r\n".as_bytes(), &String::from_utf8_lossy(MIXED).replace("<m@x>", "<false@x>").into_bytes()].concat();
    b.fake.world().put("INBOX", false_one);
    b.engine.sync_all();
    let id = inbox(&b).into_iter().find(|e| e.message_id == "false@x").unwrap().id;
    assert!(blocked(&id) && b.engine.open(&id, false).unwrap().doubtful && !b.engine.open(&all(&b), false).unwrap().doubtful);
    // In the spam, who sent it is not sure
    b.fake.world().put("Junk", MIXED.to_vec());
    b.engine.sync_all();
    let junk = b.engine.folders().unwrap().into_iter().find(|f| f.kind == FolderKind::Junk).expect("a spam folder").name;
    assert!(blocked(&b.engine.mails(&folder("work", &junk)).unwrap()[0].id));
}
