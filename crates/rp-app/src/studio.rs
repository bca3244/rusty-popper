//! Tells VPin Studio when a VPX 10.9 table starts and ends, as the lines it
//! adds to Popper's launch and close scripts do for Popper's emulators. Its
//! pause menu, among others, only works while it knows a table is running.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// VPin Studio's server on this PC.
const PORT: u16 = 8089;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);
/// VPin Studio goes on handling an ended table for about 6 seconds, then
/// forgets the running one, even if that was started meanwhile (Restart Table).
/// So a start this soon after an end is told again; it ignores one it knows.
const SETTLE: Duration = Duration::from_secs(10);

/// A table and its emulator's folder, as VPin Studio looks them up.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub path: String,
    pub emu_dir: String,
}

enum Event {
    Started(Table),
    Ended(Table),
    /// Answered once everything before it was told.
    Flush(Sender<()>),
}

pub fn started(table: Table) {
    send(Event::Started(table));
}

pub fn ended(table: Table) {
    send(Event::Ended(table));
}

/// Before Rusty Popper ends: gives a last notice a moment to get out.
pub fn flush() {
    let Some(worker) = WORKER.get() else { return };
    let (tx, rx) = mpsc::channel();
    if worker.send(Event::Flush(tx)).is_ok() {
        let _ = rx.recv_timeout(FLUSH_TIMEOUT);
    }
}

static WORKER: OnceLock<Sender<Event>> = OnceLock::new();

/// Hands the event to the one worker thread: they stay in order, and the game
/// never waits for them.
fn send(event: Event) {
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("studio".into()).spawn(move || {
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
            work(&rx, SETTLE, |action, table| match post(addr, action, table) {
                Ok(status) => log::info!("VPin Studio: {action} sent ({status})"),
                // Most likely not installed or not running.
                Err(e) => log::debug!("VPin Studio: {action} not sent: {e}"),
            });
        });
        if let Err(e) = spawned {
            log::warn!("VPin Studio: couldn't start the notice thread: {e}");
        }
        tx
    });
    let _ = tx.send(event);
}

fn work(rx: &mpsc::Receiver<Event>, settle: Duration, mut tell: impl FnMut(&str, &Table)) {
    let mut last_end: Option<Instant> = None;
    let mut again: Option<(Instant, Table)> = None;
    loop {
        let event = match &again {
            Some((at, _)) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match event {
            Ok(Event::Started(table)) => {
                tell("gameLaunch", &table);
                again = last_end.map(|end| end + settle).filter(|at| *at > Instant::now()).map(|at| (at, table));
            }
            Ok(Event::Ended(table)) => {
                again = None;
                tell("gameExit", &table);
                last_end = Some(Instant::now());
            }
            Ok(Event::Flush(done)) => {
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some((_, table)) = again.take() {
                    tell("gameLaunch", &table);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Posts one notice; returns the reply's status line.
fn post(addr: SocketAddr, action: &str, table: &Table) -> std::io::Result<String> {
    let body = format!("table={}&emu={}", form_encode(&table.path), form_encode(&table.emu_dir));
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(REPLY_TIMEOUT))?;
    stream.set_write_timeout(Some(REPLY_TIMEOUT))?;
    let request = format!(
        "POST /service/{action} HTTP/1.1\r\nHost: localhost:{}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        addr.port(),
        body.len()
    );
    stream.write_all(request.as_bytes())?;
    let mut status = String::new();
    BufReader::new(stream).read_line(&mut status)?;
    Ok(status.trim_end().to_string())
}

fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn table(path: &str) -> Table {
        Table { path: path.into(), emu_dir: r"C:\VPX 10.9".into() }
    }

    #[test]
    fn posts_the_form_vpin_studio_expects() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = server.local_addr().unwrap();
        let got = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut text = String::new();
            let mut buf = [0u8; 1024];
            while !text.contains("10.9") {
                let n = s.read(&mut buf).unwrap();
                assert!(n > 0, "closed early: {text}");
                text.push_str(std::str::from_utf8(&buf[..n]).unwrap());
            }
            s.write_all(b"HTTP/1.1 200 \r\nContent-Length: 4\r\n\r\ntrue").unwrap();
            text
        });
        assert_eq!(post(addr, "gameLaunch", &table(r"C:\T\100% Pókér & Co [x].vpx")).unwrap(), "HTTP/1.1 200");
        let text = got.join().unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /service/gameLaunch HTTP/1.1\r\n"));
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert_eq!(body, "table=C%3A%5CT%5C100%25%20P%C3%B3k%C3%A9r%20%26%20Co%20%5Bx%5D.vpx&emu=C%3A%5CVPX%2010.9");
    }

    #[test]
    fn a_quick_restart_is_told_again() {
        let (tx, rx) = mpsc::channel();
        let (told_tx, told) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            work(&rx, Duration::from_millis(200), |action, t| told_tx.send(format!("{action} {}", t.path)).unwrap());
        });
        let next = || told.recv_timeout(Duration::from_secs(5)).unwrap();
        // A first start is told once.
        tx.send(Event::Started(table("a"))).unwrap();
        assert_eq!(next(), "gameLaunch a");
        assert!(told.recv_timeout(Duration::from_millis(400)).is_err());
        // Restarted at once: told, then told again.
        tx.send(Event::Ended(table("a"))).unwrap();
        tx.send(Event::Started(table("a"))).unwrap();
        assert_eq!([next(), next(), next()], ["gameExit a", "gameLaunch a", "gameLaunch a"]);
        // Ended before the second time: not told again.
        tx.send(Event::Ended(table("a"))).unwrap();
        tx.send(Event::Started(table("b"))).unwrap();
        tx.send(Event::Ended(table("b"))).unwrap();
        assert_eq!([next(), next(), next()], ["gameExit a", "gameLaunch b", "gameExit b"]);
        assert!(told.recv_timeout(Duration::from_millis(400)).is_err());
        // Flush answers once what came before it was told.
        let (done, flushed) = mpsc::channel();
        tx.send(Event::Ended(table("c"))).unwrap();
        tx.send(Event::Flush(done)).unwrap();
        flushed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(told.try_recv().unwrap(), "gameExit c");
        drop(tx);
        worker.join().unwrap();
    }
}
