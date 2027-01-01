//! Random numbers: an HMAC_DRBG (SP 800-90A, `drbg`) seeded from the
//! chip's noise source.
//!
//! On the RP2350 that is the TRNG block (datasheet 12.12) with its own three
//! hardware checks on, read a whole 192-bit block at a time.  Every byte
//! also passes the SP 800-90B health tests before it is used, and the first
//! [`STARTUP_BYTES`] only feed those tests.  No SP 800-90B assessment of
//! this source exists.  The STM32H7S3's source has one (NIST's E255), for
//! the settings in `stm32h7/hw/src/rng.rs`.
//!
//! Any failure is final: [`fill_random`] returns an error and
//! [`fill_or_reset`] resets the chip.  Nothing falls back to raw or old
//! output.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(rp)]
use embassy_time::{Duration, Instant};
use pico2hsm_core::error::CryptoError;
use zeroize::{Zeroize, Zeroizing};

use super::drbg::{HealthTests, HmacDrbg, Served, SEED_LEN, STARTUP_BYTES};

const BLOCK_LEN: usize = 24;

struct State {
    drbg: Option<HmacDrbg>,
    /// Since the last seed.
    served: Served,
    health: HealthTests,
    started: bool,
}

/// The generator and the TRNG block, behind a spin lock: core1 draws from
/// it for commands, core0 for the key store.
struct Shared {
    locked: AtomicBool,
    state: UnsafeCell<State>,
}

// SAFETY: `with_state` hands out the state only while it holds the lock.
unsafe impl Sync for Shared {}

static SHARED: Shared = Shared {
    locked: AtomicBool::new(false),
    state: UnsafeCell::new(State {
        drbg: None,
        served: Served::new(),
        health: HealthTests::new(),
        started: false,
    }),
};

/// Never call from an interrupt handler: it could wait for itself.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    while SHARED
        .locked
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
    // SAFETY: the lock is held, so this is the only reference.
    let r = f(unsafe { &mut *SHARED.state.get() });
    SHARED.locked.store(false, Ordering::Release);
    r
}

#[cfg(rp)]
mod source {
    //! The RP2350's TRNG.
    use super::*;

    /// Longest wait for one TRNG block, which takes about 2 ms on average.
    const BLOCK_TIMEOUT: Duration = Duration::from_millis(1_000);

    /// Datasheet 12.12.2: chain length 1 and a sample count of 20 to 25 give
    /// acceptable results at about 2 ms a block.  All hardware checks stay on.
    fn configure() {
        let t = embassy_rp::pac::TRNG;
        t.trng_config().write(|w| w.set_rnd_src_sel(1));
        t.sample_cnt1().write(|w| *w = 25);
        t.trng_debug_control().write(|_| {});
    }

    fn stop() {
        let t = embassy_rp::pac::TRNG;
        t.rnd_source_enable().write(|w| w.set_rnd_src_en(false));
        t.rst_bits_counter().write(|w| w.set_rst_bits_counter(true));
    }

    /// Fill `out` from the noise source, through the health tests.
    pub fn noise(health: &mut HealthTests, out: &mut [u8]) -> Result<(), CryptoError> {
        let t = embassy_rp::pac::TRNG;
        configure();
        t.rnd_source_enable().write(|w| w.set_rnd_src_en(true));
        let mut r = Ok(());
        for chunk in out.chunks_mut(BLOCK_LEN) {
            let deadline = Instant::now() + BLOCK_TIMEOUT;
            while t.trng_busy().read().trng_busy() || !t.trng_valid().read().ehr_valid() {
                if t.rng_isr().read().autocorr_err() {
                    t.trng_sw_reset().write(|w| w.set_trng_sw_reset(true));
                    // The read is the delay the reset needs (12.12.5).
                    let _ = t.trng_sw_reset().read();
                    configure();
                    t.rnd_source_enable().write(|w| w.set_rnd_src_en(true));
                }
                if Instant::now() > deadline {
                    stop();
                    return Err(CryptoError::RngFailure);
                }
            }
            let mut block = Zeroizing::new([0u8; BLOCK_LEN]);
            // Reading word 5 frees the block for the next one.
            for (b, w) in block.chunks_mut(4).zip([
                t.ehr_data0(),
                t.ehr_data1(),
                t.ehr_data2(),
                t.ehr_data3(),
                t.ehr_data4(),
                t.ehr_data5(),
            ]) {
                b.copy_from_slice(&w.read().to_le_bytes());
            }
            r = r.and(health.check(&block[..]));
            chunk.copy_from_slice(&block[..chunk.len()]);
            crate::WATCHDOG_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
        }
        stop();
        r
    }
}

