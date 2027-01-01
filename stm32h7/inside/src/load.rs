//! Pieces of code: bring one in, and the ways in and out of them.

use crate::{copy, layout, mpu, refused, sha256};

/// The work area is handed out in units of 256 bytes (also in `inside.py`).
const UNIT: u32 = 256;
pub const UNITS: usize = (crate::SIZE / UNIT) as usize;
pub const PIECES: usize = 768;
/// "The piece" of functions in the core that call pieces themselves: the one
/// they were called from may be gone when they return, so they are called as
/// if they were in another piece.  It is always there.
const CORE: usize = PIECES - 1;
/// Calls from one piece to another that haven't come back yet.
const CALLS: usize = 256;
/// Pieces that interrupts have to put back.
const EVICTED: usize = 256;
const NONE: u16 = 0xFFFF;

// The assembly below uses these by name.
/// Is this piece in the work area, whole and checked?
#[no_mangle]
static mut INSIDE_UP: [u8; PIECES] = [0; PIECES];
/// Which piece a unit of the work area went to last.
#[no_mangle]
static mut INSIDE_OWN: [u16; UNITS] = [0; UNITS];
/// The newest entry of `INSIDE_CALLS`.
#[no_mangle]
static mut INSIDE_TOP: u32 = 0;
/// For each call, where to go back to: the place in the work area, and from
/// bit 18 on the piece that has to be there.
#[no_mangle]
static mut INSIDE_CALLS: [u32; CALLS] = [0; CALLS];
/// Counts up with each piece that comes in.
#[no_mangle]
static mut INSIDE_COUNT: u32 = 0;
/// `INSIDE_COUNT` when the running interrupt started; 0: none runs.
#[no_mangle]
static mut INSIDE_SINCE: u32 = 0;
/// How many entries of `BACK` are in use.
#[no_mangle]
static mut INSIDE_BACK: u32 = 0;
/// When a piece came in, by `INSIDE_COUNT`.
static mut CAME: [u32; PIECES] = [0; PIECES];
/// Pieces that the code below an interrupt still needs, and their `CAME`.
static mut BACK: [(u16, u32); EVICTED] = [(0, 0); EVICTED];

/// Bytes brought in and checked since the start, for tests and for tuning.
static mut INSIDE_BYTES: u32 = 0;

/// (pieces, bytes) brought in since the start.
pub fn counts() -> (u32, u32) {
    // SAFETY: two words, read whole.
    unsafe {
        (
            core::ptr::addr_of!(INSIDE_COUNT).read_volatile(),
            core::ptr::addr_of!(INSIDE_BYTES).read_volatile(),
        )
    }
}

/// Before anything else here; the variables are zero by then.
pub(crate) unsafe fn init() {
    for o in INSIDE_OWN.iter_mut() {
        *o = NONE;
    }
    INSIDE_UP[CORE] = 1;
    INSIDE_TOP = core::ptr::addr_of!(INSIDE_CALLS) as u32;
}

/// Bring `p` in.  Interrupts are off.
unsafe fn bring(p: usize) {
    let l = layout();
    let piece = &*l.pieces.add(p);
    let first = ((piece.at - l.work) / UNIT) as usize;
    let end = first + piece.len.div_ceil(UNIT) as usize;
    for u in first..end {
        let own = INSIDE_OWN.get_unchecked_mut(u);
        let old = *own as usize;
        *own = p as u16;
        if old < PIECES && *INSIDE_UP.get_unchecked(old) != 0 {
            *INSIDE_UP.get_unchecked_mut(old) = 0;
            let came = *CAME.get_unchecked(old);
            if came <= INSIDE_SINCE {
                let n = INSIDE_BACK as usize;
                if n >= EVICTED {
                    refused(2);
                }
                *BACK.get_unchecked_mut(n) = (old as u16, came);
                INSIDE_BACK = n as u32 + 1;
            }
        }
    }
    let mut tries = 0;
    loop {
        mpu::open(true, || copy(piece.from, piece.at, piece.len));
        // The copy, never the original: what was checked is what runs.
        if sha256::digest(piece.at, piece.len) == piece.hash {
            break;
        }
        tries += 1;
        if tries == 3 {
            refused(0);
        }
    }
    INSIDE_COUNT = INSIDE_COUNT.wrapping_add(1);
    INSIDE_BYTES = INSIDE_BYTES.wrapping_add(piece.len);
    *CAME.get_unchecked_mut(p) = INSIDE_COUNT;
    *INSIDE_UP.get_unchecked_mut(p) = 1;
}

/// For `inside_enter` and `inside_leave`.
#[no_mangle]
unsafe extern "C" fn inside_load(p: u32) {
    let on = cortex_m::register::primask::read().is_active();
    cortex_m::interrupt::disable();
    if *INSIDE_UP.get_unchecked(p as usize) == 0 {
        bring(p as usize);
    }
    if on {
        cortex_m::interrupt::enable();
    }
}

