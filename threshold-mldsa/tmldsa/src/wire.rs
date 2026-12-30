//! Frames between the coordinator and a signer, over a Unix socket.
//!
//! A request is one step byte, a length and the payload. A reply is one status byte, a length and the payload, which
//! is the reason as text if the status is not 0.
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// No honest frame is longer: a message to sign has at most MAX_MESSAGE bytes, and the other parts are far shorter.
const MAX_FRAME: usize = MAX_MESSAGE + (4 << 20);
/// The longest message that a signer looks at.
pub const MAX_MESSAGE: usize = 16 << 20;

/// The steps that a coordinator can ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Step {
    /// Which party is this, and which key does it hold?
    Hello = 1,
    KeygenStart,
    KeygenReply,
    KeygenFinish,
    KeygenConfirm,
    Offer,
    Commit,
    Reveal,
    Sign,
    Flag,
    Respond,
}

const STEPS: [Step; 11] = [
    Step::Hello,
    Step::KeygenStart,
    Step::KeygenReply,
    Step::KeygenFinish,
    Step::KeygenConfirm,
    Step::Offer,
    Step::Commit,
    Step::Reveal,
    Step::Sign,
    Step::Flag,
    Step::Respond,
];

fn read_frame(s: &mut UnixStream) -> std::io::Result<(u8, Vec<u8>)> {
    let mut head = [0; 5];
    s.read_exact(&mut head)?;
    let len = u32::from_le_bytes(head[1..].try_into().unwrap()) as usize;
    if len > MAX_FRAME {
        return Err(std::io::Error::other("a frame is too long"));
    }
    // The buffer grows with what arrives, so a false length costs a stranger its own bytes.
    let mut body = Vec::new();
    s.take(len as u64).read_to_end(&mut body)?;
    if body.len() != len {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    Ok((head[0], body))
}

fn write_frame(s: &mut UnixStream, tag: u8, body: &[u8]) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(body.len() + 5);
    out.push(tag);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    s.write_all(&out)
}

/// The next request, or None once the coordinator has hung up or sent something else.
pub fn read_request(s: &mut UnixStream) -> Option<(Step, Vec<u8>)> {
    let (tag, body) = read_frame(s).ok()?;
    Some((*STEPS.iter().find(|x| **x as u8 == tag)?, body))
}

/// Answers a request.
pub fn write_reply(s: &mut UnixStream, reply: &Result<Vec<u8>, String>) -> std::io::Result<()> {
    match reply {
        Ok(body) => write_frame(s, 0, body),
        Err(why) => write_frame(s, 1, why.as_bytes()),
    }
}

/// The coordinator's end of a link to one signer.
pub struct Link {
    stream: UnixStream,
    /// The path of the socket, for messages.
    pub name: String,
}

impl Link {
    pub fn open(path: &str) -> Result<Self, String> {
        let stream = UnixStream::connect(path).map_err(|e| format!("{path}: {e}"))?;
        // A signer that stops answering must not hang the others.
        stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
        Ok(Self { stream, name: path.to_string() })
    }
    /// Sends a request without waiting, so that all signers work at once.
    pub fn send(&mut self, step: Step, body: &[u8]) -> Result<(), String> {
        write_frame(&mut self.stream, step as u8, body).map_err(|e| format!("{}: {e}", self.name))
    }
    pub fn receive(&mut self) -> Result<Vec<u8>, String> {
        match read_frame(&mut self.stream) {
            Ok((0, body)) => Ok(body),
            Ok((_, why)) => Err(format!("{} refused: {}", self.name, String::from_utf8_lossy(&why))),
            Err(e) => Err(format!("{} gave no answer: {e}", self.name)),
        }
    }
    pub fn ask(&mut self, step: Step, body: &[u8]) -> Result<Vec<u8>, String> {
        self.send(step, body)?;
        self.receive()
    }
}
