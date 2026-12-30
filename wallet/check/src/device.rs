//! Several devices running the firmware's own code, commands in and
//! signatures out, sign transactions that Bitcoin Core's script checker
//! accepts.  Only the screen, the buttons and the flash are stand-ins.

use crate::{account, spend_is_valid, Wallet};
use bitcoin::bip32::{Fingerprint, Xpriv, Xpub};
use bitcoin::consensus::encode::serialize;
use bitcoin::{Network, Psbt, PublicKey};
use pico2hsm_core::error::HsmError;
use pico2hsm_core::key::{AppletId, KeyId};
use pico2hsm_firmware::protocol::sc_hsm::ScHsm;
use pico2hsm_firmware::security::key_management::KeyObject;
use pico2hsm_firmware::storage::{
    keystore::KeyStore,
    retry_counter::{MemCounters, RetryCounterBackend},
};
use pico2hsm_firmware::wallet::screen::{mock::user, Page};

pub const OK: u16 = 0x9000;
pub const NOT_APPROVED: u16 = 0x6600;
const NOT_NOW: u16 = 0x6985;

/// Keys encrypted as on flash.
#[derive(Default)]
pub struct Flash {
    blobs: Vec<(u32, Vec<u8>)>,
    counters: MemCounters,
}
const SMK: [u8; 32] = [0x5A; 32];

impl KeyStore for Flash {
    fn save_key(&mut self, obj: &KeyObject) -> Result<(), HsmError> {
        let blob = obj.encrypt(&SMK, &[7; 12]).unwrap().to_vec();
        self.blobs.retain(|b| b.0 != obj.key_id);
        self.blobs.push((obj.key_id, blob));
        Ok(())
    }
    fn fetch_key(&mut self, id: KeyId) -> Result<Option<KeyObject>, HsmError> {
        let found = self.blobs.iter().find(|b| b.0 == id.0);
        Ok(found.map(|b| KeyObject::decrypt(&b.1, id.0, &SMK).unwrap()))
    }
    fn erase_key(&mut self, id: KeyId) -> Result<(), HsmError> {
        self.blobs.retain(|b| b.0 != id.0);
        Ok(())
    }
    fn wipe_all(&mut self) -> Result<(), HsmError> {
        self.blobs.clear();
        Ok(())
    }
    fn wipe_by_owner(&mut self, _: AppletId) -> Result<(), HsmError> {
        self.wipe_all()
    }
    fn enumerate_keys(&self) -> heapless::Vec<KeyId, 64> {
        self.blobs.iter().map(|b| KeyId(b.0)).collect()
    }
    fn for_each_key(&self, f: &mut dyn FnMut(KeyId)) {
        self.blobs.iter().for_each(|b| f(KeyId(b.0)));
    }
    fn retry_counters(&mut self) -> Option<&mut dyn RetryCounterBackend> {
        Some(&mut self.counters)
    }
}

pub fn apdu(ins: u8, p1: u8, p2: u8, data: &[u8]) -> Vec<u8> {
    let mut a = vec![0x80, ins, p1, p2];
    if data.len() > 255 {
        a.push(0);
        a.extend((data.len() as u16).to_be_bytes());
    } else if !data.is_empty() {
        a.push(data.len() as u8);
    }
    a.extend(data);
    a
}

pub struct Hsm {
    pub hsm: Box<ScHsm>,
    pub flash: Flash,
}

impl Hsm {
    /// A device whose user PIN has been entered.
    pub fn new() -> Self {
        let mut hsm = Box::new(ScHsm::new());
        hsm.state.initialized = true;
        hsm.state.pin_verified = true;
        Self {
            hsm,
            flash: Flash::default(),
        }
    }
    pub fn send(&mut self, ins: u8, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        let a = apdu(ins, p1, p2, data);
        let mut r = self
            .hsm
            .process_apdu_with_store(&a, &mut self.flash)
            .to_vec();
        let sw = r.split_off(r.len() - 2);
        (u16::from_be_bytes([sw[0], sw[1]]), r)
    }
    pub fn wallet(&mut self, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        self.send(0x5A, p1, p2, data)
    }
    pub fn load(&mut self, psbt: &[u8], earlier: &[Vec<u8>]) -> u16 {
        load(psbt, earlier, |p1, p2, data| self.wallet(p1, p2, data))
    }
}

