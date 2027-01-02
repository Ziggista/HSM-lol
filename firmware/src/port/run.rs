//! Start-up and the running device on a chip behind [`super::Chip`].
//!
//! The binary does, in this order:
//!
//! 1. set the clocks and pins up, [`super::install`] the chip;
//! 2. `let device = run::boot(parts)` in thread mode;
//! 3. start an interrupt executor with [`feeder`] and [`usb`];
//! 4. `device.serve()`, which never returns.
//!
//! The steps and their order are those of the RP2350's `main.rs`; what is
//! missing is the hand-over of flash work between two cores.

use super::flash::PageFlash;
use super::{panel, pin_pad, screen, zeroise};
use crate::apdu::dispatcher::Dispatcher;
use crate::mailbox::{Mailbox, Taken};
use crate::security::key_management::KeyObject;
use crate::storage::keystore_v2::StoreStatus;
use crate::storage::mirror::{Health, M95p, SpiPort};
use crate::storage::retry_counter::RetryCounterBackend;
use crate::storage::{KeyStore, SoPin, SoPinHome, StoreReport};
use crate::transport::ccid::{CcidError, CcidTransport};
use crate::watchdog::{self, crumb, ResetCause};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use heapless::Vec;
use pico2hsm_core::error::{HsmError, StorageError};
use pico2hsm_core::key::{AppletId, KeyId};
use static_cell::StaticCell;
use zeroize::Zeroizing;

#[cfg(not(feature = "stm32h7s3"))]
#[path = "run_inside.rs"]
mod home;
#[cfg(feature = "stm32h7s3")]
#[path = "run_outside.rs"]
mod home;
#[cfg(feature = "rsa")]
pub use home::BoardPoolRegion;
#[cfg(feature = "stm32h7s3")]
pub use home::{staging, FlashWires};
pub use home::{BoardCounterLog, BoardKeyStore, BoardStoreChip};

// ─── What the board brings ───────────────────────────────────────────────────

