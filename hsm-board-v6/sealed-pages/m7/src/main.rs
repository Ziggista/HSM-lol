//! The vault on an emulated Cortex-M7, with software AES: explicit paging of nonce-sized data, and the instructions
//! that one page takes. The emulator counts instructions, not time.
#![no_std]
#![no_main]
use cortex_m_semihosting::{debug, hprintln};
use vault::{Outside, Software, Vault, Window};

/// The memory chip, reached by address.
struct Psram(usize);
impl Outside for Psram {
    fn read(&mut self, at: usize, out: &mut [u8]) {
        for (i, x) in out.iter_mut().enumerate() {
            // SAFETY: the vault keeps inside its room, which the board has at this address and nothing else uses.
            *x = unsafe { ((self.0 + at + i) as *const u8).read_volatile() };
        }
    }
    fn write(&mut self, at: usize, data: &[u8]) {
        for (i, x) in data.iter().enumerate() {
            // SAFETY: as above.
            unsafe { ((self.0 + at + i) as *mut u8).write_volatile(*x) };
        }
    }
}
const PSRAM: usize = 0x6000_0000;

/// The board's first CMSDK timer counts down at 25 MHz. QEMU runs one instruction for each nanosecond of its time.
const TIMER: *mut u32 = 0x4000_0000 as *mut u32;
fn instructions(f: impl FnOnce()) -> u32 {
    // SAFETY: the timer's value register.
    let now = || unsafe { TIMER.add(1).read_volatile() };
    let start = now();
    f();
    (start - now()) * 40
}

fn cost<const P: usize>() {
    let mut v: Vault<_, _, 8, P> = Vault::new(Software::new(&[7; 32]), Psram(PSRAM));
    let mut page = [1; P];
    let seal = instructions(|| (0..8).for_each(|n| v.seal(n, &mut page).unwrap())) / 8;
    let open = instructions(|| (0..8).for_each(|n| v.open(n, &mut page).unwrap())) / 8;
    hprintln!("{} byte page: seal {} instructions, open {}", P, seal, open);
}

/// 35 nonces of 15 polynomials, as 3 of 5 with ML-DSA-87 has: write them all, then add up each one.
const PAGES: usize = 35 * 4;
const FRAMES: usize = 4;
fn nonces() {
    let mut w: Window<_, _, PAGES, 4096, FRAMES> = Window::new(Vault::new(Software::new(&[9; 32]), Psram(PSRAM)));
    let word = |n: usize, i: usize| (n * 0x9e37 + i * 0x79b9) as u32;
    for n in 0..PAGES {
        for (i, x) in w.get_mut(n).unwrap().chunks_exact_mut(4).enumerate() {
            x.copy_from_slice(&word(n, i).to_le_bytes());
        }
    }
    for n in 0..PAGES {
        let page = w.get(n).unwrap();
        for (i, x) in page.chunks_exact(4).enumerate() {
            assert!(x == word(n, i).to_le_bytes());
        }
    }
    hprintln!("{} KiB of nonces went out and back through {} KiB inside", PAGES * 4, FRAMES * 4);
    // SAFETY: a byte in the vault's room.
    unsafe { ((PSRAM + 5000) as *mut u8).write_volatile(!((PSRAM + 5000) as *const u8).read_volatile()) };
    assert!(w.get(1).is_err() && w.get(PAGES - 1).is_err());
    hprintln!("a changed byte was refused, and the window was wiped");
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: the timer registers of the board.
    unsafe {
        TIMER.add(2).write_volatile(u32::MAX);
        TIMER.add(1).write_volatile(u32::MAX);
        TIMER.write_volatile(1);
    }
    cost::<1024>();
    cost::<2048>();
    cost::<4096>();
    nonces();
    hprintln!("done");
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    hprintln!("{}", info);
    debug::exit(debug::EXIT_FAILURE);
    loop {}
}
