//! WALLET (INS `5A`, feature `wallet`): Bitcoin multisig keys and signing.
//!
//! Every command needs the user PIN.  "Screen" ones also need the pages on
//! the board's screen to be approved with its buttons.
//!
//! | P1 | P2 | Data | Screen | Response |
//! |----|----|------|--------|----------|
//! | `00` | key ref | - | yes | new key: as `01` |
//! | `01` | key ref | - | - | fingerprint (4), account key (78, `tpub` bytes) |
//! | `02` | key ref | network, M, N, N x (4 + 78 bytes) | yes | check code (16), proof (32) |
//! | `02` | key ref | the same, proof (32) | - | the same |
//! | `03` | `00` | number (4) | yes | the receiving address, as text |
//! | `04` | `00` | length (4) | - | start a PSBT |
//! | `04` | `01` | next piece | - | - |
//! | `05` | `00` | - | - | input whose earlier transaction is missing (1), or nothing |
//! | `05` | `01` | input (1) | - | start its earlier transaction |
//! | `05` | `02` | next piece | - | - |
//! | `05` | `03` | - | - | end: check it |
//! | `06` | `00` | - | yes | a signature for every input |
//!
//! Network: 0 testnet and signet, 1 regtest.  A signature is
//! `public key (33) | length (1) | DER signature and hash type`, in the
//! order of the inputs, ready for the PSBT's "partial signature" records.
//!
//! `02` with the proof from an earlier `02` opens the same wallet again
//! without a page.  What `06` signs is what its pages showed: the checks,
//! the pages and the signatures come from one reading of the same bytes, in
//! one command, and it signs a PSBT once.

use core::sync::atomic::Ordering::Relaxed;
use pico2hsm_core::{
    apdu::{
        ApduCommand, ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_FILE_NOT_FOUND,
        SW_INCORRECT_P1P2, SW_MEMORY_FAILURE, SW_SECURITY_STATUS, SW_WRONG_DATA,
    },
    key::{AppletId, KeyId, KeyType as CoreKeyType},
};
use pico2hsm_wallet::{Cosigner, Error, Network, Policy, Session, MAX_COSIGNERS};
use rand_core::RngCore;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::protocol::sc_hsm::{FwRng, KeyMeta, ScHsmState, RESERVED_KEY_REF_MIN};
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType as KmType};
use crate::security::key_policy::ALGO_WALLET;
use crate::storage::KeyStore;
use crate::wallet::{
    keys::{self, Account, ENTROPY_LEN},
    screen,
};

pub const INS_WALLET: u8 = 0x5A;
pub const P1_NEW_KEY: u8 = 0x00;
const P1_ACCOUNT: u8 = 0x01;
const P1_WALLET: u8 = 0x02;
const P1_ADDRESS: u8 = 0x03;
const P1_PSBT: u8 = 0x04;
const P1_EARLIER: u8 = 0x05;
const P1_SIGN: u8 = 0x06;

/// Session state: nothing in it is secret.
pub struct WalletState {
    session: Session,
    /// The key that is this device's part of the open wallet.
    key_ref: u8,
}

impl WalletState {
    pub const fn new() -> Self {
        Self {
            session: Session::new(),
            key_ref: 0,
        }
    }
    pub fn clear(&mut self) {
        self.session.clear();
        self.key_ref = 0;
    }
}

/// `64 10` to `64 20`: why the wallet or the transaction was refused, in the
/// order of [`Error`].
pub fn refused(e: Error) -> u16 {
    match e {
        Error::OutOfOrder => SW_CONDITIONS_NOT_SATISFIED,
        e => 0x6410 + e as u16,
    }
}

/// Long sums must not look like a hang to core 0.
fn tick() {
    crate::WATCHDOG_HEARTBEAT.fetch_add(1, Relaxed);
}