/// One of the two external memory chips' wires.
pub struct Wires(pub &'static mut (dyn SpiPort + Send));

impl SpiPort for Wires {
    fn select(&mut self, on: bool) {
        self.0.select(on);
    }
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError> {
        self.0.transfer(buf)
    }
    fn delay_us(&mut self, us: u32) {
        self.0.delay_us(us);
    }
}

use crate::secure_chip::se05x::{Bus, NoAnswer, Se05x};

/// The secure chip's wires.
pub struct ChipWires(pub &'static mut (dyn Bus + Send));

impl Bus for ChipWires {
    fn write(&mut self, data: &[u8]) -> Result<(), NoAnswer> {
        self.0.write(data)
    }
    fn read(&mut self, data: &mut [u8]) -> Result<(), NoAnswer> {
        self.0.read(data)
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.0.sleep_ms(ms);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
}

pub struct Parts {
    pub flash: &'static dyn PageFlash,
    pub chip_a: Wires,
    pub chip_b: Wires,
    pub secure_chip: ChipWires,
    /// The 64 MB flash, where the key store and the firmware are.
    #[cfg(feature = "stm32h7s3")]
    pub big: FlashWires,
    /// Who may sign a new firmware: the loader's keys.
    #[cfg(feature = "stm32h7s3")]
    pub boot_keys: &'static [pico2hsm_u5boot::image::Key],
    /// A big memory chip that the firmware doesn't use, for the wipe.
    #[cfg(not(feature = "stm32h7s3"))]
    pub bulk: Option<&'static mut (dyn zeroise::Bulk + Send)>,
    /// The wires to the W72.
    #[cfg(feature = "w72")]
    pub w72: Option<crate::secure_chip::w72::Wires>,
    /// What the storage key is made from: a value only this chip can
    /// compute (once locked).  `None`: the hardware failed.
    pub hardware_key: Option<Zeroizing<[u8; 32]>>,
}

/// Builds that may run on an unlocked chip, whose key is no secret.
pub const DEV_STORAGE_KEY_ALLOWED: bool =
    cfg!(any(debug_assertions, feature = "insecure-dev-keystore"));

// ─── Start-up ────────────────────────────────────────────────────────────────

/// Until [`Device::serve`]: nobody but the start-up code feeds the watchdog.
static STARTING: AtomicBool = AtomicBool::new(true);

pub fn starting() -> bool {
    STARTING.load(SeqCst)
}

/// The storage key, if this build may use what the chip offers.
fn storage_key(hardware: Option<Zeroizing<[u8; 32]>>) -> Option<Zeroizing<[u8; 32]>> {
    let ikm = hardware?;
    let secret = super::chip().locks().key_secret;
    if !secret && !DEV_STORAGE_KEY_ALLOWED {
        defmt::error!("chip not locked: key store disabled (its key is no secret yet)");
        return None;
    }
    if !secret {
        defmt::warn!("chip not locked: INSECURE development storage key");
    }
    let mut key = Zeroizing::new([0u8; 32]);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(b"pico2hsm-smk"), &ikm[..])
        .expand(b"storage-master-key", &mut key[..])
        .ok()?;
    super::note_storage_key(secret);
    Some(key)
}

fn boot_health(ks_ok: bool, key_present: bool, store: &BoardKeyStore) -> u8 {
    use crate::display_snapshot::health;
    let mut f = 0;
    if store.status() == StoreStatus::NeedsFormat {
        f |= health::NEEDS_FORMAT;
    } else if !ks_ok {
        f |= health::KS_INIT_FAILED;
    }
    if !key_present {
        f |= health::SMK_MISSING;
    }
    if crate::security::device::provisioned() {
        f |= health::PROVISIONED;
    }
    f
}

pub struct Device {
    flash: &'static dyn PageFlash,
    dispatcher: &'static mut Dispatcher,
    store: &'static mut BoardKeyStore,
}

/// Everything up to the first command.  Thread mode, with [`super::install`]
/// done and the time driver running.
///
/// Not inlined: in `main` its variables would stay on the stack for good.
#[inline(never)]
pub fn boot(#[allow(unused_mut)] mut parts: Parts) -> Device {
    use super::{chip, Light};
    let report = watchdog::boot_init();
    defmt::info!(
        "last reset: {}, watchdog resets in a row: {}, crumbs {=u32:08x} {=u32:08x}",
        watchdog::describe(report.last),
        report.wdt_resets,
        report.crumbs.0,
        report.crumbs.1
    );
    chip().light(Light::Red, false);
    chip().light(Light::Green, false);
    if !crate::crypto::selftest::early() {
        // The board never gets as far as USB: ten red blinks say why.
        for i in 0..20 {
            chip().light(Light::Red, i % 2 == 0);
            embassy_time::block_for(Duration::from_millis(100));
        }
        watchdog::reset_now(ResetCause::BootCheck);
    }
    crate::allocator::init();

    let flash = parts.flash;
    #[cfg(feature = "w72")]
    let w72 = parts.w72.take();
    let (mut memories, secure_chip, hardware_key) = home::memories(parts);
    let key = storage_key(hardware_key);
    let key_present = key.is_some();
    if let Some(key) = &key {
        // As on the RP2350 boards: the chip is first asked in `serve`, and
        // a key that others can work out must not go onto it for good.
        static CHIP: StaticCell<Se05x<ChipWires>> = StaticCell::new();
        let (keys, pin_secret) = crate::secure_chip::se05x::board_secrets(key);
        crate::secure_chip::vault::install(
            CHIP.init(Se05x::new(
                secure_chip,
                keys,
                super::storage_key_is_secret(),
            )),
            pin_secret,
        );
        #[cfg(feature = "w72")]
        if let Some(wires) = w72 {
            // An open W72 is for an open box only.
            crate::secure_chip::w72::install(wires, key, !super::storage_key_is_secret());
        }
    }
    if let Some(job) = zeroise::requested(flash) {
        wipe_and_restart(job, flash, &mut memories);
    }
    let (ks, r) = home::open_store(flash, memories, key);
    let whole = ks.health().is_some_and(|h| h.whole());
    chip().light(Light::Red, r.is_err() || !whole);
    chip().light(Light::Green, true);

    static STORE: StaticCell<BoardKeyStore> = StaticCell::new();
    static DISPATCHER: StaticCell<Dispatcher> = StaticCell::new();
    let store = STORE.init(ks);
    let dispatcher = Dispatcher::init_in_place(DISPATCHER.uninit());
    if Dispatcher::migrate_retry_counters(store).is_err() {
        defmt::error!("retry counters: set-up FAILED, credentials blocked");
    }
    dispatcher.load_keys_from_store(store);
    dispatcher.migrate_domain(store);
    dispatcher.set_boot_health(boot_health(r.is_ok(), key_present, store));
    dispatcher.note_session(crate::SESSION_EPOCH.load(SeqCst));
    crate::display_snapshot::publish(&dispatcher.display_snapshot());
    pin_pad::announce(store, panel::keys().is_some());
    Device {
        flash,
        dispatcher,
        store,
    }
}

// ─── Zeroise ─────────────────────────────────────────────────────────────────

/// Overwrite the unused part of the stack, where the start before this one
/// may have left keys.  (Statics and the heap are zeroed at every start.)
#[inline(never)]
fn clear_stack() {
    extern "C" {
        static _stack_end: u8;
    }
    let mut at = core::ptr::addr_of!(_stack_end) as u32;
    let here = cortex_m::register::msp::read() - 256;
    while at < here {
        // SAFETY: free stack below this function's frame.
        unsafe { (at as *mut u32).write_volatile(0) };
        at += 4;
    }
}

/// The keys are gone; have the W72 forget this box too.
fn forget_w72() -> zeroise::W72 {
    use zeroise::W72;
    #[cfg(feature = "w72")]
    return match crate::secure_chip::w72::with(|c| c.map(|c| c.forget())) {
        Some(Ok(())) => W72::Nothing,
        r => {
            defmt::warn!("zeroise: W72: {}", defmt::Debug2Format(&r));
            W72::NotReached
        }
    };
    #[cfg(not(feature = "w72"))]
    if panel::switches().is_some_and(|s| s.w72_on) {
        W72::Untouched
    } else {
        W72::Nothing
    }
}

/// Carry a confirmed wipe through, before anything else has started.
#[inline(never)]
fn wipe_and_restart(
    job: zeroise::Job,
    flash: &'static dyn PageFlash,
    memories: &mut home::Memories,
) -> ! {
    use super::{chip, Light};
    let pause = || {
        watchdog::progress();
        embassy_time::block_for(Duration::from_millis(5));
    };
    defmt::warn!("zeroise: wiping");
    panel::approve_light(false);
    clear_stack();
    loop {
        let report = home::wipe(
            job,
            flash,
            memories,
            // Its link needs random numbers, and without them the chip
            // would restart here for ever instead of saying so.
            &mut || {
                crate::crypto::rng::reseed().is_ok() && crate::secure_chip::vault::wipe().is_ok()
            },
            &mut |lines| {
                watchdog::progress();
                chip().light(Light::Red, Instant::now().as_millis() % 500 < 250);
                panel::show(lines);
            },
        );
        let w72 = if report.complete() {
            forget_w72()
        } else {
            zeroise::W72::Nothing
        };
        let done = report.complete() && zeroise::finish(flash);
        defmt::warn!("zeroise: {}", defmt::Debug2Format(&report));
        chip().light(Light::Red, !done);
        chip().light(Light::Green, done);
        if done {
            let text = report.text(w72);
            while panel::armed() {
                panel::show(&text);
                pause();
            }
            chip().reset();
        }
        // Another try for a press; or whoever holds the box takes the power
        // away, and the next start tries again.
        let text = if report.complete() {
            screen::lines([
                "WIPE NOT DONE",
                "Keys are gone,",
                "mark is not.",
                "APPROVE: retry",
            ])
        } else {
            report.text(w72)
        };
        let mut press = crate::presence::Press::default();
        // The lock going off is as good as a press, if it is all that is
        // in the way.  Seen on first: a chip that stays locked without the
        // switch must not have the secure chip wiped over and over.
        let mut on = false;
        let mut unlocked = || {
            let now = panel::switches().map(|s| s.backup_lock);
            on |= now == Some(true);
            report.waits_for_lock() && on && now == Some(false)
        };
        while !press.sample(chip().button_down()) && !unlocked() {
            panel::show(&text);
            panel::approve_light(press.live());
            pause();
        }
        panel::approve_light(false);
    }
}

/// The front panel between commands.
struct Front {
    flash: &'static dyn PageFlash,
    arming: zeroise::Arming,
    next_look: Instant,
    /// The backup lock as last acted on.
    lock: Option<bool>,
    /// What the screen says, and since when.
    said: screen::Lines,
    since: Instant,
}

/// The screen goes dark when nothing has changed for this long.
const SCREEN_ON: Duration = Duration::from_secs(300);

impl Front {
    fn new(flash: &'static dyn PageFlash) -> Self {
        Front {
            flash,
            arming: zeroise::Arming::default(),
            next_look: Instant::now(),
            lock: panel::switches().map(|s| s.backup_lock),
            said: screen::Lines::default(),
            since: Instant::now(),
        }
    }

    /// Look at the switches.  `true`: zeroise is armed, so come back within
    /// milliseconds.
    fn look(&mut self, store: &mut BoardKeyStore, dispatcher: &mut Dispatcher) -> bool {
        if !panel::fitted() || (Instant::now() < self.next_look) {
            return false;
        }
        if panel::armed() {
            self.arm(dispatcher);
            return true;
        }
        self.arming
            .step(Instant::now().as_millis(), false, false, false);
        self.next_look = Instant::now() + Duration::from_millis(100);
        // Off, should an earlier "off" not have got through.
        panel::approve_light(false);
        if let Some(s) = panel::switches() {
            if self.lock != Some(s.backup_lock) {
                self.lock = Some(s.backup_lock);
                home::lock(store, s.backup_lock);
            }
        }
        #[cfg(feature = "stm32h7s3")]
        home::daily_check(store, self.lock == Some(true));
        self.status(store);
        false
    }

    fn arm(&mut self, dispatcher: &mut Dispatcher) {
        use zeroise::Step;
        let locked = home::LOCK_STOPS_WIPE && panel::switches().is_some_and(|s| s.backup_lock);
        let down = super::chip().button_down();
        let step = self
            .arming
            .step(Instant::now().as_millis(), true, locked, down);
        panel::approve_light(match step {
            Step::Armed(live) => live,
            // Blinking: something is happening.
            Step::Counting(_) => Instant::now().as_millis() % 250 < 125,
            _ => false,
        });
        panel::show(&zeroise::text(step));
        self.said = screen::Lines::default();
        watchdog::progress();
        if step != Step::Go {
            embassy_time::block_for(Duration::from_millis(5));
            return;
        }
        let job = zeroise::Job {
            secure_chip: dispatcher.chip_bound() || crate::secure_chip::vault::answered(),
        };
        // This drops every key in use.
        dispatcher.clear_session();
        dispatcher.reset_in_place();
        if zeroise::request(self.flash, job) {
            super::chip().reset();
        }
    }

    fn status(&mut self, store: &BoardKeyStore) {
        use super::{chip, Light};
        let broken = crate::crypto::selftest::failed();
        let up = store.status() == StoreStatus::Up;
        let health = store.health().unwrap_or_default();
        chip().light(Light::Red, !up || !health.whole() || broken);
        #[cfg(feature = "stm32h7s3")]
        let health = home::with_firmware(health);
        let [a, b] = health.chip_ok;
        panel::errors(
            [
                (broken, panel::SELF_TEST),
                (!up, panel::KEY_STORE),
                (!a, panel::BACKUP_A),
                (!b, panel::BACKUP_B),
                (health.main_lost, panel::FLASH),
            ]
            .into_iter()
            .fold(0, |all, (on, bit)| if on { all | bit } else { all }),
        );
        let locked = self.lock == Some(true);
        let copies = match (health.chip_ok, locked) {
            _ if health.main_lost => "Flash fault",
            ([true, true], _) => "",
            (_, true) => "Backups behind",
            ([false, true], _) => "Backup A fault",
            ([true, false], _) => "Backup B fault",
            _ => "Backups fault",
        };
        let mut lines = screen::lines([
            match (broken, up) {
                (true, _) => "SELF-TEST FAILED",
                (_, false) => "KEY STORE FAULT",
                _ => "HSM ready",
            },
            copies,
            if locked { "Backups locked" } else { "" },
            if NO_USB.load(SeqCst) {
                "USB clock fault"
            } else {
                ""
            },
        ]);
        // Switch 7 is easily forgotten, and then no PIN seems to fit.
        #[cfg(feature = "w72")]
        if let Some(s) = panel::switches().filter(|s| s.pin_to_w72) {
            if let Some(l) = lines.iter_mut().find(|l| l.is_empty()) {
                let _ = l.push_str(if s.w72_on {
                    "PIN is for W72"
                } else {
                    "W72 has no power"
                });
            }
        }
        #[cfg(not(feature = "w72"))]
        let _ = &mut lines;
        if RESULT_UNTIL.load(SeqCst).wrapping_sub(now_u32()) as i32 > 0 {
            self.said = screen::Lines::default();
            return;
        }
        if lines != self.said {
            (self.said, self.since) = (lines.clone(), Instant::now());
        }
        if self.since.elapsed() < SCREEN_ON {
            panel::show(&lines);
        } else {
            panel::show(&screen::Lines::default());
        }
    }
}

/// The crystal that USB needs doesn't run, so no computer can reach this board.
pub static NO_USB: AtomicBool = AtomicBool::new(false);

/// What came of typing a PIN stays on the screen until then, in ms.
static RESULT_UNTIL: AtomicU32 = AtomicU32::new(0);
const RESULT_MS: u32 = 2500;

fn now_u32() -> u32 {
    Instant::now().as_millis() as u32
}

/// The front panel while a PIN is typed, or a serial command waits.
struct Person;

impl pin_pad::Desk for Person {
    fn keys(&mut self) -> Option<u32> {
        panel::keys()
    }
    fn show(&mut self, text: &screen::Lines) {
        // APPROVE does nothing now.
        panel::approve_light(false);
        panel::show(text);
    }
    fn update(&mut self, text: &screen::Lines) {
        panel::update(text);
    }
    fn say(&mut self, text: &screen::Lines) {
        panel::show(text);
        RESULT_UNTIL.store(now_u32().wrapping_add(RESULT_MS), SeqCst);
    }
    fn now_ms(&self) -> u64 {
        Instant::now().as_millis()
    }
    fn pause(&mut self) -> Result<(), pin_pad::Stop> {
        if panel::armed() {
            return Err(pin_pad::Stop::Armed);
        }
        if crate::requester_gone() {
            return Err(pin_pad::Stop::Gone);
        }
        #[cfg(feature = "serial-cli")]
        if super::serial::running() {
            refuse_host();
        }
        crate::WATCHDOG_HEARTBEAT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        embassy_time::block_for(Duration::from_millis(5));
        Ok(())
    }
    fn approve(&mut self, text: &screen::Lines) -> Result<(), u16> {
        crate::presence::require_saying(text)
    }
}

// ─── The serial command line ─────────────────────────────────────────────────

/// The serial port and the clock, for `crate::cli`.
#[cfg(feature = "serial-cli")]
struct Wire;

/// The host's session ended while the serial port had the applets.
#[cfg(feature = "serial-cli")]
static HOST_LEFT: AtomicBool = AtomicBool::new(false);

/// A clock for chips without one: seconds since 1970 when this box started,
/// or 0.  Gone with the power.
#[cfg(feature = "serial-cli")]
static STARTED_AT: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "serial-cli")]
impl crate::cli::Port for Wire {
    fn take(&mut self) -> Option<u8> {
        super::serial::take()
    }
    fn put(&mut self, byte: u8) {
        // The port always drains: it has no handshake.
        while !super::serial::send(byte) {
            watchdog::progress();
            embassy_time::block_for(Duration::from_micros(100));
        }
    }
    fn cancelled(&mut self) -> bool {
        super::serial::cancelled()
    }
    fn forgive(&mut self) {
        super::serial::forgive();
    }
    fn lost(&mut self) -> bool {
        super::serial::lost()
    }
    fn utc(&self) -> Option<u64> {
        super::chip().utc().or_else(|| {
            let start = STARTED_AT.load(SeqCst);
            (start != 0).then(|| u64::from(start) + Instant::now().as_secs())
        })
    }
    fn set_utc(&mut self, t: u64) -> Option<bool> {
        if super::chip().set_utc(t) {
            return Some(true);
        }
        let start = t.checked_sub(Instant::now().as_secs())?;
        STARTED_AT.store(u32::try_from(start).ok()?, SeqCst);
        Some(false)
    }
    fn host_left(&mut self) -> bool {
        HOST_LEFT.swap(false, SeqCst)
    }
}