#[cfg(port)]
mod source {
    //! The noise source behind [`crate::port::Chip::noise`].
    use super::*;

    pub fn noise(health: &mut HealthTests, out: &mut [u8]) -> Result<(), CryptoError> {
        for chunk in out.chunks_mut(BLOCK_LEN) {
            let mut block = Zeroizing::new([0u8; BLOCK_LEN]);
            if !crate::port::chip().noise(&mut block[..]) {
                return Err(CryptoError::RngFailure);
            }
            health.check(&block[..])?;
            chunk.copy_from_slice(&block[..chunk.len()]);
            crate::WATCHDOG_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
}
use source::noise;

impl State {
    fn reseed(&mut self, extra: &[u8]) -> Result<(), CryptoError> {
        let r = self.try_reseed(extra);
        if r.is_err() {
            self.drbg = None;
        }
        r
    }

    fn try_reseed(&mut self, extra: &[u8]) -> Result<(), CryptoError> {
        if !self.started {
            let mut discard = [0u8; BLOCK_LEN];
            for _ in 0..STARTUP_BYTES / BLOCK_LEN {
                noise(&mut self.health, &mut discard)?;
            }
            discard.zeroize();
            self.started = true;
        }
        let mut seed = Zeroizing::new([0u8; SEED_LEN]);
        noise(&mut self.health, &mut seed[..])?;
        match self.drbg.as_mut() {
            Some(d) => d.reseed(&[&seed[..], extra]),
            None => {
                // The chip ID as personalization string.
                let id = crate::security::device::chip_id().to_le_bytes();
                self.drbg = Some(HmacDrbg::new(&[&seed[..], b"pico2hsm", &id, extra]));
            }
        }
        self.served = Served::new();
        Ok(())
    }
}

/// Fill `buf` with random bytes.  On an error `buf` is all zero.
pub fn fill_random(buf: &mut [u8]) -> Result<(), CryptoError> {
    buf.fill(0);
    let r = with_state(|s| {
        buf.chunks_mut(Served::BYTES).try_for_each(|part| {
            if s.drbg.is_none() || !s.served.room_for(part.len()) {
                s.reseed(&[])?;
            }
            s.served.add(part.len());
            s.drbg
                .as_mut()
                .ok_or(CryptoError::RngFailure)?
                .generate(part, &[])
        })
    });
    if r.is_err() {
        buf.zeroize();
    }
    r
}

/// [`fill_random`], or reset the chip if the generator has failed.
///
/// For callers that cannot propagate an error (`RngCore::fill_bytes`,
/// challenge/nonce helpers).  Handing out a zero or predictable buffer as a
/// nonce, salt or key is never acceptable on an HSM, and a panic is not
/// enough: with `panic = abort` RAII guards such as `WatchdogSuppressGuard`
/// never run, so the stall detector could stay disarmed.  A full reset is the
/// only state known to be safe.
pub fn fill_or_reset(buf: &mut [u8]) {
    if fill_random(buf).is_err() {
        // No log: core1 must not block on RTT, and a queued CDC line would
        // never be sent before the reset.  Through the watchdog: a full
        // chip reset from either core, with the cause kept for the boot log.
        crate::watchdog::reset_now(crate::watchdog::ResetCause::RngFailure);
    }
}

/// Reseed now.
pub fn reseed() -> Result<(), CryptoError> {
    reseed_with(&[])
}

/// Reseed now, with bytes from another source as well.  They can't make
/// the generator worse, whatever they are, and no entropy is claimed.
pub fn reseed_with(extra: &[u8]) -> Result<(), CryptoError> {
    with_state(|s| s.reseed(extra))
}
