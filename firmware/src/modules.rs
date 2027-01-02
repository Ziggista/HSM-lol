//! The optional parts of this firmware, and which of them this build has.
//!
//! `firmware/modules.toml` describes the same modules for people and tools
//! (names, sizes, what goes with what); `tools/modules.py check` compares the
//! two.  EXTRAS 6B ([`report`]) tells the host, so that it can warn before an
//! update that would leave keys out of reach.

use heapless::Vec;
use pico2hsm_core::key::{AppletId, KeyId};

use crate::domain::records::{threshold_share, THRESHOLD_SLOTS};
use crate::protocol::sc_hsm::ScHsmState;
use crate::security::key_management::AlgorithmId;
use crate::storage::KeyStore;

/// Version of the [`report`]'s form.
pub const REPORT_VERSION: u8 = 1;
/// The module is in this build.
pub const INSTALLED: u8 = 1;
/// The store holds keys or files that only this module can use.  They stay
/// when the module is left out, and work again once it is back.
pub const HAS_DATA: u8 = 2;

/// One module.  `code` is its number in the report: never reuse one.
pub struct Module {
    pub code: u8,
    pub feature: &'static str,
    pub installed: bool,
}

macro_rules! modules {
    ($($code:literal $feature:literal)*) => {
        &[$(Module { code: $code, feature: $feature, installed: cfg!(feature = $feature) }),*]
    };
}

/// Every module there is, in this build or not.
#[rustfmt::skip]
pub const MODULES: &[Module] = modules! {
    0x01 "mldsa"
    0x02 "rsa"
    0x03 "applet-piv"
    0x04 "applet-openpgp"
    0x05 "applet-openpgp-curve25519"
    0x06 "threshold"
    0x07 "w72"
    0x10 "approved-mode"
    0x11 "deprecated-algorithms"
};

/// Whether the store holds something of the module `feature`.
fn has_data(feature: &str, state: &ScHsmState, store: &mut dyn KeyStore) -> bool {
    use pico2hsm_core::key::KeyType;
    // The owner's keys, not the board's own (0xFC and up): INITIALIZE of an
    // older firmware made a P-256 one.
    let holds = |ty: &[KeyType]| {
        state
            .key_index
            .iter()
            .filter(|m| m.key_id as u8 <= 0xFB)
            .any(|m| ty.iter().any(|t| *t as u8 == m.key_type))
    };
    // Every PIV key slot, then the three of OpenPGP.
    let mut card_key = |old: fn(AlgorithmId) -> bool| {
        (0x82..=0x95)
            .chain([0x9A, 0x9C, 0x9D, 0x9E])
            .map(KeyId::piv)
            .chain((0x90..=0x92).map(KeyId::openpgp))
            .any(|k| matches!(store.fetch_key(k), Ok(Some(k)) if old(k.algorithm)))
    };
    match feature {
        "mldsa" => state
            .key_index
            .iter()
            .any(|m| KeyType::is_post_quantum(m.key_type)),
        "rsa" => holds(&[
            KeyType::RsaPrivate2048,
            KeyType::RsaPrivate3072,
            KeyType::RsaPrivate4096,
        ]),
        "threshold" => (0..THRESHOLD_SLOTS)
            .any(|slot| matches!(store.fetch_key(threshold_share(slot)), Ok(Some(_)))),
        "applet-piv" => store.holds_any(AppletId::Piv),
        "applet-openpgp" => store.holds_any(AppletId::OpenPgp),
        // Only OpenPGP has these.
        "applet-openpgp-curve25519" => {
            card_key(|a| matches!(a, AlgorithmId::Ed25519 | AlgorithmId::X25519))
        }
        "deprecated-algorithms" => {
            holds(&[
                KeyType::EcPrivateP256,
                KeyType::EcPrivateK256,
                KeyType::EcPrivateBrainpoolP256,
                KeyType::EcPrivateBrainpoolP384,
                KeyType::EcPrivateBrainpoolP512,
                KeyType::Bip32Master,
            ]) || card_key(|a| {
                use AlgorithmId::*;
                matches!(a, EcdsaP256 | EcdhP256 | EcdsaK256 | Ed25519 | X25519)
            })
        }
        _ => false,
    }
}