/// While the serial port has the applets, the host's commands get
/// "conditions of use not satisfied".
#[cfg(feature = "serial-cli")]
fn refuse_host() {
    let Some(apdu) = APDU_BOX.try_take() else {
        return;
    };
    let gone = apdu.is_empty();
    drop(apdu);
    if gone {
        HOST_LEFT.store(true, SeqCst);
    }
    fill_response(|out| {
        if !gone {
            let _ = out.extend_from_slice(&[0x69, 0x85]);
        }
    });
    answer();
}

/// The command line and its buffers: 35 KB.
#[cfg(feature = "serial-cli")]
static CLI: static_cell::ConstStaticCell<crate::cli::Cli> =
    static_cell::ConstStaticCell::new(crate::cli::Cli::new());

/// A started answer is fetched within this, or the host has given up on it.
#[cfg(feature = "serial-cli")]
const FETCH_TIME: Duration = Duration::from_secs(2);

#[cfg(feature = "serial-cli")]
struct Serial {
    cli: &'static mut crate::cli::Cli,
    /// When the host's last command was over.
    host_at: Instant,
}

#[cfg(feature = "serial-cli")]
impl Serial {
    fn with<R>(
        &mut self,
        store: &mut BoardKeyStore,
        d: &mut Dispatcher,
        f: impl FnOnce(&mut crate::cli::Cli, &mut crate::cli::Env<'_>) -> R,
    ) -> R {
        super::serial::run(true);
        let r = f(
            self.cli,
            &mut crate::cli::Env {
                port: &mut Wire,
                desk: &mut Person,
                d,
                ks: &mut Store(store),
            },
        );
        super::serial::run(false);
        if self.cli.start_over() {
            crate::RELOAD_AFTER_APDU.store(true, SeqCst);
        }
        reload(store, d);
        r
    }

    /// Run what has come in.  `true`: there was something.
    fn poll(&mut self, store: &mut BoardKeyStore, d: &mut Dispatcher) -> bool {
        if d.answer_pending() && self.host_at.elapsed() < FETCH_TIME {
            return false;
        }
        crumb(0x0217_0000);
        let some = self.with(store, d, |cli, env| cli.poll(env));
        if some {
            crate::display_snapshot::publish(&d.display_snapshot());
        }
        some
    }
}

// ─── Thread mode: commands ───────────────────────────────────────────────────

/// The APDU on its way to thread mode, and the response on its way back.
static APDU_BOX: Mailbox<4096> = Mailbox::new();
static RESP_BOX: Mailbox<{ pico2hsm_core::apdu::MAX_RESPONSE + 2 }> = Mailbox::new();
static RESP_READY: Signal<CriticalSectionRawMutex, ()> = Signal::new();

type Response = Taken<'static, { pico2hsm_core::apdu::MAX_RESPONSE + 2 }>;

/// Keys wiped per step, so that a large wipe keeps counting as progress.
const WIPE_STEP_KEYS: usize = 4;

/// The store as commands see it.
struct Store<'a>(&'a mut BoardKeyStore);

