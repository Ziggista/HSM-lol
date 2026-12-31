//! A secure chip in memory, for host tests.  Its ML-DSA "blob" is the seed
//! with a check value; a real chip would encrypt it.

use super::*;
use crate::protocol::sc_hsm::FwRng;
use pico2hsm_pqc::mldsa;
use rand_core::RngCore;
use sha2::{Digest, Sha256};

struct Sealed {
    pin: [u8; PIN_KEY_LEN],
    max: u8,
    left: u8,
    secret: [u8; 32],
}

#[derive(Default)]
pub(crate) struct Mock {
    gates: [Option<Sealed>; GATES],
    counter: u32,
}

impl SecureChip for Mock {
    fn kind(&self) -> Kind {
        Kind::Mock
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError> {
        FwRng.fill_bytes(out);
        Ok(())
    }

    fn seal(
        &mut self,
        gate: Gate,
        pin: &[u8; PIN_KEY_LEN],
        attempts: u8,
        secret: &[u8; 32],
    ) -> Result<(), ChipError> {
        if attempts == 0 {
            return Err(ChipError::Refused);
        }
        self.gates[gate as usize] = Some(Sealed {
            pin: *pin,
            max: attempts,
            left: attempts,
            secret: *secret,
        });
        Ok(())
    }

    fn open(&mut self, gate: Gate, pin: &[u8; PIN_KEY_LEN]) -> Result<Secret, ChipError> {
        let g = self.gates[gate as usize].as_mut().ok_or(ChipError::Empty)?;
        g.left = g.left.checked_sub(1).ok_or(ChipError::Blocked)?;
        if g.pin == *pin {
            g.left = g.max;
            return Ok(Zeroizing::new(g.secret));
        }
        Err(match g.left {
            0 => ChipError::Blocked,
            n => ChipError::Wrong(n),
        })
    }

    fn erase(&mut self, gate: Gate) -> Result<(), ChipError> {
        self.gates[gate as usize] = None;
        Ok(())
    }

    fn counter(&mut self) -> Result<u32, ChipError> {
        Ok(self.counter)
    }

    fn raise_counter(&mut self, to: u32) -> Result<(), ChipError> {
        if to < self.counter {
            return Err(ChipError::Refused);
        }
        self.counter = to;
        Ok(())
    }

    fn signer(&mut self) -> Option<&mut dyn MlDsaSigner> {
        Some(self)
    }
}

fn checked(set: ParameterSet) -> Result<mldsa::Set, ChipError> {
    match set {
        ParameterSet::MlDsa44 => Err(ChipError::Refused),
        ParameterSet::MlDsa65 => Ok(mldsa::Set::MlDsa65),
        ParameterSet::MlDsa87 => Ok(mldsa::Set::MlDsa87),
    }
}

impl MlDsaSigner for Mock {
    fn supports(&self, set: ParameterSet) -> bool {
        checked(set).is_ok()
    }

    fn max_blob_len(&self) -> usize {
        64
    }

    fn generate(
        &mut self,
        set: ParameterSet,
        blob: &mut [u8],
        public_key: &mut [u8],
    ) -> Result<usize, ChipError> {
        let blob: &mut [u8; 64] = blob.try_into().map_err(|_| ChipError::Refused)?;
        let mut seed = [0u8; 32];
        FwRng.fill_bytes(&mut seed);
        blob[..32].copy_from_slice(&seed);
        blob[32..].copy_from_slice(&Sha256::digest(seed));
        mldsa::public_key(checked(set)?, &seed, public_key).map_err(|_| ChipError::Refused)?;
        Ok(64)
    }

    fn sign(
        &mut self,
        set: ParameterSet,
        blob: &[u8],
        message: &[u8],
        context: &[u8],
        signature: &mut [u8],
    ) -> Result<(), ChipError> {
        let (seed, check) = blob.split_at_checked(32).ok_or(ChipError::Refused)?;
        if Sha256::digest(seed)[..] != *check {
            return Err(ChipError::Refused);
        }
        let seed = seed.try_into().map_err(|_| ChipError::Refused)?;
        let m = mldsa::Message::Pure {
            msg: message,
            ctx: context,
        };
        mldsa::sign(checked(set)?, seed, m, &[0; 32], signature).map_err(|_| ChipError::Refused)
    }
}
