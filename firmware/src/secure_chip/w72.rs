//! The NXP MCX W72 as an external ML-DSA signer (board version 4).
//!
//! The W72 runs the firmware in `w72/`; the link is described in
//! `w72/README.md`.  Its enclave makes the keys and signs, and keeps
//! nothing: each key comes back as a blob that only that one chip opens.
//!
//! The link is encrypted under a pairing key that both chips hold.  This
//! side derives it from the storage master key, so there is nothing to
//! store, and a W72 taken off its board signs for nobody.

use aes_gcm::{
    aead::{AeadInPlace, KeyInit},
    Aes256Gcm,
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use super::{busy, ChipError, MlDsaSigner, ParameterSet};

const PROTOCOL: u8 = 1;
const HEADER: usize = 4;
const TAG: usize = 16;
/// Longest frame either way (`FRAME_MAX` in `w72/src/device.h`).
pub const FRAME: usize = 12288;

const GREETING: u8 = 1;
const PAIR: u8 = 2;
const SESSION: u8 = 3;
const SEALED: u8 = 4;

const INFO: u8 = 1;
const RANDOM: u8 = 2;
const GENERATE: u8 = 3;
const SIGN: u8 = 4;

/// The greeting: the W72 copies NXP's firmware into its enclave first.
const START_MS: u32 = 5_000;
/// Nobody has timed a W72 yet, so this is only a bound on waiting for a
/// chip that will never answer.
const WORK_MS: u32 = 60_000;

/// The wires.  A frame is one chip-select period.  READY high means a frame
/// is waiting to be read, low that one can be sent.
pub trait Port {
    /// Pulse RESET with BOOT_CONFIG low.
    fn reset(&mut self);
    fn ready(&mut self) -> bool;
    fn select(&mut self, on: bool);
    fn send(&mut self, bytes: &[u8]);
    fn read(&mut self, buf: &mut [u8]);
    fn wait_ms(&mut self, ms: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pairing {
    None = 0,
    Paired = 1,
    /// The W72 can't open its own pairing key: its life cycle was changed
    /// after pairing, or its flash is damaged.
    Unreadable = 2,
    /// The enclave does not start.
    Broken = 3,
}

/// What the W72 says about itself in the clear, before any session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub pairing: Pairing,
    pub lifecycle: u8,
    pub firmware: u16,
}

/// Closed or locked for good: debug is off, and the keys that wrap the
/// blobs no longer change.
pub const fn closed(lifecycle: u8) -> bool {
    matches!(lifecycle, 0x1F | 0x9F)
}

struct Session {
    to_chip: Zeroizing<[u8; 32]>,
    from_chip: Zeroizing<[u8; 32]>,
    sent: u64,
    received: u64,
    lifecycle: u8,
}

pub struct W72<P: Port> {
    pub port: P,
    pair: Zeroizing<[u8; 32]>,
    session: Option<Session>,
    /// Make keys on a W72 that is still open.
    allow_open: bool,
    buf: [u8; FRAME],
}

/// The pairing key of this device.
pub fn pairing_key(smk: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut k = Zeroizing::new([0u8; 32]);
    // 32 bytes is a valid HKDF-SHA256 length.
    let _ = Hkdf::<Sha256>::new(None, smk).expand(b"hsm4 w72 pairing v1", &mut k[..]);
    k
}

fn mac(key: &[u8; 32], parts: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0u8; 32]);
    // HMAC takes a key of any length.
    if let Ok(mut m) = <Hmac<Sha256> as Mac>::new_from_slice(key) {
        parts.iter().for_each(|p| m.update(p));
        out.copy_from_slice(&m.finalize().into_bytes());
    }
    out
}

fn nonce(count: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&count.to_be_bytes());
    n
}

fn header(kind: u8, body: usize) -> [u8; HEADER] {
    // At most FRAME, checked by the callers.
    let [lo, hi] = (body as u16).to_le_bytes();
    [kind, PROTOCOL, lo, hi]
}

impl<P: Port> W72<P> {
    pub const fn new(port: P, pair: Zeroizing<[u8; 32]>, allow_open: bool) -> Self {
        Self {
            port,
            pair,
            session: None,
            allow_open,
            buf: [0; FRAME],
        }
    }

    fn wait(&mut self, ready: bool, mut ms: u32) -> Result<(), ChipError> {
        while self.port.ready() != ready {
            if ms == 0 {
                return Err(ChipError::Link);
            }
            if ms % 500 == 0 {
                busy();
            }
            ms -= 1;
            self.port.wait_ms(1);
        }
        Ok(())
    }