impl KeyStore for Store<'_> {
    fn save_key(&mut self, obj: &KeyObject) -> Result<(), HsmError> {
        self.0.save_key(obj)
    }
    fn fetch_key(&mut self, id: KeyId) -> Result<Option<KeyObject>, HsmError> {
        let r = self.0.fetch_key(id);
        // The store may have gone bad since its last check: repair it and
        // read again.
        if r.is_err() && self.scrub().is_ok() {
            return self.0.fetch_key(id);
        }
        r
    }
    fn erase_key(&mut self, id: KeyId) -> Result<(), HsmError> {
        self.0.erase_key(id)
    }
    fn wipe_all(&mut self) -> Result<(), HsmError> {
        self.0.wipe_all()
    }
    fn wipe_by_owner(&mut self, owner: AppletId) -> Result<(), HsmError> {
        while self.0.wipe_by_owner_step(owner, WIPE_STEP_KEYS)? {
            watchdog::progress();
        }
        Ok(())
    }
    fn enumerate_keys(&self) -> Vec<KeyId, 64> {
        Vec::new()
    }
    fn for_each_key(&self, _: &mut dyn FnMut(KeyId)) {}
    fn holds_any(&self, owner: AppletId) -> bool {
        self.0.holds_any(owner)
    }
    fn retry_counters(&mut self) -> Option<&mut dyn RetryCounterBackend> {
        self.0.retry_counters()
    }
    fn format_store(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        self.0.format_store(so_pin_verified)?;
        // Every applet's state in memory describes the old store.
        crate::RELOAD_AFTER_APDU.store(true, SeqCst);
        Ok(())
    }
    fn so_pin_home(&self) -> SoPinHome {
        self.0.so_pin_home()
    }
    fn set_binding_so_pin(&mut self, so: Option<&SoPin>) -> Result<(), HsmError> {
        self.0.set_binding_so_pin(so)
    }
    fn reset_sc_hsm(&mut self, so: &SoPin) -> Result<(), HsmError> {
        self.0.reset_sc_hsm(so)
    }
    fn store_report(&self) -> Option<StoreReport> {
        self.0.store_report()
    }
    fn storage_health(&self) -> Option<Health> {
        self.0.storage_health()
    }
    #[cfg(feature = "stm32h7s3")]
    fn wear(&self) -> Option<[crate::storage::health_log::Chip; 3]> {
        self.0.wear()
    }
    fn read_health_log(&mut self, chip: u8, at: u32, out: &mut [u8]) -> Result<(), HsmError> {
        self.0.read_health_log(chip, at, out)
    }
    fn scrub(&mut self) -> Result<(), HsmError> {
        self.0.scrub()
    }
    fn open_degraded(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        self.0.open_degraded(so_pin_verified)?;
        crate::RELOAD_AFTER_APDU.store(true, SeqCst);
        Ok(())
    }
    fn accept_store(&mut self, so_pin_verified: bool, lost: u64) -> Result<(), HsmError> {
        let r = self.0.accept_store(so_pin_verified, lost);
        crate::RELOAD_AFTER_APDU.store(true, SeqCst);
        r
    }
    #[cfg(feature = "rsa")]
    fn rsa_pool(&mut self) -> Option<&mut dyn crate::storage::rsa_pool::PoolBackend> {
        self.0.rsa_pool()
    }
}

