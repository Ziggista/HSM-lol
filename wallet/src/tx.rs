//! The unsigned transaction, and earlier transactions read in pieces.

use crate::{read::Reader, Error};
use sha2::{Digest, Sha256};

pub const MAX_INPUTS: usize = 32;
pub const MAX_OUTPUTS: usize = 16;
/// 21 million coins, in satoshi.
pub(crate) const MAX_MONEY: u64 = 2_100_000_000_000_000;

pub(crate) fn sha256d(data: &[u8]) -> [u8; 32] {
    Sha256::digest(Sha256::digest(data)).into()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TxIn<'a> {
    /// Transaction hash and output number, 36 bytes.
    pub outpoint: &'a [u8],
    pub sequence: u32,
}
#[derive(Clone, Copy, Default)]
pub(crate) struct TxOut<'a> {
    pub amount: u64,
    pub script: &'a [u8],
}

pub(crate) struct UnsignedTx<'a> {
    pub version: u32,
    pub lock_time: u32,
    ins: [TxIn<'a>; MAX_INPUTS],
    n_in: usize,
    outs: [TxOut<'a>; MAX_OUTPUTS],
    n_out: usize,
    /// The outputs as serialized, for the signature hash.
    pub raw_outputs: &'a [u8],
}

impl<'a> UnsignedTx<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader(raw);
        let version = r.u32()?;
        let n_in = r.size()?;
        if n_in > MAX_INPUTS {
            return Err(Error::TooLarge);
        }
        let mut ins = [TxIn::default(); MAX_INPUTS];
        for i in &mut ins[..n_in] {
            i.outpoint = r.take(36)?;
            // BIP 174: the scripts of the unsigned transaction are empty.
            if !r.var()?.is_empty() {
                return Err(Error::Malformed);
            }
            i.sequence = r.u32()?;
        }
        let n_out = r.size()?;
        if n_out > MAX_OUTPUTS {
            return Err(Error::TooLarge);
        }
        let start = r.0;
        let mut outs = [TxOut::default(); MAX_OUTPUTS];
        for o in &mut outs[..n_out] {
            o.amount = r.u64()?;
            o.script = r.var()?;
        }
        let raw_outputs = &start[..start.len() - r.0.len()];
        let lock_time = r.u32()?;
        r.end()?;
        Ok(Self {
            version,
            lock_time,
            ins,
            n_in,
            outs,
            n_out,
            raw_outputs,
        })
    }
    pub fn inputs(&self) -> &[TxIn<'a>] {
        &self.ins[..self.n_in]
    }
    pub fn outputs(&self) -> &[TxOut<'a>] {
        &self.outs[..self.n_out]
    }
}

/// Where [`PrevTx`] is in the transaction.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Version,
    InCount,
    Flag,
    Outpoint,
    ScriptSigLen,
    ScriptSig,
    Sequence,
    OutCount,
    Amount,
    ScriptLen,
    Script,
    WitnessCount,
    ItemLen,
    Item,
    LockTime,
    Done,
}

/// Reads one earlier transaction, in pieces of any size, without storing it:
/// its transaction ID and the one output that is being spent.
pub struct PrevTx {
    hash: Sha256,
    at: At,
    /// Bytes still to pass over in a script, outpoint or witness item.
    skip: u64,
    /// The field being collected.
    field: [u8; 9],
    have: usize,
    witness: bool,
    n_in: u64,
    left: u64,
    items: u64,
    out: u64,
    want: u64,
    amount: u64,
    script: [u8; 34],
    script_ok: bool,
}

/// What the spent output of an earlier transaction says.
pub(crate) struct PrevOut {
    pub txid: [u8; 32],
    pub amount: u64,
    pub script: [u8; 34],
}

impl PrevTx {
    /// Start reading; `output` is the number of the output being spent.
    pub fn new(output: u32) -> Self {
        Self {
            hash: Sha256::new(),
            at: At::Version,
            skip: 0,
            field: [0; 9],
            have: 0,
            witness: false,
            n_in: 0,
            left: 0,
            items: 0,
            out: 0,
            want: u64::from(output),
            amount: 0,
            script: [0; 34],
            script_ok: false,
        }
    }

    /// Collect a fixed-size field; `true` once it is complete.
    fn fixed(&mut self, data: &mut &[u8], n: usize) -> bool {
        let k = (n - self.have).min(data.len());
        self.field[self.have..self.have + k].copy_from_slice(&data[..k]);
        self.have += k;
        *data = &data[k..];
        if self.have < n {
            return false;
        }
        self.have = 0;
        true
    }

    /// Collect a compact size; `Some` once it is complete.
    fn size(&mut self, data: &mut &[u8]) -> Result<Option<u64>, Error> {
        if self.have == 0 {
            let Some((&b, rest)) = data.split_first() else {
                return Ok(None);
            };
            self.field[0] = b;
            self.have = 1;
            *data = rest;
        }
        let n = match self.field[0] {
            0xFD => 3,
            0xFE => 5,
            0xFF => 9,
            _ => 1,
        };
        if !self.fixed(data, n) {
            return Ok(None);
        }
        Reader(&self.field[..n]).size().map(|v| Some(v as u64))
    }

