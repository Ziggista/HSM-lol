//! Only for measuring size: one signer's part of key generation and of a
//! signing session, so that the linker keeps all of the code they need. It
//! checks nothing, handles no errors, and is never run.
extern crate alloc;
use rime::{Form, KeyGen, Next, Signer};

struct Tape(&'static [u8]);
impl Tape {
    fn next(&mut self) -> &'static [u8] {
        let (len, rest) = self.0.split_at(4);
        let (item, rest) = rest.split_at(u32::from_le_bytes(len.try_into().unwrap()) as usize);
        self.0 = rest;
        item
    }
    fn fresh<const N: usize>(&mut self) -> [u8; N] {
        self.next().try_into().unwrap()
    }
}

fn must<T, E>(x: Result<T, E>) -> T {
    x.unwrap_or_else(|_| panic!())
}

#[inline(never)]
pub fn run(tape: &'static [u8], seed: &[u8; 32]) -> usize {
    let mut tape = Tape(tape);
    let mut out = 0;
    let d = tape.next();
    let (mut run, message) = must(KeyGen::start(seed, d, &tape.fresh()));
    out += message.len();
    loop {
        match must(run.reply(tape.next())) {
            Next::Round(r, m) => {
                out += m.len();
                run = *r;
            }
            Next::Certified(m) => {
                out += m.len();
                break;
            }
        }
    }
    let s = must(Signer::recover(seed, d, tape.next()));
    let (offer, commit): ([u8; 48], [u8; 48]) = (tape.fresh(), tape.fresh());
    let (o, _) = s.offer(&offer);
    let (c, _, value) = must(s.commit(o, tape.next(), &commit));
    out += value.len();
    let (gid, set) = (*s.group().gid(), (1u16 << s.group().row().threshold()) - 1);
    let q = must(s.read_reveal(c, tape.next()));
    let (r, value) = must(s.reveal(q, &gid, set, b"", tape.next()));
    out += value.len();
    if s.group().row().form() == Form::Masked {
        out += must(s.sign(r, tape.next())).len();
    } else {
        let (f, bits) = must(s.flag(r, tape.next()));
        out += bits.len() + must(s.respond_to(f, tape.next())).len();
    }
    out
}