pub fn handle(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    if !state.pin_verified {
        return ApduResponse::err(SW_SECURITY_STATUS);
    }
    let r = match (cmd.p1, cmd.p2) {
        (P1_NEW_KEY, key_ref) => new_key(state, store, key_ref),
        (P1_ACCOUNT, key_ref) => {
            account(state, store, key_ref).map(|a| ApduResponse::ok(&a.public()))
        }
        (P1_WALLET, key_ref) => open(state, store, key_ref, cmd.data),
        (P1_ADDRESS, 0) => address(state, cmd.data),
        (P1_PSBT, 0) => number(cmd.data).and_then(|n| {
            done(
                state
                    .wallet
                    .session
                    .begin(usize::try_from(n).unwrap_or(usize::MAX)),
            )
        }),
        (P1_PSBT, 1) => done(state.wallet.session.push(cmd.data)),
        (P1_EARLIER, 0) => match state.wallet.session.missing(&tick) {
            Ok(Some(i)) => Ok(ApduResponse::ok(&[i as u8])),
            r => done(r.map(|_| ())),
        },
        (P1_EARLIER, 1) => match cmd.data {
            [i] => done(state.wallet.session.prev_begin(usize::from(*i))),
            _ => Err(SW_WRONG_DATA),
        },
        (P1_EARLIER, 2) => done(state.wallet.session.prev_push(cmd.data)),
        (P1_EARLIER, 3) => done(state.wallet.session.prev_end()),
        (P1_SIGN, 0) => sign(state, store),
        _ => Err(SW_INCORRECT_P1P2),
    };
    r.unwrap_or_else(ApduResponse::err)
}

fn done(r: Result<(), Error>) -> Result<ApduResponse, u16> {
    r.map(|()| ApduResponse::ok(&[])).map_err(refused)
}

fn number(data: &[u8]) -> Result<u32, u16> {
    data.try_into()
        .map(u32::from_be_bytes)
        .map_err(|_| SW_WRONG_DATA)
}

#[inline(never)]
fn new_key(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
) -> Result<ApduResponse, u16> {
    let id = KeyId::sc_hsm(0, key_ref);
    // Never over another key: there may be coins on it.
    if !(1..RESERVED_KEY_REF_MIN).contains(&key_ref)
        || state.key_index.iter().any(|m| m.key_id == id.0)
        || state.key_index.is_full()
    {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    }
    screen::confirm(1, &|_| screen::new_key(key_ref))?;

    let mut entropy = Zeroizing::new([0u8; ENTROPY_LEN]);
    FwRng.fill_bytes(&mut entropy[..]);
    let public = Account::new(&entropy)
        .map_err(|_| SW_CONDITIONS_NOT_SATISFIED)?
        .public();
    {
        let mut obj = KeyObject::new(
            KmType::Wallet,
            id.0,
            AppletId::ScHsm,
            AlgorithmId::Bip32Wallet,
        );
        obj.private_key
            .extend_from_slice(&entropy[..])
            .map_err(|_| SW_MEMORY_FAILURE)?;
        store.save_key(&obj).map_err(|_| SW_MEMORY_FAILURE)?;
    }
    let _ = state.key_index.push(KeyMeta {
        key_id: id.0,
        key_type: CoreKeyType::Bip32Wallet as u8,
        algo: ALGO_WALLET,
        key_flags: 0,
    });
    Ok(ApduResponse::ok(&public))
}

