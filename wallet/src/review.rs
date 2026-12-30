//! The checks between a PSBT and a signature.

use crate::{
    policy::{Policy, ACCOUNT_PATH},
    psbt::{input, output, Map, Psbt},
    read::Reader,
    tx::{sha256d, PrevTx, MAX_INPUTS, MAX_MONEY, MAX_OUTPUTS},
    Address, Error,
};
use sha2::{Digest, Sha256};

/// Change to an address this much further on than any address being spent
/// from is shown as a payment: other wallets might never look there, which
/// a hostile PC could use to hold coins to ransom.
pub const MAX_CHANGE_GAP: u32 = 1000;

/// Lock times below this are block numbers, others are Unix times.
const LOCK_TIME_IS_DATE: u32 = 500_000_000;

/// A place in the wallet.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Place {
    change: bool,
    index: u32,
}

/// An input to sign: derive [`ACCOUNT_PATH`]` / change / index`, check that
/// its public key is `key`, and sign `hash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInput {
    pub change: bool,
    pub index: u32,
    pub key: [u8; 33],
    pub hash: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// Back to this wallet, proven.  May be left off the screen.
    Change,
    /// One of this wallet's own addresses, but not ordinary change.
    OwnWallet,
    /// Someone else's address.
    Payment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub destination: Destination,
    /// In satoshi.
    pub amount: u64,
    pub address: Address,
}

/// A PSBT being checked.
pub struct Review<'a> {
    psbt: Psbt<'a>,
    policy: &'a Policy,
    places: [Place; MAX_INPUTS],
    amounts: Amounts,
}

/// The proven amount of each input, once its earlier transaction is checked.
pub(crate) type Amounts = [Option<u64>; MAX_INPUTS];

impl<'a> Review<'a> {
    /// Read a PSBT and match its inputs to the wallet.
    pub fn open(raw: &'a [u8], policy: &'a Policy) -> Result<Self, Error> {
        Self::resume(raw, policy, &[None; MAX_INPUTS], &|| ())
    }

    /// [`Self::open`] for a PSBT of which some amounts were proven before.
    /// `tick` is called between the slow steps.
    pub(crate) fn resume(
        raw: &'a [u8],
        policy: &'a Policy,
        proven: &Amounts,
        tick: &dyn Fn(),
    ) -> Result<Self, Error> {
        let psbt = Psbt::parse(raw)?;
        let tx = &psbt.tx;
        if !(1..=3).contains(&tx.version) {
            return Err(Error::TxVersion);
        }
        if tx.inputs().is_empty() || tx.outputs().is_empty() {
            return Err(Error::Malformed);
        }
        let mut places = [Place::default(); MAX_INPUTS];
        for (i, txin) in tx.inputs().iter().enumerate() {
            if tx.inputs()[..i].iter().any(|e| e.outpoint == txin.outpoint) {
                return Err(Error::DuplicateInput);
            }
            // BIP 68: with the top bit clear, the number is a relative lock.
            if tx.version >= 2 && txin.sequence >> 31 == 0 {
                return Err(Error::RelativeLock);
            }
            let map = &psbt.inputs[i];
            if map.one(input::FINAL_SCRIPT_SIG)?.is_some()
                || map.one(input::FINAL_WITNESS)?.is_some()
            {
                return Err(Error::AlreadyFinal);
            }
            if map.one(input::SIGHASH)?.is_some_and(|s| s != [1, 0, 0, 0]) {
                return Err(Error::SighashType);
            }
            if map.one(input::REDEEM_SCRIPT)?.is_some() {
                return Err(Error::ForeignInput);
            }
            places[i] = own_place(map, input::DERIVATION, policy).ok_or(Error::ForeignInput)?;
        }
        let mut review = Self {
            psbt,
            policy,
            places,
            amounts: *proven,
        };
        // Earlier transactions may come inside the PSBT or one by one.
        for i in 0..review.inputs() {
            if review.amounts[i].is_some() {
                continue;
            }
            if let Some(raw) = review.psbt.inputs[i].one(input::PREV_TX)? {
                let mut prev = review.prev(i).ok_or(Error::Malformed)?;
                prev.update(raw)?;
                review.add_prev(i, prev)?;
                tick();
            }
        }
        Ok(review)
    }

    pub(crate) fn amounts(&self) -> &Amounts {
        &self.amounts
    }

    pub fn inputs(&self) -> usize {
        self.psbt.tx.inputs().len()
    }

    /// The first input whose earlier transaction is still to come.
    pub fn missing(&self) -> Option<usize> {
        (0..self.inputs()).find(|&i| self.amounts[i].is_none())
    }

    /// A reader for the earlier transaction of input `i`.
    pub fn prev(&self, i: usize) -> Option<PrevTx> {
        let point = self.psbt.tx.inputs().get(i)?.outpoint;
        Some(PrevTx::new(Reader(point.get(32..)?).u32().ok()?))
    }

    /// Accept the earlier transaction of input `i` if it is the one that the
    /// input names and the coin belongs to this wallet.
    pub fn add_prev(&mut self, i: usize, prev: PrevTx) -> Result<(), Error> {
        let txin = self.psbt.tx.inputs().get(i).ok_or(Error::PrevTxMismatch)?;
        let out = prev.finish()?;
        if txin.outpoint.get(..32) != Some(&out.txid) || out.amount > MAX_MONEY {
            return Err(Error::PrevTxMismatch);
        }
        let map = &self.psbt.inputs[i];
        if let Some(utxo) = map.one(input::WITNESS_UTXO)? {
            let mut r = Reader(utxo);
            if r.u64()? != out.amount || r.var()? != out.script || r.end().is_err() {
                return Err(Error::PrevTxMismatch);
            }
        }
        let place = self.places[i];
        let spend = self.policy.chain(place.change).spend(place.index)?;
        if spend.output_script() != out.script {
            return Err(Error::ForeignInput);
        }
        if map
            .one(input::WITNESS_SCRIPT)?
            .is_some_and(|s| s != spend.script())
        {
            return Err(Error::ForeignInput);
        }
        self.amounts[i] = Some(out.amount);
        Ok(())
    }