    /// Send `buf[..len]` as a frame of this kind.
    fn write_frame(&mut self, kind: u8, body: usize) -> Result<(), ChipError> {
        self.wait(false, 1_000)?;
        let h = header(kind, body);
        self.port.select(true);
        self.port.send(&h);
        self.port.send(&self.buf[..body]);
        self.port.select(false);
        Ok(())
    }

    /// Read a frame of this kind into `buf`; the length of its body.
    fn read_frame(&mut self, kind: u8, ms: u32) -> Result<usize, ChipError> {
        self.wait(true, ms)?;
        let mut h = [0u8; HEADER];
        self.port.select(true);
        self.port.read(&mut h);
        let len = usize::from(u16::from_le_bytes([h[2], h[3]]));
        let ok = h[0] == kind && h[1] == PROTOCOL && len <= FRAME - HEADER;
        if ok {
            self.port.read(&mut self.buf[..len]);
        }
        self.port.select(false);
        // After an error the chip answers nothing until a reset.
        ok.then_some(len).ok_or(ChipError::Link)
    }

    /// Restart the chip and read what it says.
    fn greet(&mut self) -> Result<(Status, [u8; 32]), ChipError> {
        self.session = None;
        self.port.reset();
        let n = self.read_frame(GREETING, START_MS)?;
        let &[pairing, l0, l1, l2, l3, f0, f1, ref nonce @ ..] = &self.buf[..n] else {
            return Err(ChipError::Link);
        };
        let pairing = match pairing {
            0 => Pairing::None,
            1 => Pairing::Paired,
            2 => Pairing::Unreadable,
            _ => Pairing::Broken,
        };
        let status = Status {
            pairing,
            lifecycle: lifecycle([l0, l1, l2, l3]),
            firmware: u16::from_le_bytes([f0, f1]),
        };
        let nonce = nonce.try_into().map_err(|_| ChipError::Link)?;
        Ok((status, nonce))
    }

    /// For the user: anyone on the wires could have written it.
    pub fn status(&mut self) -> Result<Status, ChipError> {
        Ok(self.greet()?.0)
    }

    /// Give a new W72 this device's pairing key.  It crosses the wires in
    /// the clear, once, and the chip takes no second one, so this belongs
    /// on the bench.  The life cycle comes first: changing it later makes
    /// the pairing and every key unreadable.
    pub fn pair(&mut self) -> Result<(), ChipError> {
        let (status, nonce) = self.greet()?;
        if status.pairing != Pairing::None || !(self.allow_open || closed(status.lifecycle)) {
            return Err(ChipError::Refused);
        }
        self.buf[..32].copy_from_slice(&self.pair[..]);
        let sent = self.write_frame(PAIR, 32);
        self.buf[..32].zeroize();
        sent?;
        let n = self.read_frame(PAIR, WORK_MS)?;
        let want = mac(&self.pair, &[b"hsm4 paired", &nonce]);
        if self.buf[..n] != want[..] {
            return Err(ChipError::Link);
        }
        self.connect()
    }

    fn connect(&mut self) -> Result<(), ChipError> {
        let (status, theirs) = self.greet()?;
        if status.pairing != Pairing::Paired {
            return Err(ChipError::Refused);
        }
        let mut ours = [0u8; 32];
        rand_core::RngCore::fill_bytes(&mut crate::protocol::sc_hsm::FwRng, &mut ours);
        let key = |from: &[u8]| mac(&self.pair, &[b"hsm4 link 1", from, &theirs, &ours]);
        let mut s = Session {
            to_chip: key(b"R"),
            from_chip: key(b"W"),
            sent: 0,
            received: 0,
            lifecycle: 0,
        };
        self.buf[..32].copy_from_slice(&ours);
        self.write_frame(SESSION, 32)?;
        // An answer under the new key: this is the chip we paired with.
        let n = self.open_answer(&mut s, WORK_MS)?;
        if n != 0 {
            return Err(ChipError::Link);
        }
        self.buf[0] = INFO;
        let n = self.exchange(&mut s, 1)?;
        let Ok(l) = <[u8; 4]>::try_from(&self.buf[..n.min(4)]) else {
            return Err(ChipError::Link);
        };
        s.lifecycle = lifecycle(l);
        self.session = Some(s);
        Ok(())
    }

    /// Send the request in `buf[..len]`; the answer's data is then in
    /// `buf[..n]`.
    fn exchange(&mut self, s: &mut Session, len: usize) -> Result<usize, ChipError> {
        if len + TAG + HEADER > FRAME {
            return Err(ChipError::Refused);
        }
        let gcm = Aes256Gcm::new((&*s.to_chip).into());
        let n = nonce(s.sent);
        s.sent += 1;
        let tag = gcm
            .encrypt_in_place_detached(&n.into(), &header(SEALED, len + TAG), &mut self.buf[..len])
            .map_err(|_| ChipError::Link)?;
        self.buf[len..len + TAG].copy_from_slice(&tag);
        self.write_frame(SEALED, len + TAG)?;
        self.open_answer(s, WORK_MS)
    }