/// Idle-time work stops for a waiting command, or after this long.
#[cfg(feature = "rsa")]
struct Slice(Instant);

#[cfg(feature = "rsa")]
impl crate::crypto::rsa_keygen::Budget for Slice {
    fn should_yield(&mut self) -> bool {
        APDU_BOX.is_full() || Instant::now() >= self.0
    }
}

#[cfg(feature = "rsa")]
fn pool_slice(store: &mut BoardKeyStore) -> bool {
    let mut budget = Slice(Instant::now() + Duration::from_millis(20));
    let act = crate::rsa_pool::background(&mut Store(store), &mut budget);
    crate::WATCHDOG_HEARTBEAT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    act == crate::rsa_pool::Activity::Worked
}

fn next_apdu(
    store: &mut BoardKeyStore,
    dispatcher: &mut Dispatcher,
    front: &mut Front,
    #[cfg(feature = "serial-cli")] serial: &mut Serial,
) -> Taken<'static, 4096> {
    loop {
        // First, so that a busy host can't keep a person from wiping.
        let armed = front.look(store, dispatcher);
        #[cfg(feature = "serial-cli")]
        if !armed && serial.poll(store, dispatcher) {
            continue;
        }
        #[cfg(feature = "serial-cli")]
        let ours = serial.cli.has_the_box();
        #[cfg(not(feature = "serial-cli"))]
        let ours = false;
        if ours {
            #[cfg(feature = "serial-cli")]
            refuse_host();
        } else if let Some(apdu) = APDU_BOX.try_take() {
            return apdu;
        }
        if armed {
            continue;
        }
        #[cfg(feature = "rsa")]
        if pool_slice(store) {
            continue;
        }
        // `post_apdu` sets the event, so one that comes between the check
        // and here ends the wait at once.
        cortex_m::asm::wfe();
    }
}

