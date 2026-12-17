//! Requests to a web server, as they go on the wire.

use crate::server::{Connect, Network, Request};
use crate::Error;
use std::io::{Read, Write};

/// A server that gives `answer` to one request, which it returns.
fn once(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
    let host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/book/", host.local_addr().unwrap());
    (url, std::thread::spawn(move || {
        let (mut s, _) = host.accept().unwrap();
        let (mut got, mut some) = (String::new(), [0; 4096]);
        while !got.ends_with("</x>") { let n = s.read(&mut some).unwrap(); got.push_str(std::str::from_utf8(&some[..n]).unwrap()); }
        s.write_all(answer.as_bytes()).unwrap();
        got
    }))
}

fn ask(url: &str) -> crate::Result<crate::server::Answer> {
    Network.web(&Request { method: "PROPFIND", url, login: "é", password: "a:b", headers: &[("Depth", "1")], body: "<x></x>" })
}

#[test]
fn a_request_and_its_answer() {
    let (url, host) = once("HTTP/1.1 207 Multi-Status\r\nContent-Length: 4\r\nConnection: close\r\n\r\n<é>");
    let a = ask(&url).unwrap();
    assert_eq!((a.status, a.body.as_str(), a.location.as_str()), (207, "<é>", ""));
    let got = host.join().unwrap();
    assert!(got.starts_with("PROPFIND /book/ HTTP/1.1\r\n"), "{got}");
    for header in ["depth: 1", "authorization: basic w6k6ytpi", "content-type: application/xml"] { assert!(got.to_lowercase().contains(header), "{header} in {got}"); }
}

#[test]
fn neither_followed_nor_refused_by_itself() {
    let (url, _host) = once("HTTP/1.1 302 Found\r\nLocation: /there\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let a = ask(&url).unwrap();
    assert_eq!((a.status, a.location.as_str()), (302, "/there"));
    let (url, _host) = once("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    assert_eq!(ask(&url).unwrap().status, 401);
    assert!(matches!(ask("http://127.0.0.1:1/"), Err(Error::Network(_))));
}

#[test]
#[ignore = "asks the real Internet, without a login: cargo test real_contacts -- --ignored"]
fn real_contacts() {
    use crate::carddav::Client;
    use mince_core::contact::CardServer;
    let server = CardServer::typed("sync.infomaniak.com", "");
    assert_eq!(Client::new(&Network, &server, "").books(&server.url), Err(Error::Login(String::new())));
}
