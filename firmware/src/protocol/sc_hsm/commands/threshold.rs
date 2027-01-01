//! M-of-N keys: EXTRAS (INS 54) sub-commands `70`–`76`.
//!
//! Several boxes make one ML-DSA-87 key together and sign together, and no box
//! ever holds the key (`threshold/README.md`).  The PC carries the boxes'
//! messages.  One session runs at a time; it lives in RAM and ends with the
//! card session.
//!
//! ```text
//! 70 slot        start making a key into an empty slot
//! 71 slot        start a signature with the key in the slot
//! 72 00 [bytes]  the next piece for the session, up to 3,840 bytes
//!                -> status (0 ready for more, 1 more to fetch, 2 done) || bytes
//! 73 slot        -> t || n || this box's number || in use || name of the key (64)
//! 74 slot        delete this box's part of a key
//! 75 slot        help a new box in the place of a lost one, with the key in the slot
//! 76 slot        take the place of a lost box, into an empty slot
//! ```
//!
//! All need the user PIN.  Making a key, each signature, deleting and both
//! sides of a replacement wait for a press of APPROVE, with the code on the screen that the PC shows too.

#[cfg(all(target_arch = "arm", not(feature = "stm32h7s3")))]
compile_error!("threshold: only the ball board (stm32h7s3) has the memory and the screen");

use core::fmt::Write as _;
use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_FILE_NOT_FOUND, SW_INCORRECT_P1P2,
    SW_MEMORY_FAILURE, SW_SECURITY_STATUS,
};
use pico2hsm_core::key::{AppletId, KeyId};
use pico2hsm_threshold::{
    code_text, sets::members, Abort, Ask, Job, Share, Show, Slot, CHUNK, SHARE,
};
use rand_core::RngCore as _;

use crate::domain::records::{threshold_share, THRESHOLD_SLOTS};
use crate::port::screen::{Line, Lines};
use crate::protocol::sc_hsm::{FwRng, ScHsmState};
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType};
use crate::storage::KeyStore;

pub const P1_MAKE: u8 = 0x70;
pub const P1_SIGN: u8 = 0x71;
pub const P1_EXCHANGE: u8 = 0x72;
pub const P1_LIST: u8 = 0x73;
pub const P1_DELETE: u8 = 0x74;
pub const P1_HELP: u8 = 0x75;
pub const P1_RESTORE: u8 = 0x76;

/// The session ended; the low digit says why (see [`sw_of`]).
pub const SW_SESSION_ENDED: u16 = 0x66F0;

fn sw_of(why: Abort) -> u16 {
    SW_SESSION_ENDED
        + match why {
            Abort::Nobody => 1,
            Abort::Coordinator => 2,
            Abort::Party(_) => 3,
            Abort::Refused => 4,
            Abort::Malformed => 5,
            Abort::KeyCheck => 6,
        }
}

#[cfg(target_arch = "arm")]
fn slot() -> &'static Slot {
    struct Only(Slot);
    // SAFETY: only the command loop uses it, and it runs in one context.
    unsafe impl Sync for Only {}
    static SLOT: Only = Only(Slot::new());
    &SLOT.0
}
#[cfg(not(target_arch = "arm"))]
fn slot() -> &'static Slot {
    extern crate std;
    std::thread_local!(static SLOT: &'static Slot = std::boxed::Box::leak(std::boxed::Box::default()));
    SLOT.with(|s| *s)
}

/// End the session, if there is one, and wipe it.
pub fn end() {
    slot().end();
}

#[inline(never)] // the KeyObject stays off the caller's frame
fn load(store: &mut dyn KeyStore, at: u8) -> Result<Option<Share>, u16> {
    match store.fetch_key(threshold_share(at)) {
        Ok(None) => Ok(None),
        Ok(Some(o)) => Share::decode(&o.private_key)
            .map(Some)
            .map_err(|_| SW_MEMORY_FAILURE),
        Err(_) => Err(SW_MEMORY_FAILURE),
    }
}