/// Write the response; the USB side is told by [`answer`].
fn fill_response(f: impl FnOnce(&mut pico2hsm_core::apdu::ResponseBytes)) {
    // The USB side drops the previous response before it posts the next
    // command, so this never waits.
    while RESP_BOX.is_full() {
        core::hint::spin_loop();
    }
    let _ = RESP_BOX.try_fill(f);
}

fn answer() {
    RESP_READY.signal(());
}

/// Start the applets over, if the command asked for it: the store has
/// changed under them.
fn reload(store: &mut BoardKeyStore, dispatcher: &mut Dispatcher) -> bool {
    if !crate::RELOAD_AFTER_APDU.swap(false, SeqCst) {
        return false;
    }
    dispatcher.reset_in_place();
    dispatcher.note_store(store.store_report());
    dispatcher.load_keys_from_store(store);
    crate::display_snapshot::publish(&dispatcher.display_snapshot());
    true
}

/// Mix random bytes from the secure chip into the generator, if it answers.
#[inline(never)]
fn meet_chip() {
    let mut seed = Zeroizing::new([0u8; 32]);
    if crate::secure_chip::vault::random(&mut seed[..]).is_ok()
        && crate::crypto::rng::reseed_with(&seed[..]).is_err()
    {
        watchdog::reset_now(ResetCause::RngFailure);
    }
}