    /// Check the outputs and the sums.
    pub fn finish(self) -> Result<Checked<'a>, Error> {
        self.finish_with(&|| ())
    }

    pub(crate) fn finish_with(self, tick: &dyn Fn()) -> Result<Checked<'a>, Error> {
        let n = self.inputs();
        let mut total_in = 0u64;
        for a in &self.amounts[..n] {
            total_in += a.ok_or(Error::PrevTxMissing)?;
        }
        let furthest = self.places[..n].iter().map(|p| p.index).max().unwrap_or(0);
        let mut outputs = [None; MAX_OUTPUTS];
        let (mut total_out, mut leaving) = (0u64, 0u64);
        for (i, o) in self.psbt.tx.outputs().iter().enumerate() {
            if o.amount > MAX_MONEY {
                return Err(Error::Amount);
            }
            total_out += o.amount;
            tick();
            let address = Address::from_script(o.script, self.policy.network())
                .ok_or(Error::UnknownOutput)?;
            let destination =
                match own_place(&self.psbt.outputs[i], output::DERIVATION, self.policy) {
                    // The PSBT only says where to look.  What counts is that the
                    // registered keys give this very script.
                    Some(p)
                        if self.policy.chain(p.change).spend(p.index)?.output_script()[..]
                            == *o.script =>
                    {
                        if p.change && p.index <= furthest.saturating_add(MAX_CHANGE_GAP) {
                            Destination::Change
                        } else {
                            Destination::OwnWallet
                        }
                    }
                    _ => Destination::Payment,
                };
            if destination == Destination::Payment {
                leaving += o.amount;
            }
            outputs[i] = Some(Output {
                destination,
                amount: o.amount,
                address,
            });
        }
        let fee = total_in.checked_sub(total_out).ok_or(Error::Amount)?;
        Ok(Checked {
            review: self,
            outputs,
            fee,
            leaving: leaving + fee,
        })
    }
}

/// Where in the wallet a map says its script is, by our own key's record.
fn own_place(map: &Map<'_>, kind: usize, policy: &Policy) -> Option<Place> {
    map.all(kind).find_map(|(_, value)| {
        let mut r = Reader(value);
        if r.array::<4>().ok()? != policy.own() {
            return None;
        }
        for step in ACCOUNT_PATH {
            if r.u32().ok()? != step {
                return None;
            }
        }
        let change = match r.u32().ok()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let index = r.u32().ok()?;
        r.end().ok()?;
        (index >> 31 == 0).then_some(Place { change, index })
    })
}

/// A transaction that passed every check.  Show it, then sign it.
pub struct Checked<'a> {
    review: Review<'a>,
    outputs: [Option<Output>; MAX_OUTPUTS],
    fee: u64,
    leaving: u64,
}

impl Checked<'_> {
    /// Every output, in order.
    pub fn outputs(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().flatten()
    }
    /// The network fee, in satoshi.
    pub fn fee(&self) -> u64 {
        self.fee
    }
    /// Payments to others plus the fee.
    pub fn leaving(&self) -> u64 {
        self.leaving
    }
    /// The lock time if it has an effect, and whether it is a date.
    pub fn lock_time(&self) -> Option<(u32, bool)> {
        let tx = &self.review.psbt.tx;
        let active = tx.lock_time != 0 && tx.inputs().iter().any(|i| i.sequence != u32::MAX);
        active.then_some((tx.lock_time, tx.lock_time >= LOCK_TIME_IS_DATE))
    }
    pub fn inputs(&self) -> usize {
        self.review.inputs()
    }

    /// What to sign for input `i` (BIP 143, SIGHASH_ALL).  Only after the
    /// user approved what this value showed.
    pub fn sign_input(&self, i: usize) -> Result<SignInput, Error> {
        let tx = &self.review.psbt.tx;
        let txin = tx.inputs().get(i).ok_or(Error::Malformed)?;
        let amount = self.review.amounts[i].ok_or(Error::PrevTxMissing)?;
        let place = self.review.places[i];
        let spend = self.review.policy.chain(place.change).spend(place.index)?;
        let twice = |h: Sha256| Sha256::digest(h.finalize());
        let (mut points, mut sequences) = (Sha256::new(), Sha256::new());
        for t in tx.inputs() {
            points.update(t.outpoint);
            sequences.update(t.sequence.to_le_bytes());
        }
        let script = spend.script();
        let mut h = Sha256::new();
        h.update(tx.version.to_le_bytes());
        h.update(twice(points));
        h.update(twice(sequences));
        h.update(txin.outpoint);
        // At most 173 bytes, so its length is one byte.
        h.update([script.len() as u8]);
        h.update(script);
        h.update(amount.to_le_bytes());
        h.update(txin.sequence.to_le_bytes());
        h.update(sha256d(tx.raw_outputs));
        h.update(tx.lock_time.to_le_bytes());
        h.update(1u32.to_le_bytes());
        Ok(SignInput {
            change: place.change,
            index: place.index,
            key: spend.own_key,
            hash: twice(h).into(),
        })
    }
}
