//! Runs the threshold signer in place 1 with its large heap blocks in sealed pages, and tests each answer against the
//! one that the same signer gave with ordinary memory. Use: harness RUN_FOLDER WINDOW_PAGES [flip|replay|swap STEP]
//! Each request is copied into sealed pages first, as the board would do with what arrives over USB.
//! The run folder comes from the threshold prototype's `record` program. Test keys only.
mod pager;
use pager::{Attack, PAGE, Report};
use rime::{Form, KeyGen, Next, Signer};
use std::io::Read;

#[global_allocator]
static HEAP: pager::Heap = pager::Heap;

struct Tape(Vec<u8>, usize);
impl Tape {
    fn next(&mut self) -> Vec<u8> {
        let len = u32::from_le_bytes(self.0[self.1..self.1 + 4].try_into().unwrap()) as usize;
        self.1 += 4 + len;
        self.0[self.1 - len..self.1].to_vec()
    }
    fn fresh<const N: usize>(&mut self) -> [u8; N] {
        self.next().try_into().unwrap()
    }
}

/// Runs steps, prints a line for each, and arms the attacker at the chosen one.
struct Steps {
    target: Option<String>,
}
impl Steps {
    fn run<T>(&self, name: &str, f: impl FnOnce() -> T) -> T {
        if self.target.as_deref() == Some(name) {
            pager::arm();
        }
        let Report { value, count, large_peak, small_peak } = pager::sealed(f);
        // What a caught attack must never reach: the step has given its value.
        if let Some(page) = pager::hit() {
            println!("BAD: {name} went on after page {page} was changed");
            std::process::exit(1);
        }
        println!(
            "{name:<16} | {:>5} KiB sealed room | {small_peak:>5} B small | {:>6} seals {:>6} opens {:>6} empty | trace {:016x}",
            large_peak.div_ceil(1024),
            count.seals,
            count.opens,
            count.fresh,
            count.trace
        );
        value
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, frames) = (&args[1], args[2].parse().unwrap());
    let attack = match args.get(3).map(String::as_str) {
        Some("flip") => Attack::Flip,
        Some("replay") => Attack::Replay,
        Some("swap") => Attack::Swap,
        _ => Attack::None,
    };
    let steps = Steps { target: args.get(4).cloned() };
    let read = |name: &str| std::fs::read(format!("{dir}/{name}")).unwrap();
    let (mut tape, seed) = (Tape(read("record.dat"), 0), <[u8; 32]>::try_from(read("seed.dat")).unwrap());
    let mut key = [0; 32];
    std::fs::File::open("/dev/urandom").unwrap().read_exact(&mut key).unwrap();
    println!("{}, window {} KiB", String::from_utf8(read("title.txt")).unwrap(), frames * PAGE / 1024);
    pager::start(frames, &key, attack);
    let d = tape.next();
    keygen(&steps, &mut tape, &d, &seed);
    sign(&steps, &mut tape, &d, &seed);
    assert!(tape.1 == tape.0.len());
    println!("every answer is the one given with ordinary memory");
}

fn keygen(steps: &Steps, tape: &mut Tape, d: &[u8], seed: &[u8; 32]) {
    let fresh = tape.fresh();
    let (run, message) =
        steps.run("keygen start", || KeyGen::start(seed, d, &fresh).unwrap_or_else(|_| panic!("refused")));
    assert!(message == tape.next());
    let mut run = Some(run);
    for name in ["keygen 2", "keygen 3", "keygen 4", "keygen last"] {
        let (reply, now) = (tape.next(), run.take().unwrap());
        match steps.run(name, || now.reply(&reply.clone()).unwrap_or_else(|_| panic!("refused"))) {
            Next::Round(r, m) => {
                assert!(m == tape.next());
                run = Some(*r);
            }
            Next::Certified(m) => assert!(m == tape.next()),
        }
    }
}

fn sign(steps: &Steps, tape: &mut Tape, d: &[u8], seed: &[u8; 32]) {
    let data = tape.next();
    let s = steps.run("load", || Signer::recover(seed, d, &data.clone()).unwrap_or_else(|_| panic!("refused")));
    let (offer, commit): ([u8; 48], [u8; 48]) = (tape.fresh(), tape.fresh());
    let (o, _) = s.offer(&offer);
    let request = tape.next();
    let (c, _, value) =
        steps.run("commit", || s.commit(o, &request.clone(), &commit).unwrap_or_else(|_| panic!("refused")));
    assert!(value == tape.next());
    let request = tape.next();
    let (gid, set) = (*s.group().gid(), (1u16 << s.group().row().threshold()) - 1);
    let (r, value) = steps.run("reveal", || {
        let q = s.read_reveal(c, &request.clone()).unwrap_or_else(|_| panic!("refused"));
        s.reveal(q, &gid, set, b"", b"a message for the board").unwrap_or_else(|_| panic!("refused"))
    });
    assert!(value == tape.next());
    let request = tape.next();
    if s.group().row().form() == Form::Masked {
        let value = steps.run("sign", || s.sign(r, &request.clone()).unwrap_or_else(|_| panic!("refused")));
        assert!(value == tape.next());
    } else {
        let (f, bits) = steps.run("flag", || s.flag(r, &request.clone()).unwrap_or_else(|_| panic!("refused")));
        assert!(bits == tape.next());
        let request = tape.next();
        let value = steps.run("respond", || s.respond_to(f, &request.clone()).unwrap_or_else(|_| panic!("refused")));
        assert!(value == tape.next());
    }
}
