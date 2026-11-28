//! The apps request against a local TLS server that the test makes: the server certificate and the client identity are
//! self-signed certificates made by rcgen. The server asks for the client certificate and answers what the test says.

use super::*;
use rustls::crypto::{ring::default_provider, verify_tls12_signature, verify_tls13_signature};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ServerConfig, ServerConnection};
use rustls::{DigitallySignedStruct, DistinguishedName, Error, SignatureScheme, StreamOwned};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::sync::mpsc;
use std::thread;

const APPLIST_XML: &str = include_str!("fixtures/applist.xml");
const NOT_AUTHORIZED_XML: &str = include_str!("fixtures/not_authorized.xml");
const UNIQUEID: &str = "e71259f38987a2ea";
const HOST: &str = "127.0.0.1";

/// What the test server answers to the request.
#[derive(Clone, Copy)]
enum Reply {
    /// HTTP 200 with this body.
    Body(u16, &'static str),
    /// Holds the answer for this long, then closes.
    Stall(Duration),
}

/// Accepts only the client certificate the test expects, and checks the handshake signatures.
#[derive(Debug)]
struct ExpectClient {
    cert: CertificateDer<'static>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for ExpectClient {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        if end_entity.as_ref() == self.cert.as_ref() {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(Error::General("unknown client".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// A self-signed certificate and its key in PEM, made in Rust (rcgen).
fn make_cert(name: &str) -> (Vec<u8>, Vec<u8>) {
    let key = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec![name.to_string()]).unwrap();
    let cert = params.self_signed(&key).unwrap();
    (cert.pem().into_bytes(), key.serialize_pem().into_bytes())
}

/// The fixture of one test: a temp folder for `Moonlight.conf`, the server's certificate, the client identity and a
/// stray certificate.
struct Setup {
    dir: PathBuf,
    server: (Vec<u8>, Vec<u8>),
    identity: (Vec<u8>, Vec<u8>),
    stray: Vec<u8>,
}

fn setup(name: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("luna-applist-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Setup { dir, server: make_cert("server"), identity: make_cert("identity"), stray: make_cert("stray").0 }
}

/// Escapes a value the way QSettings writes `@ByteArray(...)` (quotes when it has `=`, `;` or `,`).
fn qt_bytes(pem: &[u8]) -> String {
    let escaped = String::from_utf8_lossy(pem).replace('"', "\\\"").replace('\n', "\\n");
    let value = format!("@ByteArray({escaped})");
    if value.contains(['=', ';', ',']) {
        format!("\"{value}\"")
    } else {
        value
    }
}

/// A `Moonlight.conf` with the identity (when given) and one host at `HOST` with the `srvcert` (when given).
fn conf(dir: &Path, identity: Option<&(Vec<u8>, Vec<u8>)>, srvcert: Option<&[u8]>) -> PathBuf {
    let mut text = String::from("[General]\nwidth=3840\n");
    if let Some((cert, key)) = identity {
        text.push_str(&format!("uniqueid={UNIQUEID}\ncertificate={}\nkey={}\n", qt_bytes(cert), qt_bytes(key)));
    }
    text.push_str(&format!("hosts\\size=1\nhosts\\1\\hostname=ghost-pc\nhosts\\1\\localaddress={HOST}\n"));
    if let Some(cert) = srvcert {
        text.push_str(&format!("hosts\\1\\srvcert={}\n", qt_bytes(cert)));
    }
    let path = dir.join("Moonlight.conf");
    fs::write(&path, text).unwrap();
    path
}

/// Starts a TLS server on 127.0.0.1 that takes one connection: it wants the client certificate `client`, answers
/// `reply`, and sends the request line it got on the channel. Returns the port and the channel.
fn serve(server: &(Vec<u8>, Vec<u8>), client: &[u8], reply: Reply) -> (u16, mpsc::Receiver<String>) {
    let provider = Arc::new(default_provider());
    let algorithms = provider.signature_verification_algorithms;
    let chain = CertificateDer::pem_slice_iter(&server.0).collect::<Result<Vec<_>, _>>().unwrap();
    let key = PrivateKeyDer::from_pem_slice(&server.1).unwrap();
    let verifier = ExpectClient { cert: CertificateDer::from_pem_slice(client).unwrap().into_owned(), algorithms };
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_client_cert_verifier(Arc::new(verifier))
        .with_single_cert(chain, key)
        .unwrap();
    let listener = TcpListener::bind((HOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen_tx, seen_rx) = mpsc::channel();
    thread::spawn(move || {
        let Ok((sock, _)) = listener.accept() else { return };
        let _ = sock.set_read_timeout(Some(Duration::from_secs(10)));
        let Ok(conn) = ServerConnection::new(Arc::new(config)) else { return };
        let mut tls = StreamOwned::new(conn, sock);
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match tls.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => return, // the handshake was refused, or the request did not come
            }
        }
        let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_string();
        let _ = seen_tx.send(line);
        match reply {
            Reply::Body(status, body) => {
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = tls.write_all(head.as_bytes());
                let _ = tls.write_all(body.as_bytes());
                let _ = tls.flush();
            }
            Reply::Stall(d) => thread::sleep(d),
        }
    });
    (port, seen_rx)
}

#[test]
fn a_paired_host_answers_its_apps_over_the_pinned_tls() {
    let s = setup("ok");
    let (port, seen) = serve(&s.server, &s.identity.0, Reply::Body(200, APPLIST_XML));
    let path = conf(&s.dir, Some(&s.identity), Some(&s.server.0));
    let apps = fetch_at(Some(&path), HOST, port, Duration::from_secs(5)).unwrap();
    let names: Vec<(u32, &str)> = apps.iter().map(|a| (a.id, a.name.as_str())).collect();
    assert_eq!(names, [(881448767, "Desktop"), (1093255277, "Tom & Jerry <Deluxe>"), (7, "")]);
    let line = seen.recv().unwrap();
    assert!(line.starts_with(&format!("GET /applist?uniqueid={UNIQUEID}&uuid=")), "{line}");
    assert!(line.ends_with("HTTP/1.1"), "{line}");
}

#[test]
fn a_server_with_another_certificate_is_refused_as_unreachable() {
    let s = setup("wrong-server");
    let (port, _seen) = serve(&s.server, &s.identity.0, Reply::Body(200, APPLIST_XML));
    // The host is paired with another certificate: the pinned check must refuse the server.
    let path = conf(&s.dir, Some(&s.identity), Some(&s.stray));
    assert_eq!(fetch_at(Some(&path), HOST, port, Duration::from_secs(5)), Err(AppsError::Unreachable));
}

#[test]
fn a_server_that_does_not_know_our_identity_is_unreachable() {
    let s = setup("unknown-client");
    // The server wants another client certificate than the identity in the conf.
    let (port, _seen) = serve(&s.server, &s.stray, Reply::Body(200, APPLIST_XML));
    let path = conf(&s.dir, Some(&s.identity), Some(&s.server.0));
    assert_eq!(fetch_at(Some(&path), HOST, port, Duration::from_secs(5)), Err(AppsError::Unreachable));
}

#[test]
fn a_401_answer_means_not_paired() {
    let s = setup("401");
    let (port, _seen) = serve(&s.server, &s.identity.0, Reply::Body(401, NOT_AUTHORIZED_XML));
    let path = conf(&s.dir, Some(&s.identity), Some(&s.server.0));
    assert_eq!(fetch_at(Some(&path), HOST, port, Duration::from_secs(5)), Err(AppsError::Unreachable));
}

#[test]
fn a_stalled_answer_is_a_timeout_at_the_limit() {
    let s = setup("stall");
    let (port, _seen) = serve(&s.server, &s.identity.0, Reply::Stall(Duration::from_secs(4)));
    let path = conf(&s.dir, Some(&s.identity), Some(&s.server.0));
    let started = Instant::now();
    assert_eq!(fetch_at(Some(&path), HOST, port, Duration::from_secs(1)), Err(AppsError::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
}

#[test]
fn an_answer_that_is_not_a_list_of_apps_is_failed() {
    let s = setup("garbage");
    let (port, _seen) = serve(&s.server, &s.identity.0, Reply::Body(200, "<html>no</html>"));
    let path = conf(&s.dir, Some(&s.identity), Some(&s.server.0));
    assert_eq!(fetch_at(Some(&path), HOST, port, Duration::from_secs(5)), Err(AppsError::Failed));
}

#[test]
fn a_host_that_is_not_paired_or_no_conf_is_unreachable_without_a_request() {
    let s = setup("unpaired");
    // No srvcert for the host: not paired. Nothing listens on this port; the answer is Unreachable at once.
    let path = conf(&s.dir, Some(&s.identity), None);
    let started = Instant::now();
    assert_eq!(fetch_at(Some(&path), HOST, 9, Duration::from_secs(5)), Err(AppsError::Unreachable));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(fetch_at(None, HOST, 9, Duration::from_secs(5)), Err(AppsError::Unreachable));
    assert_eq!(fetch_at(Some(&path), "-x", 9, Duration::from_secs(5)), Err(AppsError::Failed));
}