    fn open_answer(&mut self, s: &mut Session, ms: u32) -> Result<usize, ChipError> {
        let len = self.read_frame(SEALED, ms)?;
        let len = len.checked_sub(TAG).ok_or(ChipError::Link)?;
        let gcm = Aes256Gcm::new((&*s.from_chip).into());
        let n = nonce(s.received);
        s.received += 1;
        let (body, tag) = self.buf[..len + TAG].split_at_mut(len);
        let aad = header(SEALED, len + TAG);
        gcm.decrypt_in_place_detached(&n.into(), &aad, body, (&*tag).into())
            .map_err(|_| ChipError::Link)?;
        match body.first() {
            Some(0) => {
                body.copy_within(1.., 0);
                Ok(len - 1)
            }
            // Bad request, not a blob of this chip, not a key of ours.
            Some(1..=3) => Err(ChipError::Refused),
            _ => Err(ChipError::Link),
        }
    }

    /// Run one request, written into `buf` by `fill`.  A session that has
    /// gone (the W72 was restarted) is made again, once.
    fn request(
        &mut self,
        mut fill: impl FnMut(&mut [u8; FRAME]) -> Option<usize>,
    ) -> Result<usize, ChipError> {
        for fresh in [false, true] {
            if self.session.is_none() {
                self.connect()?;
            } else if fresh {
                break;
            }
            let len = fill(&mut self.buf).ok_or(ChipError::Refused)?;
            let Some(mut s) = self.session.take() else {
                break;
            };
            match self.exchange(&mut s, len) {
                Err(ChipError::Link) => {}
                r => {
                    self.session = Some(s);
                    return r;
                }
            }
        }
        Err(ChipError::Link)
    }

    pub fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError> {
        for part in out.chunks_mut(255) {
            let want = part.len();
            let n = self.request(|b| {
                b[..2].copy_from_slice(&[RANDOM, want as u8]);
                Some(2)
            })?;
            part.copy_from_slice(self.buf[..n].get(..want).ok_or(ChipError::Link)?);
        }
        Ok(())
    }
}

/// The enclave's life cycle word; 0 (none of the known ones) if it is more
/// than one byte.
fn lifecycle(b: [u8; 4]) -> u8 {
    u8::try_from(u32::from_le_bytes(b)).unwrap_or(0)
}

/// Secret key + public key + 24 bytes.
pub const fn blob_len(set: ParameterSet) -> usize {
    24 + match set {
        ParameterSet::MlDsa44 => 2560 + 1312,
        ParameterSet::MlDsa65 => 4032 + 1952,
        ParameterSet::MlDsa87 => 4896 + 2592,
    }
}

impl<P: Port> MlDsaSigner for W72<P> {
    fn supports(&self, set: ParameterSet) -> bool {
        matches!(set, ParameterSet::MlDsa65 | ParameterSet::MlDsa87)
    }

    fn max_blob_len(&self) -> usize {
        blob_len(ParameterSet::MlDsa87)
    }

    fn generate(
        &mut self,
        set: ParameterSet,
        blob: &mut [u8],
        public_key: &mut [u8],
    ) -> Result<usize, ChipError> {
        let want = blob_len(set);
        if !self.supports(set) || blob.len() < want || public_key.len() != set.public_key_len() {
            return Err(ChipError::Refused);
        }
        if self.session.is_none() {
            self.connect()?;
        }
        let cycle = self.session.as_ref().map_or(0, |s| s.lifecycle);
        if !self.allow_open && !closed(cycle) {
            return Err(ChipError::Refused);
        }
        let n = self.request(|b| {
            b[..2].copy_from_slice(&[GENERATE, set as u8]);
            Some(2)
        })?;
        if n != want + public_key.len() {
            return Err(ChipError::Link);
        }
        blob[..want].copy_from_slice(&self.buf[..want]);
        public_key.copy_from_slice(&self.buf[want..n]);
        Ok(want)
    }

    fn sign(
        &mut self,
        set: ParameterSet,
        blob: &[u8],
        message: &[u8],
        context: &[u8],
        signature: &mut [u8],
    ) -> Result<(), ChipError> {
        let Ok(ctx) = u8::try_from(context.len()) else {
            return Err(ChipError::Refused);
        };
        if !self.supports(set)
            || blob.len() != blob_len(set)
            || signature.len() != set.signature_len()
        {
            return Err(ChipError::Refused);
        }
        let n = self.request(|b| {
            let mut at = 0;
            for part in [&[SIGN, set as u8, ctx][..], context, blob, message] {
                b.get_mut(at..at + part.len())?.copy_from_slice(part);
                at += part.len();
            }
            Some(at)
        })?;
        if n != signature.len() {
            return Err(ChipError::Link);
        }
        signature.copy_from_slice(&self.buf[..n]);
        Ok(())
    }
}

