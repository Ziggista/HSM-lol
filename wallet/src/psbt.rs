//! The PSBT container (BIP 174, version 0).

use crate::{
    read::Reader,
    tx::{UnsignedTx, MAX_INPUTS, MAX_OUTPUTS},
    Error,
};

/// Records in one map.
const MAX_RECORDS: usize = 64;

/// One key-value map: the bytes up to and including its separator.
#[derive(Clone, Copy, Default)]
pub(crate) struct Map<'a>(&'a [u8]);

impl<'a> Map<'a> {
    fn read(r: &mut Reader<'a>) -> Result<Self, Error> {
        let start = r.0;
        for n in 0.. {
            let key = r.var()?;
            if key.is_empty() {
                break;
            }
            if n == MAX_RECORDS {
                return Err(Error::TooLarge);
            }
            // The key type is a compact size too.
            Reader(key).size()?;
            r.var()?;
            let mut earlier = Reader(start);
            for _ in 0..n {
                if earlier.var()? == key {
                    return Err(Error::DuplicateKey);
                }
                earlier.var()?;
            }
        }
        Ok(Self(&start[..start.len() - r.0.len()]))
    }

    /// Every record of type `kind`: the rest of its key, and its value.
    pub fn all(&self, kind: usize) -> impl Iterator<Item = (&'a [u8], &'a [u8])> {
        let mut r = Reader(self.0);
        core::iter::from_fn(move || {
            let key = r.var().ok()?;
            if key.is_empty() {
                return None;
            }
            Some((key, r.var().ok()?))
        })
        .filter_map(move |(key, value)| {
            let mut k = Reader(key);
            (k.size() == Ok(kind)).then_some((k.0, value))
        })
    }

    /// The record of a type whose key holds nothing but the type.
    pub fn one(&self, kind: usize) -> Result<Option<&'a [u8]>, Error> {
        let mut found = None;
        for (rest, value) in self.all(kind) {
            if !rest.is_empty() {
                return Err(Error::Malformed);
            }
            found = Some(value);
        }
        Ok(found)
    }

    /// Check the public keys and lengths of the derivation records `kind`.
    fn check_derivations(&self, kind: usize) -> Result<(), Error> {
        for (key, value) in self.all(kind) {
            if !pubkey_form(key) || value.len() < 4 || value.len() % 4 != 0 {
                return Err(Error::Malformed);
            }
        }
        Ok(())
    }
}

fn pubkey_form(k: &[u8]) -> bool {
    matches!((k.len(), k.first()), (33, Some(2 | 3)) | (65, Some(4)))
}

pub(crate) mod input {
    pub const PREV_TX: usize = 0;
    pub const WITNESS_UTXO: usize = 1;
    pub const PARTIAL_SIG: usize = 2;
    pub const SIGHASH: usize = 3;
    pub const REDEEM_SCRIPT: usize = 4;
    pub const WITNESS_SCRIPT: usize = 5;
    pub const DERIVATION: usize = 6;
    pub const FINAL_SCRIPT_SIG: usize = 7;
    pub const FINAL_WITNESS: usize = 8;
}
pub(crate) mod output {
    pub const REDEEM_SCRIPT: usize = 0;
    pub const WITNESS_SCRIPT: usize = 1;
    pub const DERIVATION: usize = 2;
}

/// A PSBT whose structure is sound.  What it says is not checked yet.
pub struct Psbt<'a> {
    pub(crate) tx: UnsignedTx<'a>,
    pub(crate) inputs: [Map<'a>; MAX_INPUTS],
    pub(crate) outputs: [Map<'a>; MAX_OUTPUTS],
}

impl<'a> Psbt<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, Error> {
        const GLOBAL_TX: usize = 0;
        const GLOBAL_VERSION: usize = 0xFB;
        let mut r = Reader(raw);
        if r.take(5)? != b"psbt\xFF" {
            return Err(Error::Malformed);
        }
        let global = Map::read(&mut r)?;
        if let Some(v) = global.one(GLOBAL_VERSION)? {
            if v != [0; 4] {
                return Err(Error::PsbtVersion);
            }
        }
        let tx = UnsignedTx::parse(global.one(GLOBAL_TX)?.ok_or(Error::Malformed)?)?;
        let mut inputs = [Map::default(); MAX_INPUTS];
        for m in &mut inputs[..tx.inputs().len()] {
            *m = Map::read(&mut r)?;
            for kind in [
                input::PREV_TX,
                input::WITNESS_UTXO,
                input::SIGHASH,
                input::REDEEM_SCRIPT,
                input::WITNESS_SCRIPT,
                input::FINAL_SCRIPT_SIG,
                input::FINAL_WITNESS,
            ] {
                m.one(kind)?;
            }
            if m.all(input::PARTIAL_SIG).any(|(k, _)| !pubkey_form(k)) {
                return Err(Error::Malformed);
            }
            m.check_derivations(input::DERIVATION)?;
        }
        let mut outputs = [Map::default(); MAX_OUTPUTS];
        for m in &mut outputs[..tx.outputs().len()] {
            *m = Map::read(&mut r)?;
            m.one(output::REDEEM_SCRIPT)?;
            m.one(output::WITNESS_SCRIPT)?;
            m.check_derivations(output::DERIVATION)?;
        }
        r.end()?;
        Ok(Self {
            tx,
            inputs,
            outputs,
        })
    }
}