/// The answer to EXTRAS 6B: the version of this form, then a pair of code
/// and flags for each module.
#[inline(never)] // the fetched key stays off the caller's frame
pub fn report(state: &ScHsmState, store: &mut dyn KeyStore) -> Vec<u8, 64> {
    const { assert!(1 + 2 * MODULES.len() <= 64) };
    let mut out = Vec::new();
    let _ = out.push(REPORT_VERSION);
    for m in MODULES {
        let mut flags = if m.installed { INSTALLED } else { 0 };
        if has_data(m.feature, state, store) {
            flags |= HAS_DATA;
        }
        let _ = out.extend_from_slice(&[m.code, flags]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::policy_tests::BlobStore;
    use crate::security::key_management::{KeyObject, KeyType as KmType};

    fn flags(r: &[u8], code: u8) -> u8 {
        r[1..].chunks(2).find(|c| c[0] == code).unwrap()[1]
    }

    #[test]
    fn codes_are_unique_and_the_report_says_what_is_built_in() {
        for (i, m) in MODULES.iter().enumerate() {
            assert!(MODULES[i + 1..].iter().all(|n| n.code != m.code));
        }
        let mut store = BlobStore::new();
        let r = report(&ScHsmState::new(), &mut store);
        assert_eq!((r[0], r.len()), (REPORT_VERSION, 1 + 2 * MODULES.len()));
        assert_eq!(flags(&r, 0x02), cfg!(feature = "rsa") as u8);
        assert_eq!(flags(&r, 0x03), cfg!(feature = "applet-piv") as u8);
        assert_eq!(flags(&r, 0x04), cfg!(feature = "applet-openpgp") as u8);
    }

    /// Whatever this build leaves out: a start with such keys in the store
    /// neither trips over them nor removes them, and the report names them.
    #[test]
    fn keys_of_a_missing_module_stay_and_are_reported() {
        let mut store = BlobStore::new();
        let put = |store: &mut BlobStore, ty, kid: KeyId, owner, alg, len: usize| {
            let mut k = KeyObject::new(ty, kid.0, owner, alg);
            k.private_key.resize(len, 7).unwrap();
            if ty == KmType::Rsa {
                k.public_key.extend_from_slice(&[1, 0]).unwrap();
                k.public_key.resize(2 + 256 + 3, 0xC3).unwrap();
            }
            store.save_key(&k).unwrap();
        };
        // The board's own identity key is nobody's to lose.
        let own = KeyId::sc_hsm(0, 0xFE);
        let ec = AlgorithmId::EcdsaP256;
        put(&mut store, KmType::Ec, own, AppletId::ScHsm, ec, 32);
        let mut slot = core::mem::MaybeUninit::uninit();
        let d = crate::apdu::dispatcher::Dispatcher::init_in_place(&mut slot);
        d.load_keys_from_store(&mut store);
        assert!(!d.sc_hsm.state.key_index.is_empty());
        let r = report(&d.sc_hsm.state, &mut store);
        assert_eq!(flags(&r, 0x11) & HAS_DATA, 0);

        let rsa = KeyId::sc_hsm(0, 5);
        put(
            &mut store,
            KmType::Rsa,
            rsa,
            AppletId::ScHsm,
            AlgorithmId::RsaDecrypt,
            1192,
        );
        let piv = KeyId::piv(0x9A);
        put(
            &mut store,
            KmType::Ec,
            piv,
            AppletId::Piv,
            AlgorithmId::EcdsaP256,
            32,
        );
        let pgp = KeyId::openpgp(0x90);
        put(
            &mut store,
            KmType::Ec,
            pgp,
            AppletId::OpenPgp,
            AlgorithmId::Ed25519,
            32,
        );

        let mut slot = core::mem::MaybeUninit::uninit();
        let d = crate::apdu::dispatcher::Dispatcher::init_in_place(&mut slot);
        for _ in 0..2 {
            d.load_keys_from_store(&mut store);
            let r = report(&d.sc_hsm.state, &mut store);
            for code in [2, 3, 4, 5, 0x11] {
                assert_eq!(flags(&r, code) & HAS_DATA, HAS_DATA, "module {code}");
            }
            assert_eq!(flags(&r, 1) & HAS_DATA, 0);
            d.reset_in_place();
        }
        for k in [rsa, piv, pgp] {
            assert!(store.fetch_key(k).unwrap().is_some());
        }
    }
}