/// What the PC does up to the signing command.
pub fn load(
    psbt: &[u8],
    earlier: &[Vec<u8>],
    mut wallet: impl FnMut(u8, u8, &[u8]) -> (u16, Vec<u8>),
) -> u16 {
    let mut steps = vec![(4, 0, (psbt.len() as u32).to_be_bytes().to_vec())];
    steps.extend(psbt.chunks(2000).map(|c| (4, 1, c.to_vec())));
    for (p1, p2, data) in steps {
        let sw = wallet(p1, p2, &data).0;
        if sw != OK {
            return sw;
        }
    }
    loop {
        let (sw, i) = wallet(5, 0, &[]);
        let &[i] = &i[..] else { return sw };
        let mut steps = vec![(1, vec![i])];
        steps.extend(earlier[usize::from(i)].chunks(500).map(|c| (2, c.to_vec())));
        steps.push((3, vec![]));
        for (p2, data) in steps {
            let sw = wallet(5, p2, &data).0;
            if sw != OK {
                return sw;
            }
        }
    }
}

pub fn text(p: &Page) -> String {
    let lines = p.lines.iter().map(|l| l.as_str()).collect::<Vec<_>>();
    format!("{}\n{}", p.title.as_str(), lines.join("\n"))
}

/// `n` devices with a new key each, and the wallet the PC makes of them.
pub fn devices(m: usize, n: usize) -> (Vec<Hsm>, Wallet, Vec<u8>) {
    let mut all: Vec<_> = (0..n).map(|_| Hsm::new()).collect();
    let publics = all
        .iter_mut()
        .map(|d| {
            let ((sw, public), pages) = user(1, || d.wallet(0, 1, &[]));
            assert_eq!((sw, public.len(), pages.len()), (OK, 82, 1));
            assert_eq!(d.wallet(1, 1, &[]), (OK, public.clone()));
            public
        })
        .collect::<Vec<_>>();
    let (wal, description) = wallet_of(m, &publics);
    (all, wal, description)
}

/// The wallet and its description, from each device's answer.
pub fn wallet_of(m: usize, publics: &[Vec<u8>]) -> (Wallet, Vec<u8>) {
    let mut wal = Wallet::new(m, publics.len(), 1);
    wal.masters.clear();
    wal.prints = publics
        .iter()
        .map(|p| Fingerprint::from(<[u8; 4]>::try_from(&p[..4]).unwrap()))
        .collect();
    wal.accounts = publics
        .iter()
        .map(|p| Xpub::decode(&p[4..]).unwrap())
        .collect();
    let mut description = vec![1, m as u8, publics.len() as u8];
    description.extend(publics.concat());
    (wal, description)
}

/// Register the wallet; returns each device's proof.
fn register(all: &mut [Hsm], description: &[u8]) -> Vec<Vec<u8>> {
    let mut codes = Vec::new();
    let mut proofs = Vec::new();
    for d in all {
        let ((sw, r), pages) = user(2, || d.wallet(2, 1, description));
        assert_eq!((sw, r.len(), pages.len()), (OK, 48, 2));
        let hex: String = r[..16].iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(text(&pages[1]).replace([' ', '\n'], "")[15..47], hex);
        codes.push(hex);
        proofs.push(r[16..].to_vec());
    }
    assert!(codes.windows(2).all(|c| c[0] == c[1]));
    proofs
}

/// The PSBT without its earlier transactions, and those.
pub fn split(mut psbt: Psbt) -> (Vec<u8>, Vec<Vec<u8>>) {
    let earlier = psbt
        .inputs
        .iter_mut()
        .map(|i| serialize(&i.non_witness_utxo.take().unwrap()))
        .collect();
    (psbt.serialize(), earlier)
}

pub fn signatures(mut r: &[u8]) -> Vec<(PublicKey, Vec<u8>)> {
    let mut out = Vec::new();
    while !r.is_empty() {
        let end = 34 + usize::from(r[33]);
        out.push((
            PublicKey::from_slice(&r[..33]).unwrap(),
            r[34..end].to_vec(),
        ));
        r = &r[end..];
    }
    out
}