#[inline(never)] // as above
fn save(store: &mut dyn KeyStore, at: u8, share: &[u8; SHARE]) -> bool {
    // Of the type of a key, so that a store with a single good copy refuses it.
    let mut o = KeyObject::new(
        KeyType::MlDsa,
        threshold_share(at).0,
        AppletId::Domain,
        AlgorithmId::EcdsaP256,
    );
    o.private_key.extend_from_slice(share).is_ok() && store.save_key(&o).is_ok()
}

/// Whether another slot has a part of the same key: a box with two parts would
/// count for two.
#[inline(never)]
fn elsewhere(store: &mut dyn KeyStore, at: u8, share: &[u8; SHARE]) -> bool {
    let Ok(new) = Share::decode(share) else {
        return true;
    };
    (0..THRESHOLD_SLOTS)
        .filter(|&slot| slot != at)
        .any(|slot| matches!(load(store, slot), Ok(Some(s)) if s.gid == new.gid))
}

/// What the screen says: the code, and what it is for.
fn text(show: &Show) -> Lines {
    let code = code_text(&show.code);
    let half = |part: &[u8]| {
        let mut l = Line::new();
        for (i, c) in part.iter().enumerate() {
            if i % 4 == 0 && i > 0 {
                let _ = l.push(' ');
            }
            let _ = l.push(char::from(*c));
        }
        l
    };
    let mut lines = [
        Line::new(),
        half(&code[..12]),
        half(&code[12..]),
        Line::new(),
    ];
    let (t, n) = (show.t, show.n);
    match show.job {
        Job::Make => {
            let _ = write!(lines[0], "NEW KEY {t} of {n}");
            let _ = write!(lines[3], "Box {}. Same?", show.party);
        }
        Job::Replace(new) if new == show.party => {
            let _ = write!(lines[0], "I AM NEW BOX {new}");
            let _ = lines[3].push_str("Same on all?");
        }
        Job::Replace(lost) => {
            let _ = write!(lines[0], "REPLACE BOX {lost}");
            let _ = write!(lines[3], "I am {}. Same?", show.party);
        }
        Job::Sign(s) => {
            let _ = write!(lines[0], "SIGN {t} of {n}");
            let _ = lines[3].push_str("Boxes");
            for i in members(s) {
                let _ = write!(lines[3], " {i}");
            }
        }
    }
    lines
}

fn deleting(share: Option<&Share>, at: u8) -> Lines {
    let mut lines = Lines::default();
    let _ = lines[0].push_str("DELETE this box");
    let _ = lines[1].push_str("from M-of-N key");
    let _ = write!(lines[2], "in slot {at}");
    if let Some(s) = share {
        let _ = write!(lines[3], "{} of {}, box {}", s.t, s.n, s.i);
    }
    lines
}

/// The PC is still there.
fn breathe() -> bool {
    use core::sync::atomic::Ordering::SeqCst;
    crate::watchdog::progress();
    crate::SESSION_EPOCH.load(SeqCst) == crate::APDU_EPOCH.load(SeqCst)
}

/// The sub-commands but [`exchange`].
#[inline(never)] // off the frame of the other commands
pub(crate) fn handle(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    if !state.pin_verified {
        end();
        return ApduResponse::err(SW_SECURITY_STATUS);
    }
    if cmd.p2 >= THRESHOLD_SLOTS {
        return ApduResponse::err(SW_INCORRECT_P1P2);
    }
    start(state, store, cmd).unwrap_or_else(ApduResponse::err)
}