/// For `inside_isr`: put back what this interrupt replaced, down to entry
/// `to` of `BACK`.
#[no_mangle]
unsafe extern "C" fn inside_back(to: u32) {
    let on = cortex_m::register::primask::read().is_active();
    while INSIDE_BACK > to {
        cortex_m::interrupt::disable();
        let (p, came) = *BACK.get_unchecked(INSIDE_BACK as usize - 1);
        let p = p as usize;
        if *INSIDE_UP.get_unchecked(p) == 0 {
            // These never replace each other: they were in side by side.
            bring(p);
        }
        *CAME.get_unchecked_mut(p) = came;
        INSIDE_BACK -= 1;
        if on {
            cortex_m::interrupt::enable();
        }
    }
}

// A call to a function in another piece goes to an entry that `inside.py`
// makes for that function: its number into `ip`, then `inside_enter`.
// `__inside_functions` has a word for each: the place in the code memory
// (with the Thumb bit), and from bit 18 on the piece.  Functions in the core
// that call no piece in turn are called without all this.
//
// Nothing here may change a register that can hold an argument or a result,
// nor the flags: the compiler shares code between functions in ways that the
// usual rules for calls don't cover ("outlining").
// An interrupt may come anywhere; it leaves the work area and the notes as
// they were, and uses only entries above `INSIDE_TOP`.
core::arch::global_asm!(
    r#"
    .syntax unified
    .section .text.inside_enter,"ax",%progbits
    .global inside_enter
    .type inside_enter,%function
    .thumb_func
inside_enter:
    push {{r0-r5, ip, lr}}
    mrs r5, apsr
    ldr r4, =__inside_functions
    ldr r4, [r4, ip, lsl #2]
    ldr r0, =__inside_work
    subs r1, lr, r0
    ldr r0, =__inside_work_len
    cmp r1, r0
    bhs 1f                      // back to the core: that is always there
    lsrs r0, r1, #8
    ldr r2, =INSIDE_OWN
    ldrh r2, [r2, r0, lsl #1]
    orr r1, r1, r2, lsl #18
    ldr r3, =INSIDE_TOP
    ldr r0, [r3]
    adds r0, #4
    ldr r2, =INSIDE_CALLS + 4 * {calls} - 4
    cmp r0, r2
    bhi 4f
    str r0, [r3]                // first taken, then filled
    str r1, [r0]
    ldr r0, =inside_leave
    str r0, [sp, #28]
1:  lsrs r0, r4, #18
    ldr r1, =INSIDE_UP
    ldrb r1, [r1, r0]
    cbz r1, 3f
2:  bfc r4, #18, #14
    ldr r1, =__inside_base
    add r4, r1
    str r4, [sp, #24]
    msr apsr_nzcvq, r5
    pop {{r0-r5, ip, lr}}
    bx ip
3:  vpush {{s0-s15}}
    bl inside_load
    vpop {{s0-s15}}
    b 2b
4:  movs r0, #2
    bl inside_stop
    .ltorg

    .section .text.inside_leave,"ax",%progbits
    .global inside_leave
    .type inside_leave,%function
    .thumb_func
inside_leave:
    push {{r0-r5, ip, lr}}
    mrs r5, apsr
    ldr r3, =INSIDE_TOP
    ldr r2, [r3]
    ldr r4, [r2]
    subs r2, #4
    str r2, [r3]
    lsrs r0, r4, #18
    ldr r1, =INSIDE_UP
    ldrb r1, [r1, r0]
    cbz r1, 3f
2:  bfc r4, #18, #14
    ldr r1, =__inside_work
    add r4, r1
    str r4, [sp, #28]
    msr apsr_nzcvq, r5
    pop {{r0-r5, ip, pc}}
3:  vpush {{s0-s15}}
    bl inside_load
    vpop {{s0-s15}}
    b 2b
    .ltorg

    // All interrupts come here; `__inside_vectors` has their own handlers.
    .section .text.inside_isr,"ax",%progbits
    .global inside_isr
    .type inside_isr,%function
    .thumb_func
inside_isr:
    push {{r3-r7, lr}}
    ldr r4, =INSIDE_BACK
    ldr r5, [r4]
    ldr r6, =INSIDE_SINCE
    ldr r7, [r6]
    ldr r0, =INSIDE_COUNT
    ldr r0, [r0]
    str r0, [r6]
    mrs r0, ipsr
    ldr r1, =__inside_vectors
    ldr r0, [r1, r0, lsl #2]
    blx r0
    ldr r0, [r4]
    cmp r0, r5
    beq 1f
    mov r0, r5
    bl inside_back
1:  str r7, [r6]
    pop {{r3-r7, pc}}
    .ltorg
"#,
    calls = const CALLS,
);

#[no_mangle]
unsafe extern "C" fn inside_stop(why: u32) -> ! {
    refused(why)
}