fn multisig(m: usize, n: usize) {
    let (mut all, wal, description) = devices(m, n);
    register(&mut all, &description);
    for inputs in [1, 2, 9, 32] {
        let psbt = wal.spend(inputs);
        let (raw, earlier) = split(psbt.clone());
        let mut signed = vec![Vec::new(); inputs as usize];
        // Not always the same devices.
        for k in 0..m {
            let d = &mut all[(inputs as usize + k) % n];
            assert_eq!(d.load(&raw, &earlier), OK);
            let ((sw, r), pages) = user(4, || d.wallet(6, 0, &[]));
            assert_eq!((sw, pages.len()), (OK, 4));
            assert!(text(&pages[1]).contains("0.00060000 tBTC\nbcrt 1q"));
            assert!(text(&pages[2]).contains("block 840000"));
            assert!(text(&pages[3]).contains("0.00061000 tBTC"));
            let sigs = signatures(&r);
            assert_eq!(sigs.len(), inputs as usize);
            signed.iter_mut().zip(sigs).for_each(|(a, s)| a.push(s));
        }
        spend_is_valid(&psbt, signed);
    }
}

#[test]
fn two_of_three_devices_sign() {
    multisig(2, 3);
}

#[test]
fn three_of_five_devices_sign() {
    multisig(3, 5);
}

#[test]
fn nothing_is_signed_without_every_press() {
    let (mut all, wal, description) = devices(2, 3);
    let d = &mut all[0];
    // A wallet that nobody confirmed isn't open.
    for presses in 0..2 {
        assert_eq!(
            user(presses, || d.wallet(2, 1, &description)).0 .0,
            NOT_APPROVED
        );
        assert_eq!(d.wallet(4, 0, &[0, 0, 1, 0]).0, NOT_NOW);
        assert_eq!(d.wallet(3, 0, &[0; 4]).0, NOT_NOW);
    }
    let proof = register(&mut all[..1], &description).remove(0);
    let d = &mut all[0];
    let (raw, earlier) = split(wal.spend(2));
    assert_eq!(d.load(&raw, &earlier), OK);
    for presses in 0..4 {
        let ((sw, r), pages) = user(presses, || d.wallet(6, 0, &[]));
        assert_eq!((sw, r.len()), (NOT_APPROVED, 0));
        assert_eq!(pages.len(), presses as usize + 1);
    }
    // One approval, one signature.
    assert_eq!(user(4, || d.wallet(6, 0, &[])).0 .0, OK);
    assert_eq!(user(9, || d.wallet(6, 0, &[])).0 .0, NOT_NOW);

    // The proof replaces the pages, for this wallet and this device only.
    let with = |d: &[u8], p: &[u8]| [d, p].concat();
    let ((sw, _), pages) = user(0, || d.wallet(2, 1, &with(&description, &proof)));
    assert_eq!((sw, pages.len()), (OK, 0));
    let mut other = description.clone();
    other[1] = 3;
    assert_eq!(d.wallet(2, 1, &with(&other, &proof)).0, NOT_NOW);
    assert_eq!(d.wallet(4, 0, &[0, 0, 1, 0]).0, NOT_NOW, "and closes it");
    assert_eq!(all[1].wallet(2, 1, &with(&description, &proof)).0, NOT_NOW);

    // No PIN, nothing at all.
    let d = &mut all[0];
    d.hsm.state.pin_verified = false;
    for p1 in 0..=7 {
        for p2 in 0..=3 {
            assert_eq!(user(9, || d.wallet(p1, p2, &description)).0 .0, 0x6982);
        }
    }
}

