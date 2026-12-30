//! This side against the W72's own C code, on a stand-in enclave
//! (`w72/host`).

extern crate std;
use super::*;
use crate::secure_chip::contract;
use pico2hsm_pqc::mldsa::{verify, Message};
use std::{boxed::Box, cell::RefCell, vec, vec::Vec};
use w72_host::Chip;

/// What someone on the wires does to the next frame.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Tamper {
    #[default]
    None,
    /// Flip one bit at this place, towards the chip or from it.
    Request(usize),
    Answer(usize),
    /// Send the last request again in place of the next one.
    Replay,
}

#[derive(Default)]
pub(crate) struct Sim {
    pub chip: Chip,
    pub absent: bool,
    pub tamper: Tamper,
    /// Every byte that crossed the wires.
    pub seen: Vec<u8>,
    pub resets: usize,
    frame: Vec<u8>,
    last: Vec<u8>,
    at: usize,
    pub waited: u32,
}

impl Port for Sim {
    fn reset(&mut self) {
        self.resets += 1;
        self.chip.reset();
    }
    fn ready(&mut self) -> bool {
        !self.absent && self.chip.out.is_some()
    }
    fn select(&mut self, on: bool) {
        self.at = 0;
        if on {
            self.frame.clear();
        } else if self.chip.out.is_some() {
            self.chip.out = None;
        } else {
            let mut f = core::mem::take(&mut self.frame);
            match self.tamper {
                Tamper::Request(i) => f[i] ^= 1,
                Tamper::Replay => f.clone_from(&self.last),
                _ => {}
            }
            if !matches!(self.tamper, Tamper::Answer(_)) {
                self.tamper = Tamper::None;
            }
            self.chip.receive(&f);
            self.last = f;
        }
    }
    fn send(&mut self, bytes: &[u8]) {
        self.seen.extend_from_slice(bytes);
        self.frame.extend_from_slice(bytes);
    }
    fn read(&mut self, buf: &mut [u8]) {
        let out = self.chip.out.as_mut().unwrap();
        if let Tamper::Answer(i) = self.tamper {
            out[i] ^= 1;
            self.tamper = Tamper::None;
        }
        buf.copy_from_slice(&out[self.at..self.at + buf.len()]);
        self.at += buf.len();
        self.seen.extend_from_slice(buf);
    }
    fn wait_ms(&mut self, ms: u32) {
        self.waited += ms;
    }
}

std::thread_local! {
    /// The board's W72, for tests that come in through APDUs.
    static BOARD: RefCell<Option<Box<W72<Sim>>>> = const { RefCell::new(None) };
}

pub(crate) fn with<R>(f: impl FnOnce(Option<&mut W72<Sim>>) -> R) -> R {
    BOARD.with(|b| f(b.borrow_mut().as_deref_mut()))
}

/// Fit a W72 to this test's board; `paired` and locked, or as delivered.
pub(crate) fn sim(paired: bool) {
    let mut w = chip([5; 32]);
    if paired {
        w.port.chip.enclave.lifecycle = 0x9F;
        w.pair().unwrap();
    }
    BOARD.with(|b| *b.borrow_mut() = Some(w));
}

const SET: ParameterSet = ParameterSet::MlDsa65;

fn chip(pair: [u8; 32]) -> Box<W72<Sim>> {
    Box::new(W72::new(Sim::default(), Zeroizing::new(pair), false))
}

fn paired() -> Box<W72<Sim>> {
    let mut w = chip([5; 32]);
    w.port.chip.enclave.lifecycle = 0x1F;
    w.pair().unwrap();
    w
}

fn make(w: &mut W72<Sim>) -> (Vec<u8>, [u8; 1952]) {
    let (mut blob, mut pk) = (vec![0; blob_len(SET)], [0; 1952]);
    assert_eq!(w.generate(SET, &mut blob, &mut pk), Ok(6008));
    (blob, pk)
}

fn sign(w: &mut W72<Sim>, blob: &[u8], msg: &[u8]) -> Result<[u8; 3309], ChipError> {
    let mut sig = [0; 3309];
    w.sign(SET, blob, msg, &[], &mut sig).map(|()| sig)
}

fn good(pk: &[u8; 1952], msg: &[u8], sig: &[u8; 3309]) -> bool {
    verify(pk, Message::Pure { msg, ctx: &[] }, sig)
}

#[test]
fn it_keeps_the_signer_contract() {
    contract::signer(&mut *paired());
}

#[test]
fn a_key_survives_a_power_cut_and_nothing_stays_behind() {
    let mut w = paired();
    let (blob, pk) = make(&mut w);
    w.session = None;
    w.port.chip.reset();
    // As long as a message through the smart card interface can be.
    let msg = [0x5A; 4084];
    let sig = sign(&mut w, &blob, &msg).unwrap();
    assert!(good(&pk, &msg, &sig));
    // The pairing key and two session keys, no signing key.
    assert_eq!(w.port.chip.enclave.loaded(), 3);
    assert_eq!(w.port.chip.leftovers(), 0);
    let mut noise = [0u8; 300];
    w.random(&mut noise).unwrap();
    assert!(noise.chunks(32).all(|c| c.iter().any(|b| *b != 0)));
}

#[test]
fn ml_dsa_87_with_the_longest_context_and_message() {
    let mut w = paired();
    let set = ParameterSet::MlDsa87;
    let (mut blob, mut pk) = (vec![0; w.max_blob_len()], [0; 2592]);
    assert_eq!(w.generate(set, &mut blob, &mut pk), Ok(7512));
    let (msg, ctx) = ([1; 4084], [2; 255]);
    let mut sig = [0; 4627];
    w.sign(set, &blob, &msg, &ctx, &mut sig).unwrap();
    assert!(w72_host::verify87(&pk, &msg, &ctx, &sig));
    // One set's key is not another's.
    assert_eq!(sign(&mut w, &blob[..6008], &msg), Err(ChipError::Refused));
}

