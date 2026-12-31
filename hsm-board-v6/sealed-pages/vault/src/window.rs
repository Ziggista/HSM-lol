//! Explicit paging, for a chip with no address translation: the program asks for a page and gets a reference to a
//! frame inside the chip. The borrow keeps it from holding a frame that may be reused.
use crate::{Cipher, Outside, Refused, Vault};
use zeroize::Zeroize;

pub(crate) struct Frame<const P: usize> {
    page: usize,
    used: u64,
    dirty: bool,
    pub(crate) bytes: [u8; P],
}
const EMPTY: usize = usize::MAX;

/// F frames inside the chip over a vault of N pages. The page that was used longest ago gives way.
pub struct Window<C, O, const N: usize, const P: usize, const F: usize> {
    vault: Vault<C, O, N, P>,
    pub(crate) frames: [Frame<P>; F],
    clock: u64,
}
impl<C: Cipher, O: Outside, const N: usize, const P: usize, const F: usize> Window<C, O, N, P, F> {
    pub const fn new(vault: Vault<C, O, N, P>) -> Self {
        const { assert!(F >= 2) };
        Self { vault, frames: [const { Frame { page: EMPTY, used: 0, dirty: false, bytes: [0; P] } }; F], clock: 0 }
    }
    /// The frame that holds the page, brought in if need be. The frame `keep` stays as it is.
    fn frame(&mut self, page: usize, keep: usize) -> Result<usize, Refused> {
        assert!(page < N);
        self.clock += 1;
        if let Some(f) = self.frames.iter().position(|f| f.page == page) {
            self.frames[f].used = self.clock;
            return Ok(f);
        }
        let f = (0..F).filter(|&f| f != keep).min_by_key(|&f| self.frames[f].used).unwrap();
        let frame = &mut self.frames[f];
        if frame.dirty {
            self.vault.seal(frame.page, &mut frame.bytes)?;
        }
        // The frame holds no page until the new one has passed its test.
        (frame.page, frame.dirty) = (EMPTY, false);
        if let Err(e) = self.vault.open(page, &mut frame.bytes) {
            self.end();
            return Err(e);
        }
        (frame.page, frame.used) = (page, self.clock);
        Ok(f)
    }
    pub fn get(&mut self, page: usize) -> Result<&[u8; P], Refused> {
        let f = self.frame(page, F)?;
        Ok(&self.frames[f].bytes)
    }
    pub fn get_mut(&mut self, page: usize) -> Result<&mut [u8; P], Refused> {
        let f = self.frame(page, F)?;
        self.frames[f].dirty = true;
        Ok(&mut self.frames[f].bytes)
    }
    /// One page to read and another to write, as for a step "out += in".
    pub fn both(&mut self, read: usize, write: usize) -> Result<(&[u8; P], &mut [u8; P]), Refused> {
        assert!(read != write);
        let r = self.frame(read, F)?;
        let w = self.frame(write, r)?;
        self.frames[w].dirty = true;
        let [a, b] = self.frames.get_disjoint_mut([r, w]).unwrap();
        Ok((&a.bytes, &mut b.bytes))
    }
    /// Forgets a page, with no write outside.
    pub fn discard(&mut self, page: usize) {
        self.vault.discard(page);
        for f in &mut self.frames {
            if f.page == page {
                f.bytes.zeroize();
                (f.page, f.used, f.dirty) = (EMPTY, 0, false);
            }
        }
    }
    /// Ends the session, and wipes every frame.
    pub fn end(&mut self) {
        self.vault.end();
        for f in &mut self.frames {
            f.bytes.zeroize();
            (f.page, f.used, f.dirty) = (EMPTY, 0, false);
        }
    }
    pub fn vault(&mut self) -> &mut Vault<C, O, N, P> {
        &mut self.vault
    }
}
