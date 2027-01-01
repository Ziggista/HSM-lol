//! Hiding the loader: the chip counts its "hide protection level" up, never
//! down before a reset.  From level 2 on the loader's sectors can't be read,
//! written or run (RM0477, 4.5.1).  The firmware runs at level 3, and the
//! hidden key it gets there is another one than the loader's.

const HDPLCR: *mut u32 = 0x5800_0410 as *mut u32;
const HDPLSR: *const u32 = 0x5800_0414 as *const u32;
const UP: u32 = 0x6A;
const LEVEL_3: u32 = 0x6F;

/// Start the image whose vector table is at `vectors`.
///
/// Runs from RAM, and calls nothing, because the sectors it came from are
/// gone from its first lines on.
///
/// # Safety
/// `vectors` must be the vector table of a checked image, and interrupts
/// must be off.
#[inline(never)]
#[link_section = ".data.ramfunc.leave"]
pub unsafe fn leave(vectors: u32, must_hide: bool) -> ! {
    core::arch::asm!(
        "str {up}, [{cr}]",
        "dsb",
        "str {up}, [{cr}]",
        "dsb",
        "isb",
        "ldr {t}, [{sr}]",
        "uxtb {t}, {t}",
        "cmp {t}, {top}",
        "beq 2f",
        "cbz {must}, 2f",
        // Never start an image that could read or change the loader.
        "1: str {key}, [{aircr}]",
        "dsb",
        "b 1b",
        "2: str {v}, [{vtor}]",
        "dsb",
        "ldr {t}, [{v}]",
        "ldr {v}, [{v}, #4]",
        "msr MSP, {t}",
        "isb",
        "cpsie i",
        "bx {v}",
        up = in(reg) UP,
        cr = in(reg) HDPLCR,
        sr = in(reg) HDPLSR,
        t = in(reg) 0,
        top = in(reg) LEVEL_3,
        must = in(reg) must_hide as u32,
        key = in(reg) 0x05FA_0004u32,
        aircr = in(reg) 0xE000_ED0Cu32,
        vtor = in(reg) 0xE000_ED08u32,
        v = in(reg) vectors,
        options(noreturn)
    )
}
