//! A registered wallet: which keys, and how many must sign.

use crate::{tx::sha256d, Error};
use hmac::{Hmac, Mac};
use k256::{
    elliptic_curve::{ff::PrimeField, sec1::ToSec1Point},
    ProjectivePoint, PublicKey, Scalar,
};
use ripemd::Ripemd160;
use sha2::{Digest, Sha256, Sha512};

pub const MAX_COSIGNERS: usize = 5;
const HARD: u32 = 0x8000_0000;
/// BIP 48, test coin, account 0, native SegWit: `m/48'/1'/0'/2'`.
pub const ACCOUNT_PATH: [u32; 4] = [HARD + 48, HARD + 1, HARD, HARD + 2];
/// Version bytes of a test network public key (`tpub`).
const TPUB: [u8; 4] = [0x04, 0x35, 0x87, 0xCF];

/// Main net is left out on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    /// Testnet and signet, addresses `tb1...`.
    Test,
    /// A private test network, addresses `bcrt1...`.
    Regtest,
}

fn hash160(data: &[u8]) -> [u8; 20] {
    Ripemd160::digest(Sha256::digest(data)).into()
}

/// The BIP 32 fingerprint of a compressed public key.
pub fn fingerprint(key: &[u8; 33]) -> [u8; 4] {
    let h = hash160(key);
    [h[0], h[1], h[2], h[3]]
}

/// A BIP 32 public key that can make child keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct XKey {
    key: [u8; 33],
    chain: [u8; 32],
}

impl XKey {
    fn child(&self, index: u32) -> Result<Self, Error> {
        let bad = Error::BadCosigner;
        if index >= HARD {
            return Err(bad);
        }
        let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(&self.chain).map_err(|_| bad)?;
        mac.update(&self.key);
        mac.update(&index.to_be_bytes());
        let i: [u8; 64] = mac.finalize().into_bytes().into();
        let mut left = [0; 32];
        left.copy_from_slice(&i[..32]);
        let mut chain = [0; 32];
        chain.copy_from_slice(&i[32..]);
        let tweak = Option::<Scalar>::from(Scalar::from_repr(left.into())).ok_or(bad)?;
        let parent = PublicKey::from_sec1_bytes(&self.key).map_err(|_| bad)?;
        let sum = ProjectivePoint::GENERATOR * tweak + parent.to_projective();
        let point = PublicKey::from_affine(sum.to_affine())
            .map_err(|_| bad)?
            .to_sec1_point(true);
        let key = point.as_bytes().try_into().map_err(|_| bad)?;
        Ok(Self { key, chain })
    }
}

/// One signer's account key at [`ACCOUNT_PATH`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cosigner {
    /// Fingerprint of the signer's master key.
    pub master: [u8; 4],
    account: XKey,
}

impl Cosigner {
    /// From the 78 bytes inside a `tpub...` text.
    pub fn from_xpub(master: [u8; 4], xpub: &[u8; 78]) -> Result<Self, Error> {
        let last = ACCOUNT_PATH[ACCOUNT_PATH.len() - 1];
        if xpub[..4] != TPUB
            || usize::from(xpub[4]) != ACCOUNT_PATH.len()
            || xpub[9..13] != last.to_be_bytes()
        {
            return Err(Error::BadCosigner);
        }
        let mut chain = [0; 32];
        chain.copy_from_slice(&xpub[13..45]);
        let mut key = [0; 33];
        key.copy_from_slice(&xpub[45..]);
        Self::from_key(master, key, chain)
    }

    /// From this device's own derived key.
    pub fn from_key(master: [u8; 4], key: [u8; 33], chain: [u8; 32]) -> Result<Self, Error> {
        // The k256 crate also takes a "compact" form (05), which Bitcoin doesn't.
        if !matches!(key[0], 2 | 3) || PublicKey::from_sec1_bytes(&key).is_err() {
            return Err(Error::BadCosigner);
        }
        Ok(Self {
            master,
            account: XKey { key, chain },
        })
    }
}

/// `M`-of-`N` over the account keys of its signers, `wsh(sortedmulti(...))`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Policy {
    network: Network,
    m: u8,
    n: u8,
    signers: [Cosigner; MAX_COSIGNERS],
    own: [u8; 4],
    /// The receiving and the change half, worked out once: it takes ten
    /// point multiplications.
    chains: [Chain; 2],
}

/// The keys and script of one address of the wallet.
pub(crate) struct Spend {
    script: [u8; 3 + 34 * MAX_COSIGNERS],
    len: usize,
    pub own_key: [u8; 33],
}

impl Spend {
    pub fn script(&self) -> &[u8] {
        &self.script[..self.len]
    }
    /// The output script: version 0 and the script's hash.
    pub fn output_script(&self) -> [u8; 34] {
        let mut s = [0; 34];
        s[1] = 32;
        s[2..].copy_from_slice(&Sha256::digest(self.script()));
        s
    }
}

