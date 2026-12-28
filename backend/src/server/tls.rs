//! The connection to a mail server, encrypted. The IMAP library brings an old `rustls`,
//! which takes certificates known to be false: this one is that of the mails sent.

use crate::{Error, Result};
use imap::extensions::idle::SetReadTimeout;
use imap::{Client, Connection};
use mince_core::account::{Security, Server};
use rustls::{pki_types::ServerName, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

struct Tls(StreamOwned<ClientConnection, TcpStream>);

impl Read for Tls { fn read(&mut self, to: &mut [u8]) -> io::Result<usize> { self.0.read(to) } }

impl Write for Tls {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> { self.0.write(from) }
    fn flush(&mut self) -> io::Result<()> { self.0.flush() }
}

impl SetReadTimeout for Tls {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> imap::Result<()> { self.0.sock.set_read_timeout(timeout).map_err(imap::Error::Io) }
}

/// Who the system trusts to sign certificates.
static TRUSTED: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    trusting(roots)
});

fn trusting(roots: RootCertStore) -> Arc<ClientConfig> {
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions().expect("it has the usual versions");
    Arc::new(config.with_root_certificates(roots).with_no_client_auth())
}

fn network(e: impl std::fmt::Display) -> Error { Error::Network(e.to_string()) }

/// A connection to `server`, its greeting read.
pub fn connect(server: &Server, timeout: Duration) -> Result<Client<Connection>> { connect_with(server, timeout, &TRUSTED) }

fn connect_with(server: &Server, timeout: Duration, config: &Arc<ClientConfig>) -> Result<Client<Connection>> {
    let mut tcp = TcpStream::connect((server.host.as_str(), server.port)).map_err(network)?;
    tcp.set_read_timeout(Some(timeout)).map_err(network)?;
    if server.security == Security::StartTls { ask_for_tls(&mut tcp)?; }
    let stream: Connection = if server.security == Security::None { Box::new(tcp) } else {
        let name = ServerName::try_from(server.host.clone()).map_err(network)?;
        let mut tls = ClientConnection::new(config.clone(), name).map_err(network)?;
        while tls.is_handshaking() { tls.complete_io(&mut tcp).map_err(network)?; }
        Box::new(Tls(StreamOwned::new(tls, tcp)))
    };
    let mut client = Client::new(stream);
    // With STARTTLS it came before
    if server.security == Security::StartTls { client.greeting_read = true; } else { client.read_greeting()?; }
    Ok(client)
}

/// The server asked to encrypt what follows. One that does not is left: nothing was told to it.
fn ask_for_tls(tcp: &mut TcpStream) -> Result<()> {
    line(tcp)?;
    tcp.write_all(b"a STARTTLS\r\n").map_err(network)?;
    loop {
        let answer = line(tcp)?;
        if answer.to_ascii_uppercase().starts_with("A OK") { return Ok(()); }
        if !answer.starts_with('*') { return Err(Error::Server(answer)); }
    }
}

/// A line in clear, read byte by byte: nothing sent before the encryption is taken for what comes after.
fn line(tcp: &mut TcpStream) -> Result<String> {
    let (mut all, mut byte) = (vec![], [0]);
    while all.len() < 8192 {
        tcp.read_exact(&mut byte).map_err(network)?;
        if byte == *b"\n" { return Ok(String::from_utf8_lossy(&all).trim_end().to_string()); }
        all.extend(byte);
    }
    Err(Error::Network("STARTTLS".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::PrivatePkcs8KeyDer;
    use rustls::{ServerConfig, ServerConnection};
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A server of one connection, that answers `start` to STARTTLS; who trusts its certificate.
    fn host(security: Security, start: &'static str) -> (Server, Arc<ClientConfig>) {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(made.cert.der().clone()).unwrap();
        let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions().unwrap()
            .with_no_client_auth().with_single_cert(vec![made.cert.der().clone()], PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()).into()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || -> io::Result<()> {
            let (mut tcp, _) = listener.accept()?;
            if security == Security::StartTls {
                tcp.write_all(b"* OK hello\r\n")?;
                BufReader::new(tcp.try_clone()?).read_line(&mut String::new())?;
                tcp.write_all(start.as_bytes())?;
            }
            let mut tls = StreamOwned::new(ServerConnection::new(Arc::new(config)).unwrap(), tcp);
            if security == Security::Tls { tls.write_all(b"* OK hello\r\n")?; }
            let mut said = String::new();
            let mut input = BufReader::new(tls);
            input.read_line(&mut said)?;
            let tag = said.split(' ').next().unwrap_or_default().to_string();
            input.get_mut().write_all(format!("{tag} OK in\r\n").as_bytes())?;
            input.get_mut().flush()
        });
        (Server::new("localhost", port, security), trusting(roots))
    }

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn encrypted_from_the_start_or_after() {
        for security in [Security::Tls, Security::StartTls] {
            let (server, trust) = host(security, "* BYE no, wait\r\na OK go\r\n");
            assert!(connect_with(&server, SOON, &trust).unwrap().login("me", "secret").is_ok(), "{security:?}");
        }
    }

    #[test]
    fn nothing_is_told_to_a_server_not_trusted() {
        let refused = |e: Option<Error>| assert!(matches!(&e, Some(Error::Network(why)) if why.contains("certificate")), "{e:?}");
        for security in [Security::Tls, Security::StartTls] { refused(connect(&host(security, "a OK\r\n").0, SOON).err()); }
        // Trusted, under another name
        let (server, trust) = host(Security::Tls, "");
        refused(connect_with(&Server { host: "127.0.0.1".into(), ..server }, SOON, &trust).err());
        // It can't encrypt, or something was slipped in before it did
        let (server, trust) = host(Security::StartTls, "a BAD what\r\n");
        assert_eq!(connect_with(&server, SOON, &trust).err(), Some(Error::Server("a BAD what".into())));
        let (server, trust) = host(Security::StartTls, "a OK go\r\n* OK slipped in\r\n");
        assert!(matches!(connect_with(&server, SOON, &trust).err(), Some(Error::Network(_))));
    }

    #[test]
    #[ignore = "asks the real Internet, without a login: cargo test real_mails -- --ignored"]
    fn real_mails() {
        for (host, port, security) in [("imap.gmail.com", 993, Security::Tls), ("imap.mailbox.org", 143, Security::StartTls)] { assert_eq!(connect(&Server::new(host, port, security), SOON).err(), None, "{host}"); }
    }
}