fn entropy(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
) -> Result<Zeroizing<[u8; ENTROPY_LEN]>, u16> {
    let id = KeyId::sc_hsm(0, key_ref);
    if !state.key_index.iter().any(|m| m.key_id == id.0) {
        return Err(SW_FILE_NOT_FOUND);
    }
    let Ok(Some(obj)) = store.fetch_key(id) else {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    };
    if obj.key_type != KmType::Wallet || obj.private_key.len() != ENTROPY_LEN {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut out = Zeroizing::new([0; ENTROPY_LEN]);
    out.copy_from_slice(&obj.private_key);
    Ok(out)
}

fn account(state: &ScHsmState, store: &mut dyn KeyStore, key_ref: u8) -> Result<Account, u16> {
    let entropy = entropy(state, store, key_ref)?;
    Account::new(&entropy).map_err(|_| SW_CONDITIONS_NOT_SATISFIED)
}

/// Register a wallet, or open a registered one.
#[inline(never)]
fn open(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    data: &[u8],
) -> Result<ApduResponse, u16> {
    const ONE: usize = 4 + 78;
    const PROOF: usize = 32;
    state.wallet.clear();
    let &[network, m, n, ref rest @ ..] = data else {
        return Err(SW_WRONG_DATA);
    };
    let network = match network {
        0 => Network::Test,
        1 => Network::Regtest,
        _ => return Err(SW_WRONG_DATA),
    };
    let (signers, proof) = rest
        .split_at_checked(usize::from(n) * ONE)
        .ok_or(SW_WRONG_DATA)?;
    if !matches!(proof.len(), 0 | PROOF) {
        return Err(SW_WRONG_DATA);
    }
    let mut all: heapless::Vec<Cosigner, MAX_COSIGNERS> = heapless::Vec::new();
    for s in signers.chunks_exact(ONE) {
        let (master, xpub) = s.split_at(4);
        let (Ok(master), Ok(xpub)) = (master.try_into(), xpub.try_into()) else {
            return Err(SW_WRONG_DATA);
        };
        let one = Cosigner::from_xpub(master, xpub).map_err(refused)?;
        all.push(one).map_err(|_| refused(Error::Threshold))?;
    }

    let entropy = entropy(state, store, key_ref)?;
    let own = Account::new(&entropy).map_err(|_| SW_CONDITIONS_NOT_SATISFIED)?;
    tick();
    let wallet = Policy::new(network, m, &all, &own.cosigner).map_err(refused)?;
    let want = keys::registration(&entropy, &wallet.digest());
    if proof.is_empty() {
        screen::confirm_wallet(&wallet)?;
    } else if !bool::from(proof.ct_eq(&want)) {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut resp = ApduResponse::ok(&wallet.code());
    let _ = resp.data.extend_from_slice(&want);
    state.wallet.session.set_wallet(wallet);
    state.wallet.key_ref = key_ref;
    Ok(resp)
}

fn address(state: &ScHsmState, data: &[u8]) -> Result<ApduResponse, u16> {
    let index = number(data)?;
    let wallet = state
        .wallet
        .session
        .wallet()
        .ok_or(SW_CONDITIONS_NOT_SATISFIED)?;
    let address = wallet.receive_address(index).map_err(refused)?;
    screen::confirm(1, &|_| screen::receive(index, address.as_str()))?;
    Ok(ApduResponse::ok(address.as_str().as_bytes()))
}

#[inline(never)]
fn sign(state: &mut ScHsmState, store: &mut dyn KeyStore) -> Result<ApduResponse, u16> {
    let mut resp = ApduResponse::ok(&[]);
    {
        let state = &*state;
        let session = &state.wallet.session;
        let wallet = session.wallet().ok_or(SW_CONDITIONS_NOT_SATISFIED)?;
        let tx = session.check(&tick).map_err(refused)?;
        screen::confirm_sign(wallet, &tx)?;
        let account = account(state, store, state.wallet.key_ref)?;
        for i in 0..tx.inputs() {
            tick();
            let input = tx.sign_input(i).map_err(refused)?;
            let sig = account
                .sign(&input)
                .map_err(|_| SW_CONDITIONS_NOT_SATISFIED)?;
            let one = [&input.key[..], &[sig.len() as u8], &sig];
            if one.iter().any(|p| resp.data.extend_from_slice(p).is_err()) {
                return Err(SW_CONDITIONS_NOT_SATISFIED);
            }
        }
    }
    state.wallet.session.drop_psbt();
    Ok(resp)
}
