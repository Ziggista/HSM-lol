//! Bounds-checked reading of Bitcoin's wire format.

use crate::Error;

#[derive(Clone, Copy)]
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if n > self.0.len() {
            return Err(Error::Malformed);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Malformed)
    }
    pub fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    /// A compact size, in its shortest form only.
    pub fn size(&mut self) -> Result<usize, Error> {
        let (v, min) = match self.array::<1>()?[0] {
            0xFD => (u64::from(u16::from_le_bytes(self.array()?)), 0xFD),
            0xFE => (u64::from(self.u32()?), 0x1_0000),
            0xFF => (self.u64()?, 0x1_0000_0000),
            b => (u64::from(b), 0),
        };
        if v < min {
            return Err(Error::Malformed);
        }
        usize::try_from(v).map_err(|_| Error::Malformed)
    }
    pub fn var(&mut self) -> Result<&'a [u8], Error> {
        let n = self.size()?;
        self.take(n)
    }
    pub fn end(&self) -> Result<(), Error> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Error::Malformed)
        }
    }
}
