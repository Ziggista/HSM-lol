//! The place where a box keeps its one session between two commands.
use crate::link::{Link, Want, CHUNK};
use crate::share::{Share, SHARE};
use crate::{help, keygen, restore, sign, Abort, Show, SPACE};
use core::cell::{Cell, UnsafeCell};
use core::future::Future;
use core::mem::MaybeUninit;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use zeroize::{Zeroize, Zeroizing};

/// Words of 64 bits for the state of a session.
const STATE: usize = 10 * 1024 / 8;

/// What a box says after each command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Status {
    /// It has read everything and waits for more.
    Ready = 0,
    /// It has more output.
    More = 1,
    /// The session ended well.
    Done = 2,
}

/// What a session needs of the box while a command runs.
#[allow(clippy::large_enum_variant)] // Made once in a session, and there is no heap.
pub enum Ask {
    /// Whether a person approves what this says.
    Approve(Show),
    /// That it stores this share, in place of the one of this session's key if there is one.
    Store(Zeroizing<[u8; SHARE]>),
    /// Nothing: a place to feed the watchdog, and to end the session with false if the PC is gone.
    Breathe,
}

type Session = dyn Future<Output = Result<(), Abort>>;

/// Room for one session: about 78 KB, all zeros without a session. A session draws nonces on the stack beside it, which
/// takes about 75 KB at the deepest.
pub struct Slot {
    link: Link,
    space: UnsafeCell<[u64; SPACE]>,
    state: UnsafeCell<MaybeUninit<[u64; STATE]>>,
    /// The session in the state.
    session: Cell<Option<*mut Session>>,
}
impl Default for Slot {
    fn default() -> Self {
        Self::new()
    }
}
impl Slot {
    pub const fn new() -> Self {
        Self {
            link: Link::new(),
            space: UnsafeCell::new([0; SPACE]),
            state: UnsafeCell::new(MaybeUninit::zeroed()),
            session: Cell::new(None),
        }
    }

    /// Starts the making of a key, and ends the session before it.
    pub fn keygen(&'static self, random: impl FnMut(&mut [u8]) + 'static) {
        self.start(|space| keygen(&self.link, random, space));
    }
    /// Starts a signing session of the share, and ends the session before it.
    pub fn sign(&'static self, share: Share, random: impl FnMut(&mut [u8]) + 'static) {
        self.start(|space| sign(&self.link, random, share, space));
    }
    /// Starts to help a new box in the place of a lost one, and ends the session before it.
    pub fn help(&'static self, share: Share) {
        self.start(|_| help(&self.link, share));
    }
    /// Starts to take the place of a lost box, and ends the session before it.
    pub fn restore(&'static self, random: impl FnMut(&mut [u8]) + 'static) {
        self.start(|space| restore(&self.link, random, space));
    }
    fn start<F: Future<Output = Result<(), Abort>> + 'static>(
        &'static self,
        session: impl FnOnce(&'static mut [u64]) -> F,
    ) {
        const { assert!(size_of::<F>() <= 8 * STATE && align_of::<F>() <= 8) };
        self.end();
        // SAFETY: only the session uses the space, and `end` dropped the one before.
        let space = unsafe { &mut *self.space.get() };
        let at = self.state.get().cast::<F>();
        // SAFETY: the state has the room and the alignment, as asserted, and nothing else uses it until `end`. The session
        // never moves from here, since the slot is borrowed for good.
        unsafe { at.write(session(space)) };
        self.session.set(Some(at));
    }

    /// Ends the session, if there is one, and overwrites all that it held.
    #[inline(never)]
    pub fn end(&self) {
        let Some(session) = self.session.take() else {
            return;
        };
        // SAFETY: `start` wrote it, and it is dropped once. Then nobody uses the state and the space.
        unsafe {
            session.drop_in_place();
            (*self.state.get().cast::<[u64; STATE]>()).zeroize();
            (*self.space.get()).zeroize();
        }
        self.link.clear();
    }

    /// Runs the session on one piece of at most [CHUNK] bytes from the PC, until it waits for the next one. It gives the
    /// status, and the length of the piece in `out` for the PC. After an error, and when done, the session is over.
    pub fn exchange(
        &self,
        piece: &[u8],
        out: &mut [u8; CHUNK],
        ask: impl FnMut(Ask) -> bool,
    ) -> Result<(Status, usize), Abort> {
        let end = self.run(piece, ask);
        let n = if end.is_ok() { self.link.pull(out) } else { 0 };
        if end != Ok(Status::Ready) && end != Ok(Status::More) {
            self.end();
        }
        end.map(|status| (status, n))
    }
    fn run(&self, piece: &[u8], mut ask: impl FnMut(Ask) -> bool) -> Result<Status, Abort> {
        if !self.link.push(piece) {
            return Err(Abort::Coordinator);
        }
        loop {
            let session = self.session.get().ok_or(Abort::Refused)?;
            // SAFETY: as in `start`. No other borrow of the session is alive, since `ask` can't reach one.
            let session = unsafe { Pin::new_unchecked(&mut *session) };
            if let Poll::Ready(end) = session.poll(&mut Context::from_waker(Waker::noop())) {
                return end.map(|()| Status::Done);
            }
            match self.link.want() {
                Want::Input => return Ok(Status::Ready),
                Want::Output => return Ok(Status::More),
                Want::Time => {
                    if !ask(Ask::Breathe) {
                        return Err(Abort::Refused);
                    }
                }
                Want::Approval(show) => self.link.answer(ask(Ask::Approve(show))),
                Want::Record => self.link.answer(ask(Ask::Store(self.link.take_record()))),
            }
        }
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.end();
    }
}