#[inline(never)]
fn start(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> Result<ApduResponse, u16> {
    let random = |out: &mut [u8]| FwRng.fill_bytes(out);
    let at = cmd.p2;
    let share = load(store, at);
    match cmd.p1 {
        P1_MAKE | P1_RESTORE => {
            end();
            // A key that not all boxes finished is no use to anyone.
            if share?.is_some_and(|s| s.confirmed) {
                return Err(SW_CONDITIONS_NOT_SATISFIED);
            }
            if cmd.p1 == P1_MAKE {
                slot().keygen(random);
            } else {
                slot().restore(random);
            }
        }
        P1_SIGN | P1_HELP => {
            end();
            let share = share?.ok_or(SW_FILE_NOT_FOUND)?;
            if !share.confirmed {
                return Err(SW_CONDITIONS_NOT_SATISFIED);
            }
            if cmd.p1 == P1_SIGN {
                slot().sign(share, random);
            } else {
                slot().help(share);
            }
        }
        P1_LIST => {
            let s = share?.ok_or(SW_FILE_NOT_FOUND)?;
            let mut r = ApduResponse::ok(&[s.t as u8, s.n as u8, s.i as u8, s.confirmed.into()]);
            let _ = r.data.extend_from_slice(&s.gid);
            return Ok(r);
        }
        P1_DELETE => {
            end();
            // One that can't be read can still go.
            if matches!(share, Ok(None)) {
                return Err(SW_FILE_NOT_FOUND);
            }
            crate::presence::require_saying(&deleting(share.ok().flatten().as_ref(), at))?;
            store
                .erase_key(threshold_share(at))
                .map_err(|_| SW_MEMORY_FAILURE)?;
            return Ok(ApduResponse::ok(&[]));
        }
        _ => return Err(SW_INCORRECT_P1P2),
    }
    state.threshold_slot = at;
    Ok(ApduResponse::ok(&[]))
}

/// One piece for the session, and what it says to it.
#[inline(never)] // as above
pub(crate) fn exchange(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    if !state.pin_verified {
        end();
        return ApduResponse::err(SW_SECURITY_STATUS);
    }
    if cmd.p2 != 0 {
        return ApduResponse::err(SW_INCORRECT_P1P2);
    }
    let mut response = ApduResponse::ok(&[0]);
    let _ = response.data.resize(1 + CHUNK, 0);
    let out = response
        .data
        .last_chunk_mut::<CHUNK>()
        .expect("resized to hold it");
    let mut no_press = false;
    let end = slot().exchange(cmd.data, out, |ask| match ask {
        Ask::Approve(show) => {
            let yes = crate::presence::require_saying(&text(&show)).is_ok();
            no_press = !yes;
            yes
        }
        Ask::Store(share) => {
            !elsewhere(store, state.threshold_slot, &share)
                && save(store, state.threshold_slot, &share)
        }
        Ask::Breathe => breathe(),
    });
    match end {
        Ok((status, n)) => {
            response.data[0] = status as u8;
            response.data.truncate(1 + n);
            response
        }
        Err(_) if no_press => ApduResponse::err(crate::presence::SW_NOT_APPROVED),
        Err(why) => ApduResponse::err(sw_of(why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::policy_tests::{logged_in, run, BlobStore};
    use crate::protocol::sc_hsm::ScHsm;

    fn send(
        hsm: &mut ScHsm,
        store: &mut BlobStore,
        p1: u8,
        p2: u8,
        data: &[u8],
    ) -> (u16, heapless::Vec<u8, 4700>) {
        let mut a: heapless::Vec<u8, 4700> = heapless::Vec::new();
        a.extend_from_slice(&[
            0x80,
            0x54,
            p1,
            p2,
            0,
            (data.len() >> 8) as u8,
            data.len() as u8,
        ])
        .unwrap();
        if data.is_empty() {
            a.truncate(4);
        }
        a.extend_from_slice(data).unwrap();
        let (sw, r) = run(hsm, store, &a);
        (sw, heapless::Vec::from_slice(&r).unwrap())
    }

    #[test]
    fn a_session_needs_the_pin_all_along() {
        let (mut hsm, mut store) = (logged_in(), BlobStore::new());
        assert_eq!(
            send(&mut hsm, &mut store, P1_EXCHANGE, 0, &[]).0,
            sw_of(Abort::Refused)
        );
        assert_eq!(send(&mut hsm, &mut store, P1_MAKE, 0, &[]).0, 0x9000);
        // The identity key of this run: ready for the description.
        let (sw, r) = send(&mut hsm, &mut store, P1_EXCHANGE, 0, &[]);
        assert_eq!((sw, r.len(), r[0]), (0x9000, 1 + 2592, 0));
        hsm.state.pin_verified = false;
        assert_eq!(send(&mut hsm, &mut store, P1_EXCHANGE, 0, &[]).0, 0x6982);
        hsm.state.pin_verified = true;
        assert_eq!(
            send(&mut hsm, &mut store, P1_EXCHANGE, 0, &[]).0,
            sw_of(Abort::Refused)
        );
        // Nor does it outlive a command that clears what is under way.
        assert_eq!(send(&mut hsm, &mut store, P1_MAKE, 0, &[]).0, 0x9000);
        hsm.state.clear_dkek_split();
        assert_eq!(
            send(&mut hsm, &mut store, P1_EXCHANGE, 0, &[]).0,
            sw_of(Abort::Refused)
        );
    }

    #[test]
    fn slots_keep_finished_keys_and_give_up_the_others() {
        let (mut hsm, mut store) = (logged_in(), BlobStore::new());
        for p1 in [P1_SIGN, P1_LIST, P1_DELETE] {
            assert_eq!(send(&mut hsm, &mut store, p1, 3, &[]).0, SW_FILE_NOT_FOUND);
        }
        assert_eq!(
            send(&mut hsm, &mut store, P1_MAKE, THRESHOLD_SLOTS, &[]).0,
            SW_INCORRECT_P1P2
        );
        let mut b = [7; SHARE];
        b[..5].copy_from_slice(&[1, 2, 3, 1, 0]);
        assert!(save(&mut store, 3, &b));
        let (sw, r) = send(&mut hsm, &mut store, P1_LIST, 3, &[]);
        assert_eq!((sw, &r[..4], r.len()), (0x9000, &[2, 3, 1, 0][..], 68));
        assert_eq!(
            send(&mut hsm, &mut store, P1_SIGN, 3, &[]).0,
            SW_CONDITIONS_NOT_SATISFIED
        );
        assert_eq!(send(&mut hsm, &mut store, P1_MAKE, 3, &[]).0, 0x9000);
        b[4] = 1;
        assert!(save(&mut store, 3, &b));
        assert_eq!(
            send(&mut hsm, &mut store, P1_MAKE, 3, &[]).0,
            SW_CONDITIONS_NOT_SATISFIED
        );
        assert_eq!(send(&mut hsm, &mut store, P1_SIGN, 3, &[]).0, 0x9000);
        let no =
            crate::presence::mock::unattended(|| send(&mut hsm, &mut store, P1_DELETE, 3, &[]).0);
        assert_eq!(no, crate::presence::SW_NOT_APPROVED);
        assert_eq!(send(&mut hsm, &mut store, P1_DELETE, 3, &[]).0, 0x9000);
        assert_eq!(
            send(&mut hsm, &mut store, P1_LIST, 3, &[]).0,
            SW_FILE_NOT_FOUND
        );
    }

    #[test]
    fn a_box_gets_no_second_part_of_one_key() {
        let mut store = BlobStore::new();
        let mut b = [7; SHARE];
        b[..5].copy_from_slice(&[1, 2, 3, 1, 1]);
        assert!(save(&mut store, 3, &b));
        // Part 2 of the same key, and its own slot.
        b[3] = 2;
        assert!(elsewhere(&mut store, 0, &b));
        assert!(!elsewhere(&mut store, 3, &b));
        // The name of the key starts after the head and the seed.
        b[5 + 32] ^= 1;
        assert!(!elsewhere(&mut store, 0, &b));
    }

    #[test]
    fn the_screen_says_who_signs_and_what() {
        let code = *b"fifteen letters";
        let mut show = Show {
            t: 5,
            n: 5,
            party: 2,
            job: Job::Sign(0b11111),
            code,
        };
        let l = text(&show);
        assert_eq!((&l[0][..], &l[3][..]), ("SIGN 5 of 5", "Boxes 1 2 3 4 5"));
        assert_eq!((l[1].len(), l[2].len()), (14, 14));
        show.job = Job::Make;
        assert_eq!(&text(&show)[3][..], "Box 2. Same?");
        show.job = Job::Replace(4);
        let l = text(&show);
        assert_eq!((&l[0][..], &l[3][..]), ("REPLACE BOX 4", "I am 2. Same?"));
        show.job = Job::Replace(2);
        let l = text(&show);
        assert_eq!((&l[0][..], &l[3][..]), ("I AM NEW BOX 2", "Same on all?"));
    }
}
