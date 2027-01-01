//! Where the keys are on a chip with room for them: in its own flash, with
//! a copy on each of the two memory chips (`storage::mirror`).

use super::{panel, zeroise, ChipWires, PageFlash, Parts, Wires};
use crate::port::flash::Region;
use crate::storage::keystore_v2::{FlashKeyStoreV2, StoreStatus};
use crate::storage::mirror::{M95p, Mirrored};
use crate::storage::retry_counter::CounterLog;
use crate::storage::twin_log::TwinLog;
use crate::storage::KeyStore as _;
use pico2hsm_core::error::StorageError;
use zeroize::Zeroizing;

pub type BoardStoreChip = Mirrored<Region, Region, M95p<Wires>, M95p<Wires>>;
pub type BoardCounterLog = CounterLog<TwinLog<Region, Region>>;
pub type BoardKeyStore = FlashKeyStoreV2<BoardStoreChip, Region, BoardCounterLog>;
#[cfg(feature = "rsa")]
pub type BoardPoolRegion = crate::storage::rsa_pool::PoolRegion<Region>;

pub(super) struct Memories {
    a: M95p<Wires>,
    b: M95p<Wires>,
    bulk: Option<&'static mut (dyn zeroise::Bulk + Send)>,
}

/// The board's wires, sorted: memories, secure chip, hardware key.
pub(super) fn memories(parts: Parts) -> (Memories, ChipWires, Option<Zeroizing<[u8; 32]>>) {
    let m = Memories {
        a: M95p(parts.chip_a),
        b: M95p(parts.chip_b),
        bulk: parts.bulk,
    };
    (m, parts.secure_chip, parts.hardware_key)
}

pub(super) fn open_store(
    flash: &'static dyn PageFlash,
    Memories { a, b, .. }: Memories,
    key: Option<Zeroizing<[u8; 32]>>,
) -> (BoardKeyStore, Result<(), StorageError>) {
    use crate::storage::flash_layout as fl;
    let region =
        |offset: u32, size: u32| Region::new(flash, offset / fl::SECTOR, size / fl::SECTOR);
    let main = region(
        fl::QMI_KEYSTORE_OFFSET,
        fl::QMI_KEYSTORE_END - fl::QMI_KEYSTORE_OFFSET,
    );
    let tags = region(fl::LEGACY_COUNTER_OFFSET, fl::LEGACY_COUNTER_SIZE);
    let Ok(mut mirrored) = Mirrored::open(main, tags, fl::LEGACY_COUNTER_SECTORS, a, b) else {
        defmt::panic!("storage: the tag log cannot be written");
    };
    use crate::storage::store_v2::StoreFlash as _;
    mirrored.lock_copies(panel::switches().is_some_and(|s| s.backup_lock));
    if mirrored.scrub_step(0, u32::MAX).is_err() {
        defmt::error!("storage: the check of the copies failed");
    }
    let mut ks = BoardKeyStore::new(mirrored, key);
    let half = fl::RETRY_COUNTER_SIZE / 2;
    let twin = TwinLog::open(
        region(fl::RETRY_COUNTER_OFFSET, half),
        region(fl::RETRY_COUNTER_OFFSET + half, half),
        half / fl::SECTOR,
    );
    ks.note_log_repairs(twin.repaired());
    ks.attach_retry_counters(CounterLog::open(twin, half / fl::SECTOR));
    if ks
        .attach_binding(
            region(fl::BINDING_OFFSET, fl::BINDING_SIZE),
            fl::BINDING_SECTORS,
        )
        .is_err()
    {
        defmt::error!("storage: binding block unreadable");
    }
    let r = ks.init();
    match ks.status() {
        StoreStatus::Up => defmt::info!("storage: mounted"),
        s => defmt::error!("storage: refused: {}", defmt::Debug2Format(&s)),
    }
    #[cfg(feature = "rsa")]
    ks.attach_rsa_pool(crate::storage::rsa_pool::PoolRegion::open(region(
        fl::RSA_POOL_OFFSET,
        fl::RSA_POOL_SIZE,
    )));
    (ks, r)
}

/// The backups hold what this processor could still read, so a wipe needs
/// them open to writing.
pub(super) const LOCK_STOPS_WIPE: bool = true;

pub(super) fn wipe(
    job: zeroise::Job,
    flash: &dyn PageFlash,
    m: &mut Memories,
    secure_chip: &mut dyn FnMut() -> bool,
    each: &mut dyn FnMut(&crate::port::screen::Lines),
) -> zeroise::Report {
    let bulk = m.bulk.as_mut();
    zeroise::wipe(
        job,
        &mut zeroise::Targets {
            flash,
            a: &mut m.a,
            b: &mut m.b,
            secure_chip,
            bulk: bulk.map(|b| &mut **b as &mut dyn zeroise::Bulk),
        },
        each,
    )
}

/// The backup lock has been turned.
pub(super) fn lock(store: &mut BoardKeyStore, on: bool) {
    store.lock_copies(on);
    if !on && super::Store(store).scrub().is_err() {
        defmt::error!("storage: the check of the copies failed");
    }
}