impl Device {
    /// Run commands for good.  [`feeder`] must be running.
    pub fn serve(self) -> ! {
        use crate::display_snapshot::publish;
        let Device {
            flash,
            dispatcher,
            store,
        } = self;
        STARTING.store(false, SeqCst);

        // On any failure here every command is refused (`selftest::failed`).
        let rng_ok = crate::crypto::rng::reseed().is_ok();
        // The algorithms first: the check of the firmware uses one of them.
        let rng_ok = rng_ok & crate::crypto::selftest::late();
        #[cfg(feature = "mldsa")]
        let rng_ok = rng_ok & crate::crypto::selftest::firmware_intact();
        #[cfg(feature = "rsa")]
        crate::rsa_pool::with_engine(|e| e.set_rng_ok(rng_ok));
        let _ = rng_ok;
        meet_chip();

        let mut session = crate::SESSION_EPOCH.load(SeqCst);
        let mut front = Front::new(flash);
        #[cfg(feature = "serial-cli")]
        let mut serial = Serial {
            cli: CLI.take(),
            host_at: Instant::now(),
        };
        loop {
            crumb(0x0210_0000);
            let mut apdu = next_apdu(
                store,
                dispatcher,
                &mut front,
                #[cfg(feature = "serial-cli")]
                &mut serial,
            );
            crumb(0x0211_0000 | u32::from(apdu.get(1).copied().unwrap_or(0)));
            // Authentication ends with the session it was made in, and a
            // command belongs to the session it was *sent* in.
            let tag = crate::APDU_EPOCH.load(SeqCst);
            if tag != session {
                dispatcher.clear_session();
                session = tag;
                dispatcher.note_session(session);
                publish(&dispatcher.display_snapshot());
            }
            if apdu.is_empty() {
                // The host is gone: start over from the store.
                crumb(0x0214_0000);
                dispatcher.reset_in_place();
                dispatcher.load_keys_from_store(store);
                publish(&dispatcher.display_snapshot());
                drop(apdu);
                fill_response(|_| {});
                answer();
                continue;
            }
            if crate::SESSION_EPOCH.load(SeqCst) != tag {
                // Its session ended while it waited: never run it.
                drop(apdu);
                fill_response(|out| {
                    let _ = out.extend_from_slice(&[0x6F, 0x00]);
                });
                answer();
                continue;
            }
            if panel::armed() {
                // "Conditions of use not satisfied": a wipe is being set off.
                drop(apdu);
                fill_response(|out| {
                    let _ = out.extend_from_slice(&[0x69, 0x85]);
                });
                answer();
                continue;
            }
            crumb(0x0215_0000);
            #[cfg(feature = "serial-cli")]
            let (did, presses) = (
                crate::cli::Did::of(dispatcher.display_applet(), &apdu),
                crate::presence::APPROVALS.load(SeqCst),
            );
            let mut sw = 0;
            fill_response(|out| {
                pin_pad::serve(&mut Person, dispatcher, &mut Store(store), &mut apdu, out);
                if let Some(end) = out.last_chunk() {
                    sw = u16::from_be_bytes(*end);
                }
            });
            crumb(0x0216_0000);
            // The command may carry PINs or keys: dropping it wipes it.
            drop(apdu);
            let now = crate::SESSION_EPOCH.load(SeqCst);
            if now != session {
                dispatcher.clear_session();
                session = now;
                dispatcher.note_session(session);
            }
            publish(&dispatcher.display_snapshot());
            answer();
            if reload(store, dispatcher) {
                #[cfg(feature = "serial-cli")]
                serial.cli.store_changed();
            }
            #[cfg(feature = "serial-cli")]
            {
                serial.host_at = Instant::now();
                let pressed = crate::presence::APPROVALS.load(SeqCst) != presses;
                if let Some(did) = did {
                    serial.with(store, dispatcher, |cli, env| {
                        cli.host_did(env, did, pressed, sw)
                    });
                }
            }
            let _ = sw;
        }
    }
}

// ─── Interrupt executor: watchdog and USB ────────────────────────────────────

/// Feeds the hardware watchdog while commands make progress.
pub async fn feeder() -> ! {
    use watchdog::{Core1Activity, Core1Health, Core1Monitor};
    let mut monitor = Core1Monitor::new(Instant::now().as_millis(), Core1Activity::sample());
    loop {
        crumb(0x0150_0000);
        if crate::update_mode::requested() {
            Timer::after_millis(300).await; // for the answer
            crate::update_mode::enter();
        }
        let health = monitor.observe(Instant::now().as_millis(), Core1Activity::sample());
        if watchdog::should_feed(health, watchdog::reset_pending()) {
            watchdog::feed();
        } else if health == Core1Health::Stalled && !watchdog::reset_pending() {
            defmt::error!("watchdog: stuck on a request for 30 s, reset follows");
            watchdog::starve(ResetCause::FeederCore1Stall);
        }
        Timer::after_millis(watchdog::FEED_INTERVAL_MS).await;
    }
}

/// Hand a command (empty: "the host is gone") to thread mode.
pub async fn post_apdu(apdu: &[u8]) {
    watchdog::note_core1_request();
    RESP_READY.reset();
    while APDU_BOX.is_full() {
        Timer::after_micros(50).await;
    }
    let _ = APDU_BOX.try_fill(|b| {
        let _ = b.extend_from_slice(apdu);
    });
    cortex_m::asm::sev();
}

/// The response to [`post_apdu`].
pub async fn response() -> Response {
    RESP_READY.wait().await;
    watchdog::note_core1_response();
    RESP_BOX.try_take().expect("no response")
}

