//! Where the keys are on family 6: on the 64 MB flash and the two backup
//! chips, none of them trusted, with the secure chip to vouch for the
//! newest state (`storage::vouched`).  The firmware is there too.

use super::{panel, zeroise, ChipWires, PageFlash, Parts, Wires};
use crate::port::nor::{Nor, NorPort};
use crate::port::outside::{self, share, FirmwareCheck, Lock, Shared};
use crate::port::{chip, Light};
use crate::secure_chip::vault;
use crate::storage::keystore_v2::{random, StoreStatus};
use crate::storage::mirror::{Health, M95p32};
use crate::storage::vouched::{Area, Medium, Vault};
use crate::storage::vouched_store::{root_key, Attempts, VouchedStore};
use core::cell::RefCell;
use embassy_sync::blocking_mutex::{raw::ThreadModeRawMutex, Mutex};
use embassy_time::{Duration, Instant};
use pico2hsm_core::error::StorageError;
use pico2hsm_u5boot::image::{Header, Key, HEADER};
use pico2hsm_u5boot::outside::{parse, Outcome, Slot};
use static_cell::StaticCell;
use zeroize::Zeroizing;

pub type BoardStoreChip = Area;
pub type BoardCounterLog = Attempts;
pub type BoardKeyStore = VouchedStore;
#[cfg(feature = "rsa")]
pub type BoardPoolRegion = crate::storage::rsa_pool::PoolRegion<Area>;

/// The 64 MB flash's wires.
pub struct FlashWires(pub &'static mut (dyn NorPort + Send));

impl NorPort for FlashWires {
    fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
        self.0.send(op, at, data)
    }
    fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
        self.0.answer(op, buf)
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        self.0.read(at, buf)
    }
    fn delay_us(&mut self, us: u32) {
        self.0.delay_us(us);
    }
    fn now_us(&mut self) -> u32 {
        self.0.now_us()
    }
}

type Flash = Shared<Nor<FlashWires>>;
type Backup = Shared<M95p32<Wires>>;

#[derive(Clone, Copy)]
pub(super) struct Memories {
    flash: Flash,
    a: Backup,
    b: Backup,
    keys: &'static [Key],
}

type ThreadCell<T> = Mutex<ThreadModeRawMutex, RefCell<T>>;

/// For the daily check, and for a new firmware that comes in over USB.
static MEMORIES: ThreadCell<Option<Memories>> = Mutex::new(RefCell::new(None));

/// The board's wires, sorted: memories, secure chip, hardware key.
pub(super) fn memories(parts: Parts) -> (Memories, ChipWires, Option<Zeroizing<[u8; 32]>>) {
    static FLASH: StaticCell<Lock<Nor<FlashWires>>> = StaticCell::new();
    static A: StaticCell<Lock<M95p32<Wires>>> = StaticCell::new();
    static B: StaticCell<Lock<M95p32<Wires>>> = StaticCell::new();
    let m = Memories {
        flash: Shared(FLASH.init(share(Nor::new(parts.big)))),
        a: Shared(A.init(share(M95p32::new(parts.chip_a)))),
        b: Shared(B.init(share(M95p32::new(parts.chip_b)))),
        keys: parts.boot_keys,
    };
    MEMORIES.lock(|c| *c.borrow_mut() = Some(m));
    (m, parts.secure_chip, parts.hardware_key)
}

/// The flash, for `port::update` (the board's `Chip::staging`).
pub fn staging() -> Option<&'static dyn PageFlash> {
    static SLOT: StaticCell<Flash> = StaticCell::new();
    static READY: ThreadCell<Option<&'static Flash>> = Mutex::new(RefCell::new(None));
    let m = MEMORIES.lock(|c| *c.borrow())?;
    READY.lock(|r| {
        let f: &'static Flash = r.borrow_mut().get_or_insert_with(|| SLOT.init(m.flash));
        Some(f as &'static dyn PageFlash)
    })
}

/// Against timed glitches: up to about 0.2 ms.
fn pause() {
    let mut b = [0u8; 2];
    let _ = chip().noise(&mut b);
    cortex_m::asm::delay(u32::from(u16::from_le_bytes(b)) + 16);
}

/// Put a waiting firmware in place.  Restarts if that is another one.
fn install(m: &mut Memories, locked: bool) {
    let Memories { flash, a, b, keys } = m;
    match outside::install((flash, a, b), chip().image(), keys, locked, &mut pause) {
        Outcome::Nothing => {}
        Outcome::Done(took) => {
            defmt::info!("update: installed on flash, A, B: {}", took);
            chip().reset();
        }
        Outcome::Finished(took) => defmt::info!("update: finished on flash, A, B: {}", took),
        Outcome::Locked => defmt::warn!("update: waits for the backup lock to go off"),
        Outcome::Refused => defmt::error!("update: refused, it may not run here"),
        Outcome::Failed => defmt::error!("update: no backup took it, nothing was changed"),
    }
}

fn running() -> Option<Header> {
    parse(chip().image().first_chunk::<HEADER>()?)
}