#[cfg(all(target_arch = "arm", feature = "rp2354a_v4"))]
pub use board::{install, with, Wires};

/// The device's W72, for core1.
#[cfg(all(target_arch = "arm", feature = "rp2354a_v4"))]
mod board {
    use super::*;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, Ordering};
    use embassy_rp::gpio::{Flex, Input, Output};
    use embassy_time::{block_for, Duration};

    /// Bit-banged: SPI1 stays with storage chip A, and at 1 to 2 MHz the
    /// longest frame takes about 0.1 s.
    pub struct Wires {
        pub boot_config: Output<'static>,
        pub miso: Input<'static>,
        pub cs: Output<'static>,
        pub sck: Output<'static>,
        pub mosi: Output<'static>,
        pub ready: Input<'static>,
        /// Open drain: driven low or let go.
        pub reset: Flex<'static>,
    }

    impl Wires {
        fn byte(&mut self, out: u8) -> u8 {
            let mut inp = 0;
            for bit in (0..8).rev() {
                self.mosi.set_level((out >> bit & 1 != 0).into());
                cortex_m::asm::delay(30);
                self.sck.set_high();
                inp = inp << 1 | u8::from(self.miso.is_high());
                cortex_m::asm::delay(30);
                self.sck.set_low();
            }
            inp
        }
    }

    impl Port for Wires {
        fn reset(&mut self) {
            self.cs.set_high();
            self.sck.set_low();
            self.boot_config.set_low();
            self.reset.set_low();
            self.reset.set_as_output();
            block_for(Duration::from_millis(1));
            self.reset.set_as_input();
        }
        fn ready(&mut self) -> bool {
            self.ready.is_high()
        }
        fn select(&mut self, on: bool) {
            block_for(Duration::from_micros(2));
            self.cs.set_level((!on).into());
            block_for(Duration::from_micros(2));
        }
        fn send(&mut self, bytes: &[u8]) {
            for b in bytes {
                self.byte(*b);
            }
        }
        fn read(&mut self, buf: &mut [u8]) {
            for b in buf {
                *b = self.byte(0);
            }
        }
        fn wait_ms(&mut self, ms: u32) {
            block_for(Duration::from_millis(ms.into()));
        }
    }

    struct Slot {
        busy: AtomicBool,
        chip: UnsafeCell<Option<W72<Wires>>>,
    }
    // SAFETY: reached only through `with` and `install`, one caller at a
    // time (`busy`).
    unsafe impl Sync for Slot {}
    static SLOT: Slot = Slot {
        busy: AtomicBool::new(false),
        chip: UnsafeCell::new(None),
    };

    fn hold<R>(f: impl FnOnce(&mut Option<W72<Wires>>) -> R) -> R {
        while SLOT.busy.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        // SAFETY: the flag gives this call exclusive access.
        let r = f(unsafe { &mut *SLOT.chip.get() });
        SLOT.busy.store(false, Ordering::Release);
        r
    }

    /// Once, at boot.  Without a storage key there is no pairing key.
    #[inline(never)]
    pub fn install(mut wires: Wires, smk: Option<&[u8; 32]>) {
        wires.reset.set_as_input();
        if let Some(smk) = smk {
            let open = crate::security::otp::DEV_STORAGE_KEY_ALLOWED;
            hold(|s| *s = Some(W72::new(wires, pairing_key(smk), open)));
        } else {
            // Dropping them would let the pins float.
            core::mem::forget(wires);
        }
    }

    pub fn with<R>(f: impl FnOnce(Option<&mut W72<Wires>>) -> R) -> R {
        hold(|s| f(s.as_mut()))
    }
}

/// Builds without the board: there is no chip.
#[cfg(not(any(test, all(target_arch = "arm", feature = "rp2354a_v4"))))]
mod none {
    use super::*;
    pub struct NoWires;
    impl Port for NoWires {
        fn reset(&mut self) {}
        fn ready(&mut self) -> bool {
            false
        }
        fn select(&mut self, _: bool) {}
        fn send(&mut self, _: &[u8]) {}
        fn read(&mut self, _: &mut [u8]) {}
        fn wait_ms(&mut self, _: u32) {}
    }
    pub fn with<R>(f: impl FnOnce(Option<&mut W72<NoWires>>) -> R) -> R {
        f(None)
    }
}
#[cfg(not(any(test, all(target_arch = "arm", feature = "rp2354a_v4"))))]
pub use none::with;

#[cfg(test)]
pub(crate) use tests::{sim, with};

#[cfg(test)]
#[path = "w72_tests.rs"]
mod tests;