#[test]
fn a_hostile_pc_is_refused_or_seen() {
    let (mut all, wal, description) = devices(2, 3);
    let proofs = register(&mut all, &description);
    let d = &mut all[0];
    let last = |d: &mut Hsm| {
        let ((sw, _), pages) = user(9, || d.wallet(6, 0, &[]));
        (sw, pages.iter().map(text).collect::<Vec<_>>().join("\n"))
    };

    // Another signer's key swapped: another code.
    let (_, _, strangers) = devices(2, 3);
    let mut swapped = description.clone();
    swapped[3 + 82..3 + 164].copy_from_slice(&strangers[3..3 + 82]);
    let ((sw, r), _) = user(2, || d.wallet(2, 1, &swapped));
    assert_eq!(sw, OK);
    let ((_, good), _) = user(2, || d.wallet(2, 1, &description));
    assert_ne!(r[..16], good[..16]);
    // Our own key swapped: refused, whatever is pressed.
    let mut swapped = description.clone();
    swapped[3..3 + 82].copy_from_slice(&strangers[3..3 + 82]);
    assert_eq!(user(9, || d.wallet(2, 1, &swapped)).0 .0, 0x6420);
    let again = [&description[..], &proofs[0]].concat();
    assert_eq!(d.wallet(2, 1, &again).0, OK);

    // Another address to pay: on the screen.
    let psbt = wal.spend(1);
    let (raw, earlier) = split(psbt.clone());
    assert_eq!(d.load(&raw, &earlier), OK);
    let honest = last(d);
    let mut p = psbt.clone();
    p.unsigned_tx.output[0].script_pubkey.as_mut_bytes()[33] ^= 1;
    assert_eq!(d.load(&split(p).0, &earlier), OK);
    let seen = last(d);
    assert_eq!((honest.0, seen.0), (OK, OK));
    assert_ne!(honest.1, seen.1);
    // False change: a second address to pay.
    let mut p = psbt.clone();
    p.unsigned_tx.output[1].script_pubkey.as_mut_bytes()[33] ^= 1;
    assert_eq!(d.load(&split(p).0, &earlier), OK);
    assert!(last(d).1.contains("2/2 PAY TO"));
    // A false amount: refused.
    let mut p = psbt.clone();
    p.inputs[0].witness_utxo.as_mut().unwrap().value -= bitcoin::Amount::from_sat(1);
    assert_eq!(d.load(&split(p).0, &earlier), 0x641B);
    assert_eq!(last(d), (0x641A, String::new()));
    // A missing earlier transaction: refused.
    for (p2, data) in [(0, (raw.len() as u32).to_be_bytes().to_vec()), (1, raw)] {
        assert_eq!(d.wallet(4, p2, &data).0, OK);
    }
    assert_eq!(last(d), (0x641A, String::new()));
}

#[test]
fn the_receiving_address_is_shown() {
    let (mut all, wal, description) = devices(3, 5);
    register(&mut all, &description);
    for (d, index) in all.iter_mut().zip([0u32, 1, 9, 1000, 0x7FFF_FFFF]) {
        let ((sw, a), pages) = user(1, || d.wallet(3, 0, &index.to_be_bytes()));
        let want = bitcoin::Address::p2wsh(&wal.at(0, index).0, Network::Regtest).to_string();
        assert_eq!((sw, a), (OK, want.clone().into_bytes()));
        let shown = text(&pages[0]);
        let (title, rest) = shown.split_once('\n').unwrap();
        assert_eq!(title, format!("RECEIVE, No. {index}"));
        assert_eq!(rest.replace([' ', '\n'], ""), want);
    }
    assert_ne!(user(9, || all[0].wallet(3, 0, &[0x80, 0, 0, 0])).0 .0, OK);
}

#[test]
fn a_backup_gives_the_same_key_and_its_24_words_work_elsewhere() {
    let mut a = Hsm::new();
    let mut b = Hsm::new();
    for d in [&mut a, &mut b] {
        d.hsm.state.dkek_shares_required = 1;
        d.hsm.state.dkek.init_shares(1);
        d.hsm.state.dkek.import_share_raw(&[0xA7; 32]).unwrap();
    }
    let ((sw, public), _) = user(1, || a.wallet(0, 1, &[]));
    assert_eq!(sw, OK);
    let (sw, blob) = a.send(0x72, 1, 0x92, &[]);
    assert_eq!(sw, OK);
    assert_eq!(b.send(0x74, 9, 0x93, &blob).0, OK);
    assert_eq!(b.wallet(1, 9, &[]), (OK, public.clone()));
    for i in 0..blob.len() {
        let mut bad = blob.clone();
        bad[i] ^= 1;
        assert_ne!(b.send(0x74, 10, 0x93, &bad).0, OK, "byte {i}");
    }

    // What other wallet software does with the same 32 bytes.
    let stored = a.flash.fetch_key(KeyId::sc_hsm(0, 1)).unwrap().unwrap();
    let words = bip39::Mnemonic::from_entropy(&stored.private_key).unwrap();
    assert_eq!(words.word_count(), 24);
    let secp = bitcoin::secp256k1::Secp256k1::new();
    let master = Xpriv::new_master(Network::Testnet, &words.to_seed("")).unwrap();
    let theirs = Xpub::from_priv(&secp, &master.derive_priv(&secp, &account()).unwrap());
    assert_eq!(public[..4], master.fingerprint(&secp).to_bytes());
    assert_eq!(public[4..], theirs.encode());
}
