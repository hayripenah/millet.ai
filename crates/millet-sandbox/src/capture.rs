use std::io::{ErrorKind, Read};
use std::sync::mpsc::{sync_channel, Receiver};
use std::thread;
use std::time::Duration;

pub(crate) const GRACE: Duration = Duration::from_millis(200);

pub(crate) struct Captured {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}

pub(crate) struct Capture(Receiver<Captured>);

// Drains past the cap so a chatty child never blocks on a full pipe.
pub(crate) fn capture<R: Read + Send + 'static>(mut source: R, cap: usize) -> Capture {
    let (tx, rx) = sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut truncated = false;
        let mut buf = [0u8; 4096];
        loop {
            match source.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let room = cap - bytes.len();
                    bytes.extend_from_slice(&buf[..n.min(room)]);
                    truncated |= n > room;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = tx.send(Captured { bytes, truncated });
    });
    Capture(rx)
}

impl Capture {
    pub(crate) fn finish(self) -> Captured {
        self.0.recv_timeout(GRACE).unwrap_or(Captured {
            bytes: Vec::new(),
            truncated: true,
        })
    }
}