    /// The next piece.  After an error the reader must be dropped.
    pub fn update(&mut self, mut data: &[u8]) -> Result<(), Error> {
        while !data.is_empty() {
            let before = data;
            let was = self.at;
            // A compact size has no upper limit here: a false one only makes
            // the transaction end too early or its hash wrong.
            match self.at {
                At::Version => {
                    if self.fixed(&mut data, 4) {
                        self.at = At::InCount;
                    }
                }
                At::InCount => {
                    if let Some(n) = self.size(&mut data)? {
                        if n == 0 && !self.witness {
                            // Not a count but the SegWit marker.
                            self.witness = true;
                            self.at = At::Flag;
                        } else if n == 0 {
                            return Err(Error::Malformed);
                        } else {
                            self.n_in = n;
                            self.left = n;
                            self.skip = 36;
                            self.at = At::Outpoint;
                            // The hash is over the form without witnesses, and
                            // the marker decision may cover several bytes.
                            let count = self.field;
                            let len = match count[0] {
                                0xFD => 3,
                                0xFE => 5,
                                0xFF => 9,
                                _ => 1,
                            };
                            self.hash.update(&count[..len]);
                        }
                    }
                }
                At::Flag => {
                    let _ = self.fixed(&mut data, 1);
                    if self.field[0] != 1 {
                        return Err(Error::Malformed);
                    }
                    self.at = At::InCount;
                }
                At::Outpoint => {
                    if self.pass(&mut data) {
                        self.at = At::ScriptSigLen;
                    }
                }
                At::ScriptSigLen => {
                    if let Some(n) = self.size(&mut data)? {
                        self.skip = n;
                        self.at = if n == 0 { At::Sequence } else { At::ScriptSig };
                    }
                }
                At::ScriptSig => {
                    if self.pass(&mut data) {
                        self.at = At::Sequence;
                    }
                }
                At::Sequence => {
                    if self.fixed(&mut data, 4) {
                        self.left -= 1;
                        self.skip = 36;
                        self.at = if self.left == 0 {
                            At::OutCount
                        } else {
                            At::Outpoint
                        };
                    }
                }
                At::OutCount => {
                    if let Some(n) = self.size(&mut data)? {
                        if n == 0 {
                            return Err(Error::Malformed);
                        }
                        self.left = n;
                        self.at = At::Amount;
                    }
                }
                At::Amount => {
                    if self.fixed(&mut data, 8) {
                        if self.out == self.want {
                            self.amount = Reader(&self.field[..8]).u64()?;
                        }
                        self.at = At::ScriptLen;
                    }
                }
                At::ScriptLen => {
                    if let Some(n) = self.size(&mut data)? {
                        self.skip = n;
                        if self.out == self.want {
                            self.script_ok = n == 34;
                        }
                        self.at = At::Script;
                        if n == 0 {
                            self.next_output();
                        }
                    }
                }
                At::Script => {
                    if self.out == self.want && self.script_ok {
                        let from = 34 - self.skip as usize;
                        let k = data.len().min(34 - from);
                        self.script[from..from + k].copy_from_slice(&data[..k]);
                    }
                    if self.pass(&mut data) {
                        self.next_output();
                    }
                }
                At::WitnessCount => {
                    if let Some(n) = self.size(&mut data)? {
                        self.items = n;
                        self.at = At::ItemLen;
                        if n == 0 {
                            self.next_witness();
                        }
                    }
                }
                At::ItemLen => {
                    if let Some(n) = self.size(&mut data)? {
                        self.skip = n;
                        self.at = At::Item;
                        if n == 0 {
                            self.next_item();
                        }
                    }
                }
                At::Item => {
                    if self.pass(&mut data) {
                        self.next_item();
                    }
                }
                At::LockTime => {
                    if self.fixed(&mut data, 4) {
                        self.at = At::Done;
                    }
                }
                At::Done => return Err(Error::Malformed),
            }
            if !matches!(
                was,
                At::InCount | At::Flag | At::WitnessCount | At::ItemLen | At::Item
            ) {
                self.hash.update(&before[..before.len() - data.len()]);
            }
        }
        Ok(())
    }

    fn pass(&mut self, data: &mut &[u8]) -> bool {
        let k = self.skip.min(data.len() as u64);
        *data = &data[k as usize..];
        self.skip -= k;
        self.skip == 0
    }
    fn next_output(&mut self) {
        self.out += 1;
        self.left -= 1;
        self.at = if self.left > 0 {
            At::Amount
        } else if self.witness {
            self.left = self.n_in;
            At::WitnessCount
        } else {
            At::LockTime
        };
    }
    fn next_item(&mut self) {
        self.items -= 1;
        self.at = At::ItemLen;
        if self.items == 0 {
            self.next_witness();
        }
    }
    fn next_witness(&mut self) {
        self.left -= 1;
        self.at = if self.left == 0 {
            At::LockTime
        } else {
            At::WitnessCount
        };
    }

    pub(crate) fn finish(self) -> Result<PrevOut, Error> {
        if self.at != At::Done {
            return Err(Error::Malformed);
        }
        if self.out <= self.want || !self.script_ok {
            return Err(Error::PrevTxMismatch);
        }
        Ok(PrevOut {
            txid: Sha256::digest(self.hash.finalize()).into(),
            amount: self.amount,
            script: self.script,
        })
    }
}