/// The response, with a time extension for the host every 1.5 s.  `None`:
/// the command is stuck.
async fn response_in_time<'d, D: embassy_usb::driver::Driver<'d>>(
    ccid: &mut CcidTransport<'d, D>,
) -> Option<Response> {
    use watchdog::{Core1Activity, Core1Health, Core1Monitor};
    const EXTENSION: Duration = Duration::from_millis(1500);
    let mut deadline = Instant::now() + EXTENSION;
    let mut monitor = Core1Monitor::new(Instant::now().as_millis(), Core1Activity::sample());
    loop {
        match embassy_time::with_deadline(deadline, response()).await {
            Ok(r) => return Some(r),
            Err(_) => {
                deadline = Instant::now() + EXTENSION;
                let health = monitor.observe(Instant::now().as_millis(), Core1Activity::sample());
                if health == Core1Health::Stalled {
                    return None;
                }
                if let Err(CcidError::UsbDisconnected) = ccid.send_time_extension().await {
                    return Some(response().await);
                }
            }
        }
    }
}

/// The host is gone: have the applets start over.
async fn drop_session() {
    post_apdu(&[]).await;
    drop(response().await);
}

async fn serve_host<'d, D: embassy_usb::driver::Driver<'d>>(
    ccid: &mut CcidTransport<'d, D>,
    log: &mut embassy_usb::class::cdc_acm::Sender<'d, D>,
    apdu: &mut heapless::Vec<u8, 4096>,
) {
    use super::{chip, Light};
    loop {
        match ccid.recv_apdu_into(apdu).await {
            Ok(()) => {
                let epoch = ccid.apdu_epoch();
                crate::APDU_EPOCH.store(epoch, SeqCst);
                chip().light(Light::Green, false);
                post_apdu(apdu).await;
                zeroize::Zeroize::zeroize(apdu.as_mut_slice());
                let Some(resp) = response_in_time(ccid).await else {
                    watchdog::starve(ResetCause::Core1Stall);
                    let _ = ccid.send_response(&[0x6F, 0x00]).await;
                    Timer::after_millis(50).await;
                    watchdog::reset_now(ResetCause::Core1Stall)
                };
                // Never into a session other than its own.
                let sent = if crate::SESSION_EPOCH.load(SeqCst) == epoch {
                    ccid.send_response(&resp).await
                } else {
                    Ok(())
                };
                drop(resp); // wipes it
                chip().light(Light::Green, true);
                if let Err(CcidError::UsbDisconnected) = sent {
                    return drop_session().await;
                }
                for _ in 0..16 {
                    if !crate::transport::cdc_serial::drain_one(log).await {
                        break;
                    }
                }
            }
            Err(CcidError::UsbDisconnected) => return drop_session().await,
            Err(_) => {}
        }
    }
}

struct Session;

impl embassy_usb::Handler for Session {
    fn reset(&mut self) {
        crate::bump_session_epoch();
        note_configured(false);
    }
    fn configured(&mut self, configured: bool) {
        if !configured {
            crate::bump_session_epoch();
        }
        note_configured(configured);
    }
}

fn note_configured(configured: bool) {
    crate::display_snapshot::USB_CONFIGURED.store(configured, SeqCst);
    crate::display::task::kick();
}

/// USB Vendor ID (pid.codes shared test VID).
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x27C0;

/// The smart-card reader and the log port, over `driver`.
pub async fn usb<D: embassy_usb::driver::Driver<'static>>(driver: D) {
    use crate::transport::cdc_serial::{CdcAcmClass, CdcAcmState};
    struct Buffers {
        config: [u8; 512],
        bos: [u8; 256],
        msos: [u8; 256],
        control: [u8; 64],
        serial: [u8; 16],
        cdc: CdcAcmState<'static>,
        session: Session,
    }
    // Not in this function's state, which passes over the stack while it starts.
    static APDU: static_cell::ConstStaticCell<heapless::Vec<u8, 4096>> =
        static_cell::ConstStaticCell::new(heapless::Vec::new());
    let apdu = APDU.take();
    static BUFFERS: StaticCell<Buffers> = StaticCell::new();
    let b = BUFFERS.init_with(|| Buffers {
        config: [0; 512],
        bos: [0; 256],
        msos: [0; 256],
        control: [0; 64],
        serial: [0; 16],
        cdc: CdcAcmState::new(),
        session: Session,
    });
    let mut config = embassy_usb::Config::new(USB_VID, USB_PID);
    config.manufacturer = Some("pico2hsm");
    config.product = Some("pico2hsm SC-HSM");
    config.serial_number = Some(crate::security::device::serial(&mut b.serial));
    config.max_power = 100;
    let mut builder = embassy_usb::Builder::new(
        driver,
        config,
        &mut b.config,
        &mut b.bos,
        &mut b.msos,
        &mut b.control,
    );
    builder.handler(&mut b.session);
    let mut ccid = CcidTransport::new(&mut builder);
    let (mut log, _) = CdcAcmClass::new(
        &mut builder,
        &mut b.cdc,
        crate::transport::ccid::BULK_MAX_PACKET_SIZE,
    )
    .split();
    let mut device = builder.build();
    let host = async {
        loop {
            ccid.wait_connected().await;
            serve_host(&mut ccid, &mut log, apdu).await;
        }
    };
    embassy_futures::join::join(device.run(), host).await;
}