pub(super) fn open_store(
    _: &'static dyn PageFlash,
    mut m: Memories,
    key: Option<Zeroizing<[u8; 32]>>,
) -> (BoardKeyStore, Result<(), StorageError>) {
    let locked = panel::switches().is_some_and(|s| s.backup_lock);
    // The link to the secure chip needs random numbers.
    if crate::crypto::rng::reseed().is_err() {
        defmt::error!("storage: no random numbers");
    }
    chip().light(Light::Green, true);
    install(&mut m, locked);

    // Only now, with the new firmware in place: from here on the secure
    // chip takes no older one.  One that is too old gets no store key.
    let mine = running().map_or(0, |h| h.security_version());
    let allowed = key.is_some() && vault::check_version(mine).is_ok();
    if key.is_some() && !allowed {
        defmt::error!("storage: the secure chip doesn't answer, or knows a newer firmware");
    }
    let chip_key = key.filter(|_| allowed);

    static FLASH: StaticCell<Flash> = StaticCell::new();
    static A: StaticCell<Backup> = StaticCell::new();
    static B: StaticCell<Backup> = StaticCell::new();
    static WITNESS: StaticCell<Vault> = StaticCell::new();
    static MEDIUM: StaticCell<RefCell<Medium<'static>>> = StaticCell::new();
    // Without random numbers or a key there is nothing to open; the medium
    // is then opened with keys that fit nothing, and the store stays shut.
    let (new_key, random_ok) = match random() {
        Ok(k) => (Zeroizing::new(k), true),
        Err(_) => (Zeroizing::new([0; 32]), false),
    };
    let chip_key = chip_key.filter(|_| random_ok);
    let medium = MEDIUM.init(RefCell::new(match &chip_key {
        Some(k) => Medium::open(
            [FLASH.init(m.flash), A.init(m.a), B.init(m.b)],
            WITNESS.init(Vault),
            root_key(k),
            new_key,
            locked,
        ),
        None => Medium::closed(
            [FLASH.init(m.flash), A.init(m.a), B.init(m.b)],
            WITNESS.init(Vault),
        ),
    }));
    let ks = VouchedStore::open(medium, chip_key);
    let r = match ks.status() {
        StoreStatus::Up => {
            defmt::info!("storage: mounted");
            if vault::forget_old_key().is_err() {
                defmt::warn!("storage: the secure chip still keeps the last store key");
            }
            Ok(())
        }
        s => {
            defmt::error!("storage: refused: {}", defmt::Debug2Format(&s));
            Err(StorageError::NotFormatted)
        }
    };
    (ks, r)
}

/// A wipe makes locked backups unreadable, so the lock doesn't stop it.
pub(super) const LOCK_STOPS_WIPE: bool = false;

pub(super) fn wipe(
    job: zeroise::Job,
    _: &dyn PageFlash,
    m: &mut Memories,
    secure_chip: &mut dyn FnMut() -> bool,
    each: &mut dyn FnMut(&crate::port::screen::Lines),
) -> zeroise::Report {
    let Memories { flash, a, b, .. } = m;
    zeroise::wipe_outside(
        job,
        [flash, a, b],
        secure_chip,
        &mut vault::store_key_gone,
        each,
    )
}

/// The backup lock has been turned.  Off: the backups are brought up to date.
pub(super) fn lock(store: &mut BoardKeyStore, on: bool) {
    store.lock_copies(on);
}

// ─── The daily check ─────────────────────────────────────────────────────────

/// Everything on all three memories is read once a day, a sector in each
/// look at the switches (ten a second), while no command waits.
struct Daily {
    job: Job,
    firmware: FirmwareCheck,
    next: Option<Instant>,
    recorded: Instant,
}

/// One after the other.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Store,
    Firmware,
    /// The health records.
    Record,
}

static DAILY: ThreadCell<Daily> = Mutex::new(RefCell::new(Daily {
    job: Job::Store,
    firmware: FirmwareCheck::NEW,
    next: None,
    recorded: Instant::MIN,
}));
/// From the end of one to the start of the next; the first begins at once.
const DAY: Duration = Duration::from_secs(24 * 3600);
/// News for the health records waits this long after the last ones, so that
/// a dying chip doesn't wear out the others.
const HOUR: Duration = Duration::from_secs(3600);

pub(super) fn daily_check(store: &mut BoardKeyStore, locked: bool) {
    let Some(mut m) = MEMORIES.lock(|c| *c.borrow()) else {
        return;
    };
    DAILY.lock(|c| {
        let mut d = c.borrow_mut();
        if d.job != Job::Record && d.next.is_some_and(|t| Instant::now() < t) {
            if d.recorded.elapsed() >= HOUR && store.record_due() {
                d.job = Job::Record;
            }
            return;
        }
        match d.job {
            Job::Store => {
                if store.check_step() {
                    d.job = Job::Firmware;
                }
            }
            Job::Firmware => {
                let mut slots: [&mut dyn Slot; 3] = [&mut m.flash, &mut m.a, &mut m.b];
                if d.firmware.step(&mut slots, chip().image(), locked) {
                    store.note_firmware(d.firmware.bad.map(|bad| !bad));
                    d.next = Some(Instant::now() + DAY);
                    d.job = Job::Record;
                }
            }
            Job::Record => {
                if store.record_step() {
                    d.recorded = Instant::now();
                    d.job = Job::Store;
                }
            }
        }
    });
}

/// A memory whose copy of the firmware can't be put right is at fault too.
pub(super) fn with_firmware(mut h: Health) -> Health {
    let [flash, a, b] = DAILY.lock(|d| d.borrow().firmware.bad);
    h.main_lost |= flash;
    h.chip_ok = [h.chip_ok[0] && !a, h.chip_ok[1] && !b];
    h
}
