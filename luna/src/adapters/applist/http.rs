//! The HTTP/1.1 GET of the apps request over TLS, with one deadline for the whole call (connect, handshake, request
//! and the answer). It sends `Connection: close`; the body ends at `Content-Length`, at the chunked terminator, or at
//! the close of the peer. An answer over `MAX_BODY` bytes is refused.

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Largest answer read. The apps XML is a few KiB; more is not a list of apps.
const MAX_BODY: usize = 1 << 20;

/// Why the request gave no answer: `Unreachable` (no connection, or the TLS handshake refused, which includes a
/// certificate that is not the paired one), `Timeout` (the deadline passed), `Invalid` (the answer is not HTTP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpError {
    Unreachable,
    Timeout,
    Invalid,
}

/// The status code and the body of an answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The socket with the deadline applied to every read and write: each call gets what is left of it.
struct Timed {
    tcp: TcpStream,
    deadline: Instant,
}

impl Timed {
    fn arm(&self) -> io::Result<()> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "deadline"))?;
        self.tcp.set_read_timeout(Some(left))?;
        self.tcp.set_write_timeout(Some(left))
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.arm()?;
        self.tcp.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.arm()?;
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// `GET <target>` on `address:port` over TLS with `config`, within `timeout` in all.
pub fn get(
    address: &str,
    port: u16,
    target: &str,
    config: Arc<ClientConfig>,
    timeout: Duration,
) -> Result<Answer, HttpError> {
    let deadline = Instant::now() + timeout;
    let target_addr = (address, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or(HttpError::Unreachable)?;
    let tcp = TcpStream::connect_timeout(&target_addr, timeout).map_err(classify)?;
    let name = ServerName::try_from(address.to_string()).map_err(|_| HttpError::Unreachable)?;
    let conn = ClientConnection::new(config, name).map_err(|_| HttpError::Unreachable)?;
    let mut tls = StreamOwned::new(conn, Timed { tcp, deadline });
    let request = format!("GET {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    tls.write_all(request.as_bytes()).map_err(classify)?;
    let raw = read_answer(&mut tls)?;
    parse_answer(&raw)
}

/// Reads until the answer is complete, the peer closes, or the deadline passes. A peer that closes without a TLS
/// close_notify ends the answer too; an answer with no bytes at all is unreachable.
fn read_answer<S: Read>(tls: &mut S) -> Result<Vec<u8>, HttpError> {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match tls.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() > MAX_BODY + 4096 {
                    return Err(HttpError::Invalid);
                }
                if complete(&raw) {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                if raw.is_empty() {
                    return Err(classify(e));
                }
                break;
            }
        }
    }
    Ok(raw)
}

/// True when the head is in and the body has its `Content-Length` bytes.
fn complete(raw: &[u8]) -> bool {
    let Some(end) = find(raw, b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
    matches!(length, Some(n) if raw.len() - end - 4 >= n)
}

/// Splits the status and the body, and decodes a chunked body.
fn parse_answer(raw: &[u8]) -> Result<Answer, HttpError> {
    let end = find(raw, b"\r\n\r\n").ok_or(HttpError::Invalid)?;
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.lines();
    let status_line = lines.next().ok_or(HttpError::Invalid)?;
    let mut parts = status_line.split(' ');
    let version = parts.next().unwrap_or_default();
    let status = parts.next().and_then(|s| s.parse::<u16>().ok()).ok_or(HttpError::Invalid)?;
    if !version.starts_with("HTTP/1.") {
        return Err(HttpError::Invalid);
    }
    let headers: Vec<String> = lines.map(|l| l.to_ascii_lowercase()).collect();
    let chunked = headers.iter().any(|h| h.starts_with("transfer-encoding:") && h.contains("chunked"));
    let body = &raw[end + 4..];
    let body = if chunked {
        decode_chunked(body)?
    } else {
        let length = headers
            .iter()
            .find_map(|h| h.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
        match length {
            Some(n) if n <= body.len() => body[..n].to_vec(),
            Some(_) => return Err(HttpError::Invalid),
            None => body.to_vec(),
        }
    };
    if body.len() > MAX_BODY {
        return Err(HttpError::Invalid);
    }
    Ok(Answer { status, body })
}

/// The chunks of a `Transfer-Encoding: chunked` body, up to the zero-size chunk.
fn decode_chunked(mut body: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut out = Vec::new();
    loop {
        let line_end = find(body, b"\r\n").ok_or(HttpError::Invalid)?;
        let size_text = String::from_utf8_lossy(&body[..line_end]).into_owned();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or_default().trim(), 16)
            .map_err(|_| HttpError::Invalid)?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 || out.len() + size > MAX_BODY {
            return Err(HttpError::Invalid);
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Timeouts (`WouldBlock` and `TimedOut`) are `Timeout`; every other I/O failure is `Unreachable`.
fn classify(e: io::Error) -> HttpError {
    match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => HttpError::Timeout,
        _ => HttpError::Unreachable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_content_length_body_is_taken_to_its_length() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert!(complete(raw));
        assert_eq!(parse_answer(raw), Ok(Answer { status: 200, body: b"hello".to_vec() }));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhel"));
    }

    #[test]
    fn a_chunked_body_is_decoded() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5;ext=1\r\npedia\r\n0\r\n\r\n";
        assert_eq!(parse_answer(raw), Ok(Answer { status: 200, body: b"Wikipedia".to_vec() }));
        assert_eq!(parse_answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"), Err(HttpError::Invalid));
    }

    #[test]
    fn the_status_is_read_and_a_body_cut_short_is_invalid() {
        assert_eq!(parse_answer(b"HTTP/1.1 401 Unauthorized\r\n\r\n").unwrap().status, 401);
        assert_eq!(parse_answer(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc"), Err(HttpError::Invalid));
        assert_eq!(parse_answer(b"SSH-2.0-OpenSSH\r\n\r\n"), Err(HttpError::Invalid));
        assert_eq!(parse_answer(b"HTTP/1.1 200 OK\r\n"), Err(HttpError::Invalid), "no end of head");
    }

    #[test]
    fn a_peer_that_closes_without_close_notify_ends_the_answer() {
        struct Cut(Cursor<Vec<u8>>);
        impl Read for Cut {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                match self.0.read(buf)? {
                    0 => Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
                    n => Ok(n),
                }
            }
        }
        let mut cut = Cut(Cursor::new(b"HTTP/1.1 200 OK\r\n\r\nbody".to_vec()));
        assert_eq!(read_answer(&mut cut).unwrap(), b"HTTP/1.1 200 OK\r\n\r\nbody");
    }

    #[test]
    fn a_timeout_is_a_timeout_and_other_io_errors_are_unreachable() {
        assert_eq!(classify(io::Error::from(io::ErrorKind::WouldBlock)), HttpError::Timeout);
        assert_eq!(classify(io::Error::from(io::ErrorKind::TimedOut)), HttpError::Timeout);
        assert_eq!(classify(io::Error::from(io::ErrorKind::ConnectionRefused)), HttpError::Unreachable);
    }
}