#[test]
fn blobs_open_on_their_own_chip_only() {
    let (mut a, mut b) = (paired(), paired());
    let (blob, pk) = make(&mut a);
    assert_eq!(sign(&mut b, &blob, b"m"), Err(ChipError::Refused));
    for i in [0, 4, 9, 24, 6007] {
        let mut bad = blob.clone();
        bad[i] ^= 1;
        assert_eq!(sign(&mut a, &bad, b"m"), Err(ChipError::Refused), "{i}");
    }
    // A refusal does not cost the session.
    let resets = a.port.resets;
    assert!(good(&pk, b"m", &sign(&mut a, &blob, b"m").unwrap()));
    assert_eq!(a.port.resets, resets);
}

#[test]
fn nothing_secret_crosses_the_wires() {
    let mut w = paired();
    w.port.seen.clear();
    let (blob, pk) = make(&mut w);
    let msg = b"a message of thirty-two bytes ..";
    let sig = sign(&mut w, &blob, msg).unwrap();
    let seen = &w.port.seen;
    let crossed = |what: &[u8]| seen.windows(24).any(|x| what.windows(24).any(|y| x == y));
    assert!(!crossed(&blob[..200]) && !crossed(&pk[..200]));
    assert!(!crossed(msg) && !crossed(&sig[..200]));
}

#[test]
fn tampering_is_noticed_and_a_new_session_goes_on() {
    let mut w = paired();
    let (blob, pk) = make(&mut w);
    let end = 4 + 3 + 6008 + 1 + 16;
    for t in [
        Tamper::Request(0),
        Tamper::Request(2),
        Tamper::Request(4),
        Tamper::Request(end - 1),
        Tamper::Answer(1),
        Tamper::Answer(4),
        Tamper::Answer(3000),
        Tamper::Replay,
    ] {
        w.port.tamper = t;
        let resets = w.port.resets;
        // The one retry, over a new session, gets through.
        let sig = sign(&mut w, &blob, b"m").unwrap();
        assert!(good(&pk, b"m", &sig));
        assert_eq!(w.port.resets, resets + 1);
    }
}

#[test]
fn a_recorded_session_is_worth_nothing() {
    let mut w = paired();
    let (blob, _) = make(&mut w);
    w.session = None;
    w.connect().unwrap();
    let session = w.port.last.clone();
    // The thief restarts the chip and plays the frames back.
    w.port.chip.reset();
    w.port.chip.receive(&session);
    let out = w.port.chip.out.take().unwrap();
    assert_eq!((out[0], out.len()), (5, 5), "an error and nothing else");
    // From then on it is silent, even to its owner, until a reset.
    w.port.chip.receive(&[SESSION, PROTOCOL, 0, 0]);
    assert_eq!(w.port.chip.out.as_ref().unwrap()[0], 5);
    w.session = None;
    assert!(sign(&mut w, &blob, b"m").is_ok());
}

#[test]
fn another_main_chip_gets_no_signature() {
    let mut w = paired();
    let (blob, _) = make(&mut w);
    let mut thief = chip([6; 32]);
    core::mem::swap(&mut thief.port, &mut w.port);
    assert_eq!(sign(&mut thief, &blob, b"m"), Err(ChipError::Link));
    // It can't be paired again either.
    assert_eq!(thief.pair(), Err(ChipError::Refused));
    // Also not by sending the frame by hand.
    let chip = &mut thief.port.chip;
    chip.reset();
    let mut f = vec![PAIR, PROTOCOL, 32, 0];
    f.extend_from_slice(&[6; 32]);
    chip.receive(&f);
    assert_eq!(chip.out.as_ref().unwrap()[0], 5);
}

#[test]
fn a_chip_must_be_closed_before_it_is_paired() {
    let mut w = chip([5; 32]);
    for (cycle, ok) in [(0x07, false), (0x0F, false), (0x3F, false), (0x1F, true)] {
        w.port.chip.enclave.lifecycle = cycle;
        assert_eq!(w.pair().is_ok(), ok, "{cycle:#x}");
    }
    // On the bench, with the development storage key, an open one will do.
    let mut w = chip([5; 32]);
    w.allow_open = true;
    w.pair().unwrap();
    let (blob, _) = make(&mut w);
    // Its keys and pairing end when the life cycle moves on.
    w.port.chip.enclave.lifecycle = 0x9F;
    assert_eq!(w.status().unwrap().pairing, Pairing::Unreadable);
    assert_eq!(sign(&mut w, &blob, b"m"), Err(ChipError::Refused));
    assert_eq!(w.pair(), Err(ChipError::Refused));
}

#[test]
fn faults_end_in_an_error() {
    // No chip on the board.
    let mut w = chip([5; 32]);
    w.port.absent = true;
    assert_eq!(w.status(), Err(ChipError::Link));
    assert!(w.port.waited <= START_MS);

    // Flash that does not take the pairing key.
    let mut w = chip([5; 32]);
    w.port.chip.enclave.lifecycle = 0x1F;
    w.port.chip.enclave.flash_worn = true;
    assert_eq!(w.pair(), Err(ChipError::Link));
    assert_eq!(w.status().unwrap().pairing, Pairing::None);

    // An enclave that does not start.
    let mut w = paired();
    w.port.chip.enclave.broken = true;
    assert_eq!(w.status().unwrap().pairing, Pairing::Broken);
    assert_eq!(w.random(&mut [0; 4]), Err(ChipError::Refused));
}
