//! A box in this process, for tests: the same code as on the chip, on a thread of its own.
use crate::talk::Talk;
use pico2hsm_threshold::{Ask, CHUNK, Share, Show, Slot, Status};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// What a test's box does in place of the chip and the person.
pub trait Person: Send + 'static {
    fn random(&mut self, out: &mut [u8]);
    /// Whether they approve what the screen says.
    fn approve(&mut self, show: Show) -> bool;
    /// Takes a share that the box stores.
    fn store(&mut self, _: Share) -> bool {
        false
    }
}

type Reply = Result<(Status, Vec<u8>), String>;
type Random = Box<dyn FnMut(&mut [u8])>;
pub struct Local {
    to: Sender<Vec<u8>>,
    from: Receiver<Reply>,
}
impl Talk for Local {
    fn exchange(&mut self, piece: &[u8]) -> Reply {
        self.to
            .send(piece.to_vec())
            .map_err(|_| "the session is over".to_string())?;
        self.from
            .recv()
            .map_err(|_| "the session is over".to_string())?
    }
}

impl Local {
    /// Starts a signing session of the share.
    pub fn sign(share: &Share, person: impl Person) -> Self {
        let share = share.clone();
        Self::start(person, |slot, random| slot.sign(share, random))
    }
    /// Starts the making of a key.
    pub fn keygen(person: impl Person) -> Self {
        Self::start(person, |slot, random| slot.keygen(random))
    }
    /// Starts to help a new box with the share.
    pub fn help(share: &Share, person: impl Person) -> Self {
        let share = share.clone();
        Self::start(person, |slot, _| slot.help(share))
    }
    /// Starts to take the place of a lost box.
    pub fn restore(person: impl Person) -> Self {
        Self::start(person, |slot, random| slot.restore(random))
    }
    fn start(
        person: impl Person,
        session: impl FnOnce(&'static Slot, Random) + Send + 'static,
    ) -> Self {
        let ((to, input), (output, from)) = (channel::<Vec<u8>>(), channel());
        std::thread::spawn(move || {
            let person = Rc::new(RefCell::new(person));
            let source = Rc::clone(&person);
            let random: Random = Box::new(move |out: &mut [u8]| source.borrow_mut().random(out));
            // A slot is for good, as on the chip. A test run ends before these matter.
            let slot: &'static Slot = Box::leak(Box::default());
            session(slot, random);
            let mut out = [0; CHUNK];
            while let Ok(piece) = input.recv() {
                let end = slot.exchange(&piece, &mut out, |ask| match ask {
                    Ask::Approve(show) => person.borrow_mut().approve(show),
                    Ask::Store(x) => person.borrow_mut().store(Share::decode(&x[..]).unwrap()),
                    Ask::Breathe => true,
                });
                let reply = end.map(|(status, n)| (status, out[..n].to_vec()));
                let over = !matches!(reply, Ok((Status::Ready | Status::More, _)));
                let _ = output.send(reply.map_err(|e| format!("{e:?}")));
                if over {
                    return;
                }
            }
            slot.end();
        });
        Self { to, from }
    }
}
