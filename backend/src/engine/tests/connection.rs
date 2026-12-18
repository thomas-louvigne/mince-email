//! The connections tried, nothing kept.

use super::*;
use mince_core::account::{Security, Server, Service};
use mince_core::contact::CardServer;

#[test]
fn each_server_tried_alone() {
    let b = bench();
    let account = b.engine.accounts().remove(0);
    let test = |service, was, a: &Account, password| b.engine.test_account(service, was, a, password);
    for service in [Service::Imap, Service::Smtp] {
        assert_eq!(test(service, None, &account, "secret"), Ok(()));
        // The password known is used when none is typed
        assert_eq!(test(service, Some("work"), &account, ""), Ok(()));
        assert_eq!(test(service, None, &account, ""), Err(Error::NoPassword));
        assert!(matches!(test(service, Some("work"), &account, "wrong"), Err(Error::Login(_))));
    }
    // A password never goes in clear, and only the server tried matters
    let clear = Account { smtp: Server::new("smtp.x.org", 25, Security::None), ..account };
    assert_eq!(test(Service::Smtp, None, &clear, "secret"), Err(Error::Config("account_not_encrypted")));
    assert_eq!(test(Service::Imap, None, &clear, "secret"), Ok(()));
    assert_eq!(b.engine.test_account(Service::Imap, None, &Account::default(), "secret"), Err(Error::Config("account_no_server")));
    assert_eq!(b.engine.accounts().len(), 1);
}

#[test]
fn the_server_of_the_contacts() {
    let b = bench();
    let server = CardServer { account: "work".into(), ..CardServer::typed("dav.org", "me") };
    assert!(matches!(b.engine.test_contacts(&server, "wrong"), Err(Error::Login(_))));
    assert_eq!(b.engine.test_contacts(&server, "secret"), Ok(()));
    assert_eq!(b.engine.test_contacts(&CardServer::typed("http://dav.org", "me"), "secret"), Err(Error::Config("error_contacts_not_encrypted")));
    assert_eq!(b.engine.test_contacts(&CardServer::default(), "secret"), Err(Error::Config("account_no_server")));
    assert!(!b.engine.settings().contacts.is_set());
}
