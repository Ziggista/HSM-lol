//! The firmware is too large for the memory inside the chip, and the memory
//! outside can be changed by someone with probes.  So nothing runs from
//! there, and nothing is read from there unchecked: the program is cut into
//! pieces (`../inside.py`, after the linker), and this part, which always
//! stays inside, copies a piece in when something calls it, hashes the copy,
//! and runs it only if the hash is the one in its table.
//!
//! - **Code** runs only from the code memory inside (ITCM).  The start of it
//!   holds the core: this file, the tables, and what is used all the time.
//!   The rest is the work area, where pieces replace each other.  Each piece
//!   has one fixed place there.  A call from one piece to another goes
//!   through a few instructions in the core ([`enter`](inside_enter)), which
//!   also note where to come back to, because the caller's piece may be gone
//!   by then ([`leave`](inside_leave)).
//! - **Constants** outside are closed to the processor.  A read there stops
//!   in the fault handler, which does it instead, from a checked copy
//!   ([`serve`]).
//! - **Interrupts** put back the pieces they replaced ([`inside_isr`]).
//!
//! The loader has copied the core inside and checked it there, with the
//! image's signature; the tables in it vouch for everything else.
//!
//! A piece that doesn't fit its hash is tried again, in case it was noise on
//! the wires, and then the chip starts again ([`refused`]).
#![no_std]
#![allow(static_mut_refs)] // one processor; every use says what keeps others out

pub mod load;
pub mod mpu;
pub mod serve;
mod sha256;
pub mod start;

/// What `inside.py` leaves for this code, in the core.  All addresses are
/// the processor's.
#[repr(C)]
pub struct Layout {
    /// The code memory; the image's first bytes are at its start.
    pub base: u32,
    /// Where the work area starts.
    pub work: u32,
    /// The image outside.
    pub window: u32,
    pub pieces: *const Piece,
    /// Constants outside: whole pages from `cold` on, with a hash each.
    pub cold: u32,
    pub pages: u32,
    pub page_hashes: *const Hash,
    /// Variables with a first value: to, from, bytes.  Ends with zeros.
    pub copies: *const [u32; 3],
    /// Memory to clear: from, bytes.  Ends with zeros.
    pub clears: *const [u32; 2],
    /// The linker's own entry point.
    pub entry: u32,
}

pub type Hash = [u32; 8];

#[repr(C)]
pub struct Piece {
    /// Outside, where it runs, and its length in bytes, a multiple of 4.
    pub from: u32,
    pub at: u32,
    pub len: u32,
    pub hash: Hash,
}

extern "C" {
    #[link_name = "__inside_layout"]
    static LAYOUT: Layout;
}

#[inline(always)]
pub fn layout() -> &'static Layout {
    // SAFETY: `inside.py` puts it there; an image without it doesn't start.
    unsafe { &*core::hint::black_box(core::ptr::addr_of!(LAYOUT)) }
}

/// Of the code memory, and of a page of constants.
pub const SIZE: u32 = 192 << 10;
pub const PAGE: u32 = 1 << 10;

extern "Rust" {
    /// From the program: say why, and start again.  0: a piece of code,
    /// 1: constants, 2: no room for the notes.
    fn inside_refused(why: u32) -> !;
}

#[cold]
pub(crate) fn refused(why: u32) -> ! {
    // SAFETY: a plain function.
    unsafe { inside_refused(why) }
}

/// Copy whole words from outside, or within the chip.
///
/// # Safety
/// Both must be open to the processor, and aligned.
pub(crate) unsafe fn copy(from: u32, to: u32, len: u32) {
    let (from, to) = (from as *const u32, to as *mut u32);
    let mut i = 0;
    while i < len as usize / 4 {
        to.add(i).write_volatile(from.add(i).read_volatile());
        i += 1;
    }
}

/// Copy a part of the image outside as it is, **unchecked**, for code that
/// looks at the image as a whole and decides by its signature.  Reading it
/// in the usual way gives the same, a few bytes at a time ([`serve`]).
pub fn read_outside(from: &[u8], to: &mut [u8]) {
    for (from, to) in from.chunks(PAGE as usize).zip(to.chunks_mut(PAGE as usize)) {
        cortex_m::interrupt::free(|_| {
            // SAFETY: nothing interrupts it, and nothing is written there.
            unsafe { mpu::open(false, || to.copy_from_slice(&from[..to.len()])) }
        });
    }
}

/// For a program that is about to end and wants to say why, from inside the
/// fault handler, where no reads can be caught: no memory protection.
/// Nothing it then reads from the image outside is checked.
///
/// # Safety
/// The caller never goes back to what it did.
#[inline(always)]
pub unsafe fn open_all() {
    cortex_m::asm::dsb();
    (*cortex_m::peripheral::MPU::PTR).ctrl.write(0);
    cortex_m::asm::isb();
}
