//! From the loader to the program's own start.

use crate::{copy, layout, load, mpu};

extern "Rust" {
    /// From the program: before its variables are used.  It has none yet.
    fn inside_memory_on();
}

/// The first thing that runs.
///
/// # Safety
/// For the vector table.
#[no_mangle]
unsafe extern "C" fn inside_start() -> ! {
    // The floating point unit: the ways between pieces save its registers.
    (0xE000_ED88 as *mut u32).write_volatile(0xF << 20);
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    let l = layout();
    mpu::protect(l.base, l.window);
    inside_memory_on();
    let mut c = l.clears;
    while (*c)[1] != 0 {
        let [at, len] = *c;
        let mut i = 0;
        while i < len {
            ((at + i) as *mut u32).write_volatile(0);
            i += 4;
        }
        c = c.add(1);
    }
    let mut c = l.copies;
    while (*c)[2] != 0 {
        copy((*c)[1], (*c)[0], (*c)[2]);
        c = c.add(1);
    }
    load::init();
    let main: extern "C" fn() -> ! = core::mem::transmute(l.entry as usize);
    main()
}
