//! The bytes between a session and the PC, in pieces that fit one command.
//!
//! A session is an `async fn` that reads and writes as if the PC were a file. The command loop puts what the PC sent
//! into the link, polls the session until it wants something, and sends back what it wrote.
use crate::{Share, SHARE};
use core::cell::{Cell, RefCell};
use core::future::poll_fn;
use core::task::Poll;
use zeroize::{Zeroize, Zeroizing};

/// The most bytes that one command or one answer carries.
pub const CHUNK: usize = 3840;

/// What a session waits for.
#[derive(Clone, Copy)]
// So that the first is 0, and an empty link all zeros.
#[repr(u8)]
pub enum Want {
    /// Nothing: the box may feed its watchdog, and polls again.
    Time,
    /// More bytes from the PC.
    Input,
    /// That the PC takes the output, since there is more.
    Output,
    /// A person's approval, through [Link::answer].
    Approval(crate::Show),
    /// That the box stores the share in [Link::take_record], through [Link::answer].
    Record,
}

struct Pipe {
    bytes: [u8; CHUNK],
    from: usize,
    to: usize,
}
impl Pipe {
    const fn new() -> Self {
        Self {
            bytes: [0; CHUNK],
            from: 0,
            to: 0,
        }
    }
    fn put(&mut self, x: &[u8]) -> usize {
        if self.from == self.to {
            (self.from, self.to) = (0, 0);
        }
        let n = x.len().min(CHUNK - self.to);
        self.bytes[self.to..self.to + n].copy_from_slice(&x[..n]);
        self.to += n;
        n
    }
    fn get(&mut self, out: &mut [u8]) -> usize {
        let n = out.len().min(self.to - self.from);
        out[..n].copy_from_slice(&self.bytes[self.from..self.from + n]);
        self.from += n;
        n
    }
}

pub struct Link {
    input: RefCell<Pipe>,
    output: RefCell<Pipe>,
    want: Cell<Want>,
    /// 0 for none, 1 for no, 2 for yes: an empty link is all zeros, so the program holds no image of it.
    answer: Cell<u8>,
    record: RefCell<[u8; SHARE]>,
}
impl Default for Link {
    fn default() -> Self {
        Self::new()
    }
}
impl Link {
    pub const fn new() -> Self {
        Self {
            input: RefCell::new(Pipe::new()),
            output: RefCell::new(Pipe::new()),
            want: Cell::new(Want::Time),
            answer: Cell::new(0),
            record: RefCell::new([0; SHARE]),
        }
    }

    /// Takes a piece from the PC. It gives false, and the session must end, if the last one was not read yet.
    pub fn push(&self, piece: &[u8]) -> bool {
        let mut input = self.input.borrow_mut();
        piece.is_empty() || (input.from == input.to && input.put(piece) == piece.len())
    }
    /// Gives the PC what the session wrote, and its length.
    pub fn pull(&self, out: &mut [u8]) -> usize {
        self.output.borrow_mut().get(out)
    }
    /// The share to store.
    pub fn take_record(&self) -> Zeroizing<[u8; SHARE]> {
        let mut record = self.record.borrow_mut();
        let out = Zeroizing::new(*record);
        record.zeroize();
        out
    }
    pub(crate) fn record(&self, share: &Share) {
        self.record
            .borrow_mut()
            .copy_from_slice(&share.encode()[..]);
    }
    /// What the session waits for, after a poll.
    pub fn want(&self) -> Want {
        self.want.get()
    }
    /// Answers a wait for an approval or a record.
    pub fn answer(&self, yes: bool) {
        self.answer.set(1 + u8::from(yes));
    }
    /// Forgets all bytes, for the end of a session.
    pub fn clear(&self) {
        for pipe in [&self.input, &self.output] {
            let mut p = pipe.borrow_mut();
            p.bytes.zeroize();
            (p.from, p.to) = (0, 0);
        }
        self.record.borrow_mut().zeroize();
        self.answer.set(0);
        self.want.set(Want::Time);
    }

    async fn until(&self, want: Want, mut ready: impl FnMut() -> bool) {
        poll_fn(|_| {
            if ready() {
                Poll::Ready(())
            } else {
                self.want.set(want);
                Poll::Pending
            }
        })
        .await;
    }
    pub(crate) async fn read(&self, out: &mut [u8]) {
        let mut at = 0;
        self.until(Want::Input, || {
            at += self.input.borrow_mut().get(&mut out[at..]);
            at == out.len()
        })
        .await;
    }
    pub(crate) async fn array<const N: usize>(&self) -> [u8; N] {
        let mut out = [0; N];
        self.read(&mut out).await;
        out
    }
    pub(crate) async fn write(&self, x: &[u8]) {
        let mut at = 0;
        self.until(Want::Output, || {
            at += self.output.borrow_mut().put(&x[at..]);
            at == x.len()
        })
        .await;
    }
    /// Lets the box do its other duties.
    pub(crate) async fn breathe(&self) {
        let mut first = true;
        self.until(Want::Time, || !core::mem::replace(&mut first, false))
            .await;
    }
    pub(crate) async fn ask(&self, want: Want) -> bool {
        self.answer.set(0);
        self.until(want, || self.answer.get() != 0).await;
        self.answer.take() == 2
    }
}
