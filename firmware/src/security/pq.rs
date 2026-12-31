//! The post-quantum key kinds: what tells them apart in the key store, in
//! commands and in backups.
//!
//! | Algorithm | Key | For a hash (µ) | Stored |
//! |---|---|---|---|
//! | `D5` | ML-DSA-65 | `D6` | 32-byte seed |
//! | `D8` | ML-DSA-87 | `D9` | 32-byte seed |
//! | `DA` | ML-KEM-768 | - | 64-byte seed `d || z` |
//! | `DB` | ML-KEM-1024 | - | 64-byte seed `d || z` |
//!
//! These are pico2hsm IDs, since CardContact defines none (`D7` is an ML-DSA
//! key inside board version 4's W72).  One ID names the key generation, the
//! operation and the backup.  ML-KEM needs the feature `mlkem`.

use pico2hsm_core::key::KeyType as CoreKeyType;
use pico2hsm_pqc::{mldsa, mlkem};

use super::key_management::{AlgorithmId, KeyType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sign(mldsa::Set),
    Kem(mlkem::Set),
}

use mldsa::Set::{MlDsa65, MlDsa87};
use mlkem::Set::{MlKem1024, MlKem768};

impl Kind {
    /// The kind of key that `algo` makes, if this build has it.
    pub fn from_algo(algo: u8) -> Option<Self> {
        Some(match algo {
            0xD5 => Self::Sign(MlDsa65),
            0xD8 => Self::Sign(MlDsa87),
            0xDA if cfg!(feature = "mlkem") => Self::Kem(MlKem768),
            0xDB if cfg!(feature = "mlkem") => Self::Kem(MlKem1024),
            _ => return None,
        })
    }

    pub const fn algo(self) -> u8 {
        self.algorithm() as u8
    }

    pub const fn algorithm(self) -> AlgorithmId {
        match self {
            Self::Sign(MlDsa65) => AlgorithmId::MlDsa65,
            Self::Sign(MlDsa87) => AlgorithmId::MlDsa87,
            Self::Kem(MlKem768) => AlgorithmId::MlKem768,
            Self::Kem(MlKem1024) => AlgorithmId::MlKem1024,
        }
    }

    pub const fn key_type(self) -> KeyType {
        match self {
            Self::Sign(_) => KeyType::MlDsa,
            Self::Kem(_) => KeyType::MlKem,
        }
    }

    pub const fn core_type(self) -> CoreKeyType {
        match self {
            Self::Sign(MlDsa65) => CoreKeyType::MlDsa65,
            Self::Sign(MlDsa87) => CoreKeyType::MlDsa87,
            Self::Kem(MlKem768) => CoreKeyType::MlKem768,
            Self::Kem(MlKem1024) => CoreKeyType::MlKem1024,
        }
    }

    pub const fn seed_len(self) -> usize {
        match self {
            Self::Sign(_) => mldsa::SEED_LEN,
            Self::Kem(_) => mlkem::SEED_LEN,
        }
    }

    pub const fn public_key_len(self) -> usize {
        match self {
            Self::Sign(s) => s.pk_len(),
            Self::Kem(s) => s.ek_len(),
        }
    }

    pub const fn oid(self) -> &'static [u8] {
        match self {
            Self::Sign(s) => s.oid(),
            Self::Kem(s) => s.oid(),
        }
    }
}

/// `algo` as a signature: the parameter set, and whether the input is µ.
pub fn signature(algo: u8) -> Option<(mldsa::Set, bool)> {
    Some(match algo {
        0xD5 => (MlDsa65, false),
        0xD6 => (MlDsa65, true),
        0xD8 => (MlDsa87, false),
        0xD9 => (MlDsa87, true),
        _ => return None,
    })
}