impl Policy {
    /// `own` is this device's key, worked out by the device itself and not
    /// taken from the PC.  It must be one of `signers`.
    pub fn new(
        network: Network,
        m: u8,
        signers: &[Cosigner],
        own: &Cosigner,
    ) -> Result<Self, Error> {
        let n = signers.len();
        if !(2..=MAX_COSIGNERS).contains(&n) || m < 2 || usize::from(m) > n {
            return Err(Error::Threshold);
        }
        // Two places with one key would let one signer sign twice.
        for (i, a) in signers.iter().enumerate() {
            if signers[..i].iter().any(|b| b.account.key == a.account.key) {
                return Err(Error::BadCosigner);
            }
        }
        if !signers.contains(own) {
            return Err(Error::NotOurWallet);
        }
        // A PSBT names our key by its fingerprint, so that has to be unique.
        if signers.iter().filter(|s| s.master == own.master).count() != 1 {
            return Err(Error::BadCosigner);
        }
        let mut sorted = [*own; MAX_COSIGNERS];
        sorted[..n].copy_from_slice(signers);
        // One order, so that every device shows the same check code.
        sorted[..n].sort_unstable_by_key(|s| s.account.key);
        let half = |change: u32| -> Result<Chain, Error> {
            let mut keys = sorted;
            for k in &mut keys[..n] {
                k.account = k.account.child(change)?;
            }
            Ok(Chain {
                m,
                n,
                keys,
                own: own.master,
            })
        };
        Ok(Self {
            network,
            m,
            n: n as u8,
            signers: sorted,
            own: own.master,
            chains: [half(0)?, half(1)?],
        })
    }

    pub fn network(&self) -> Network {
        self.network
    }
    /// Signatures needed, and signers.
    pub fn size(&self) -> (u8, u8) {
        (self.m, self.n)
    }
    pub fn signers(&self) -> &[Cosigner] {
        &self.signers[..usize::from(self.n)]
    }
    pub(crate) fn own(&self) -> [u8; 4] {
        self.own
    }

    /// A hash over everything that makes up the wallet: the same on every
    /// device exactly when they registered the same wallet.
    pub fn digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"pico2hsm multisig wallet 1");
        h.update([
            matches!(self.network, Network::Regtest) as u8,
            self.m,
            self.n,
        ]);
        for s in self.signers() {
            h.update(s.master);
            h.update(s.account.key);
            h.update(s.account.chain);
        }
        h.finalize().into()
    }

    /// The check code people compare: the first half of [`Self::digest`].
    pub fn code(&self) -> [u8; 16] {
        let mut code = [0; 16];
        code.copy_from_slice(&self.digest()[..16]);
        code
    }

    pub(crate) fn chain(&self, change: bool) -> &Chain {
        &self.chains[usize::from(change)]
    }

    /// The wallet's address number `index`, to show for receiving.
    pub fn receive_address(&self, index: u32) -> Result<crate::Address, Error> {
        let script = self.chain(false).spend(index)?.output_script();
        crate::Address::from_script(&script, self.network).ok_or(Error::UnknownOutput)
    }
}

/// The receiving (0) or change (1) half of a wallet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Chain {
    m: u8,
    n: usize,
    keys: [Cosigner; MAX_COSIGNERS],
    own: [u8; 4],
}

impl Chain {
    pub fn spend(&self, index: u32) -> Result<Spend, Error> {
        const PUSH_33: u8 = 33;
        const OP_CHECKMULTISIG: u8 = 0xAE;
        let number = |k: usize| 0x50 + k as u8; // OP_1 ... OP_16
        let mut keys = [[0u8; 33]; MAX_COSIGNERS];
        let mut own_key = [0; 33];
        for (k, s) in keys.iter_mut().zip(&self.keys[..self.n]) {
            *k = s.account.child(index)?.key;
            if s.master == self.own {
                own_key = *k;
            }
        }
        keys[..self.n].sort_unstable();
        let mut script = [0; 3 + 34 * MAX_COSIGNERS];
        script[0] = number(usize::from(self.m));
        let mut len = 1;
        for k in &keys[..self.n] {
            script[len] = PUSH_33;
            script[len + 1..len + 34].copy_from_slice(k);
            len += 34;
        }
        script[len] = number(self.n);
        script[len + 1] = OP_CHECKMULTISIG;
        Ok(Spend {
            script,
            len: len + 2,
            own_key,
        })
    }
}

pub(crate) fn checksum(data: &[u8]) -> [u8; 4] {
    let h = sha256d(data);
    [h[0], h[1], h[2], h[3]]
}
