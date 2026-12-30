//! One wallet and one PSBT, received in pieces.

use crate::{
    review::Amounts,
    tx::{PrevTx, MAX_INPUTS},
    Checked, Error, Policy, Review,
};

/// The largest PSBT, without earlier transactions that come separately.
pub const MAX_PSBT: usize = 32 * 1024;

/// What a device remembers between messages.  The steps are: a wallet, a PSBT
/// ([`Self::begin`], [`Self::push`]), the earlier transactions it is missing
/// ([`Self::missing`], [`Self::prev_begin`], [`Self::prev_push`],
/// [`Self::prev_end`]) and [`Self::check`].
///
/// Nothing here is secret.
pub struct Session {
    wallet: Option<Policy>,
    psbt: [u8; MAX_PSBT],
    have: usize,
    want: usize,
    proven: Amounts,
    prev: Option<(usize, PrevTx)>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub const fn new() -> Self {
        Self {
            wallet: None,
            psbt: [0; MAX_PSBT],
            have: 0,
            want: 0,
            proven: [None; MAX_INPUTS],
            prev: None,
        }
    }

    /// Start again.
    pub fn clear(&mut self) {
        self.wallet = None;
        self.drop_psbt();
    }

    /// Forget the PSBT, but not the wallet.
    pub fn drop_psbt(&mut self) {
        self.have = 0;
        self.want = 0;
        self.proven = [None; MAX_INPUTS];
        self.prev = None;
    }

    /// Use this wallet from now on.  The caller had it approved.
    pub fn set_wallet(&mut self, wallet: Policy) {
        self.drop_psbt();
        self.wallet = Some(wallet);
    }

    pub fn wallet(&self) -> Option<&Policy> {
        self.wallet.as_ref()
    }

    /// Announce a PSBT of `len` bytes, instead of any earlier one.
    pub fn begin(&mut self, len: usize) -> Result<(), Error> {
        self.drop_psbt();
        if self.wallet.is_none() {
            return Err(Error::OutOfOrder);
        }
        if len == 0 {
            return Err(Error::Malformed);
        }
        if len > MAX_PSBT {
            return Err(Error::TooLarge);
        }
        self.want = len;
        Ok(())
    }

    /// The next piece of the PSBT.
    pub fn push(&mut self, piece: &[u8]) -> Result<(), Error> {
        let end = self.have + piece.len();
        if end > self.want || piece.is_empty() {
            self.drop_psbt();
            return Err(Error::OutOfOrder);
        }
        self.psbt[self.have..end].copy_from_slice(piece);
        self.have = end;
        Ok(())
    }

    fn open(&self, tick: &dyn Fn()) -> Result<Review<'_>, Error> {
        let wallet = self.wallet.as_ref().ok_or(Error::OutOfOrder)?;
        if self.want == 0 || self.have != self.want {
            return Err(Error::OutOfOrder);
        }
        Review::resume(&self.psbt[..self.have], wallet, &self.proven, tick)
    }

    /// The first input whose earlier transaction is still to come.
    pub fn missing(&mut self, tick: &dyn Fn()) -> Result<Option<usize>, Error> {
        let review = self.open(tick)?;
        let (missing, proven) = (review.missing(), *review.amounts());
        self.proven = proven;
        Ok(missing)
    }

    /// Start reading the earlier transaction of input `i`.
    pub fn prev_begin(&mut self, i: usize) -> Result<(), Error> {
        self.prev = None;
        let reader = self.open(&|| ())?.prev(i).ok_or(Error::PrevTxMismatch)?;
        self.prev = Some((i, reader));
        Ok(())
    }

    pub fn prev_push(&mut self, piece: &[u8]) -> Result<(), Error> {
        let (i, mut reader) = self.prev.take().ok_or(Error::OutOfOrder)?;
        reader.update(piece)?;
        self.prev = Some((i, reader));
        Ok(())
    }

    /// The earlier transaction is complete: check it.
    pub fn prev_end(&mut self) -> Result<(), Error> {
        let (i, reader) = self.prev.take().ok_or(Error::OutOfOrder)?;
        let mut review = self.open(&|| ())?;
        review.add_prev(i, reader)?;
        let proven = *review.amounts();
        self.proven = proven;
        Ok(())
    }

    /// Every check on the whole transaction.  `tick` is called between the
    /// slow steps.
    pub fn check(&self, tick: &dyn Fn()) -> Result<Checked<'_>, Error> {
        self.open(tick)?.finish_with(tick)
    }
}
