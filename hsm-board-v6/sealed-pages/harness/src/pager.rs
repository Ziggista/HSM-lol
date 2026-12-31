//! Puts a program's large heap blocks in sealed pages, on a PC, without changing the program.
//!
//! The PC's memory unit stands in for changes to the signer's code: every page of the arena is out of reach except
//! those in the window. Touching another one raises a signal, whose handler seals the page that came in first and
//! opens the wanted one. The family 6 chip can't do this, because its core has no address translation; there the code
//! has to ask for pages itself (`vault::Window`). What this shows is that the real signer runs with only the window in
//! plain, how often pages move, and what the signer does when a page is tampered with.
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use vault::{Outside, Software, TAG, Vault};

pub const PAGE: usize = 4096;
/// 4 MB, the room that the architecture gives sealed pages.
pub const PAGES: usize = 1024;
/// Smaller blocks stay inside the chip, and are counted.
const SMALL: usize = 512;

/// What the attacker outside the chip does at the chosen read of a page.
#[derive(Clone, Copy, PartialEq)]
pub enum Attack {
    None,
    /// Changes one bit.
    Flip,
    /// Gives an earlier version of the page.
    Replay,
    /// Gives the newest version of another page.
    Swap,
}
/// The outside memory, with its attacker.
struct Ram {
    now: Vec<u8>,
    /// The version of each page before the newest.
    before: Vec<u8>,
    versions: Vec<u8>,
    attack: Attack,
    armed: bool,
    hit: Option<usize>,
}
const SLOT: usize = PAGE + TAG;
impl Outside for Ram {
    fn write(&mut self, at: usize, data: &[u8]) {
        if at.is_multiple_of(SLOT) && self.attack == Attack::Replay {
            self.before[at..at + SLOT].copy_from_slice(&self.now[at..at + SLOT]);
        }
        if at.is_multiple_of(SLOT) {
            self.versions[at / SLOT] = self.versions[at / SLOT].saturating_add(1);
        }
        self.now[at..at + data.len()].copy_from_slice(data);
    }
    fn read(&mut self, at: usize, out: &mut [u8]) {
        let page = at / SLOT;
        if at.is_multiple_of(SLOT) && self.armed && self.hit.is_none() {
            let other = (0..PAGES).find(|&p| p != page && self.versions[p] > 0);
            let able = match self.attack {
                Attack::Replay => self.versions[page] > 1,
                Attack::Swap => other.is_some(),
                _ => true,
            };
            if able && self.attack != Attack::None {
                self.hit = Some(page);
                match self.attack {
                    Attack::Flip => self.now[at + 1234] ^= 4,
                    Attack::Replay => self.now[at..at + SLOT].copy_from_slice(&self.before[at..at + SLOT]),
                    Attack::Swap => self.now.copy_within(other.unwrap() * SLOT..(other.unwrap() + 1) * SLOT, at),
                    Attack::None => {}
                }
            }
        }
        out.copy_from_slice(&self.now[at..at + out.len()]);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Count {
    pub seals: usize,
    pub opens: usize,
    /// Pages that came into the window empty, with nothing to open.
    pub fresh: usize,
    /// A running hash of which pages were touched, in what order, and how.
    pub trace: u64,
}
struct Pager {
    base: usize,
    vault: Vault<Software, Ram, PAGES, PAGE>,
    window: VecDeque<usize>,
    frames: usize,
    dirty: [bool; PAGES],
    /// The handler's one frame for sealing and opening.
    staging: [u8; PAGE],
    /// Free ranges of the arena by start. It lives in the PC's own heap, as bookkeeping inside the chip would.
    free: BTreeMap<usize, usize>,
    count: Count,
}
static mut PAGER: Option<Pager> = None;
/// Whether allocations go to the arena now.
static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static LARGE: AtomicUsize = AtomicUsize::new(0);
static LARGE_PEAK: AtomicUsize = AtomicUsize::new(0);
static LITTLE: AtomicUsize = AtomicUsize::new(0);
static LITTLE_PEAK: AtomicUsize = AtomicUsize::new(0);

/// The pager. The harness has one thread, and the handler runs only while that thread touches the arena, which no code
/// in this file does while it holds the reference.
#[allow(static_mut_refs)]
fn pager() -> &'static mut Pager {
    unsafe { PAGER.as_mut().unwrap() }
}

fn protect(at: usize, how: i32) {
    if unsafe { libc::mprotect(at as *mut _, PAGE, how) } != 0 {
        die("mprotect failed");
    }
}
/// Ends the process from a handler, where nothing else is safe.
fn die(why: &str) -> ! {
    unsafe {
        libc::write(2, why.as_ptr().cast(), why.len());
        libc::write(2, b"\n".as_ptr().cast(), 1);
        libc::_exit(3)
    }
}

impl Pager {
    fn wipe(&mut self, page: usize) {
        let at = self.base + page * PAGE;
        protect(at, libc::PROT_READ | libc::PROT_WRITE);
        unsafe { std::ptr::write_bytes(at as *mut u8, 0, PAGE) };
        protect(at, libc::PROT_NONE);
    }
    fn evict(&mut self) {
        let page = self.window.pop_front().unwrap();
        if self.dirty[page] {
            let at = (self.base + page * PAGE) as *const u8;
            unsafe { std::ptr::copy_nonoverlapping(at, self.staging.as_mut_ptr(), PAGE) };
            if self.vault.seal(page, &mut self.staging).is_err() {
                die("sealing refused");
            }
            self.count.seals += 1;
            self.dirty[page] = false;
        }
        self.wipe(page);
    }
    fn fault(&mut self, page: usize, write: bool) {
        self.count.trace =
            (self.count.trace ^ (page * 2 + usize::from(write)) as u64).wrapping_mul(0x100000001b3).rotate_left(23);
        let at = self.base + page * PAGE;
        if self.window.contains(&page) {
            // In the window for reading, and now written.
            self.dirty[page] = true;
            return protect(at, libc::PROT_READ | libc::PROT_WRITE);
        }
        if self.window.len() == self.frames {
            self.evict();
        }
        if self.vault.holds(page) { self.count.opens += 1 } else { self.count.fresh += 1 }
        if self.vault.open(page, &mut self.staging).is_err() {
            die("REFUSED: a sealed page failed its test");
        }
        protect(at, libc::PROT_READ | libc::PROT_WRITE);
        unsafe { std::ptr::copy_nonoverlapping(self.staging.as_ptr(), at as *mut u8, PAGE) };
        self.staging.fill(0);
        self.window.push_back(page);
        self.dirty[page] = write;
        if !write {
            protect(at, libc::PROT_READ);
        }
    }
    /// Forgets the pages that lie wholly inside a block, at its start and its end.
    fn forget(&mut self, at: usize, len: usize) {
        for page in (at - self.base).div_ceil(PAGE)..(at + len - self.base) / PAGE {
            if let Some(m) = self.window.iter().position(|&p| p == page) {
                self.window.remove(m);
                self.wipe(page);
            }
            self.dirty[page] = false;
            self.vault.discard(page);
        }
    }
}

extern "C" fn handler(_: i32, info: *mut libc::siginfo_t, context: *mut libc::c_void) {
    let (at, base) = (unsafe { (*info).si_addr() } as usize, BASE.load(Relaxed));
    if at < base || at >= base + PAGES * PAGE {
        die("a fault outside the arena");
    }
    // Bit 1 of the page-fault code says whether it was a write (x86-64).
    let error = unsafe { (*context.cast::<libc::ucontext_t>()).uc_mcontext.gregs[libc::REG_ERR as usize] };
    pager().fault((at - base) / PAGE, error & 2 != 0);
}

/// Sets up the arena, with a window of so many pages.
pub fn start(frames: usize, key: &[u8; 32], attack: Attack) {
    unsafe {
        let base = libc::mmap(
            std::ptr::null_mut(),
            PAGES * PAGE,
            libc::PROT_NONE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        );
        assert!(base != libc::MAP_FAILED);
        BASE.store(base as usize, Relaxed);
        let stack = libc::stack_t { ss_sp: libc::malloc(1 << 18), ss_flags: 0, ss_size: 1 << 18 };
        assert!(libc::sigaltstack(&stack, std::ptr::null_mut()) == 0);
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
        assert!(libc::sigaction(libc::SIGSEGV, &action, std::ptr::null_mut()) == 0);
        let room = vec![0; PAGES * SLOT];
        let ram =
            Ram { before: room.clone(), now: room, versions: vec![0; PAGES], attack, armed: false, hit: None };
        PAGER = Some(Pager {
            base: base as usize,
            vault: Vault::new(Software::new(key), ram),
            window: VecDeque::with_capacity(frames + 1),
            frames,
            dirty: [false; PAGES],
            staging: [0; PAGE],
            free: BTreeMap::from([(base as usize, PAGES * PAGE)]),
            count: Count::default(),
        });
    }
}

pub struct Report<T> {
    pub value: T,
    pub count: Count,
    pub large_peak: usize,
    pub small_peak: usize,
}
/// Runs a step of the signer with its heap in sealed pages.
pub fn sealed<T>(f: impl FnOnce() -> T) -> Report<T> {
    pager().count = Count::default();
    LARGE_PEAK.store(LARGE.load(Relaxed), Relaxed);
    LITTLE_PEAK.store(LITTLE.load(Relaxed), Relaxed);
    ON.store(true, Relaxed);
    let value = f();
    ON.store(false, Relaxed);
    Report {
        value,
        count: pager().count,
        large_peak: LARGE_PEAK.load(Relaxed),
        small_peak: LITTLE_PEAK.load(Relaxed),
    }
}
/// Lets the attacker act from now on.
pub fn arm() {
    pager().vault.outside().armed = true;
}
/// The page that the attacker changed.
pub fn hit() -> Option<usize> {
    pager().vault.outside().hit
}
/// Sends large blocks of the signer to the arena, and all else to the PC's heap.
pub struct Heap;
fn grow(now: &AtomicUsize, peak: &AtomicUsize, len: usize) {
    peak.fetch_max(now.fetch_add(len, Relaxed) + len, Relaxed);
}
/// The bytes and alignment that a block takes in the arena: whole pages for a block of a page or more.
fn shape(len: usize) -> (usize, usize) {
    if len >= PAGE { (len.next_multiple_of(PAGE), PAGE) } else { (len.next_multiple_of(64), 64) }
}
// SAFETY: blocks from the arena come from disjoint free ranges; the rest goes to System unchanged.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if !ON.load(Relaxed) {
            return unsafe { System.alloc(l) };
        }
        if l.size() < SMALL {
            grow(&LITTLE, &LITTLE_PEAK, l.size());
            return unsafe { System.alloc(l) };
        }
        ON.store(false, Relaxed);
        let (len, align) = shape(l.size());
        assert!(l.align() <= 64);
        let p = pager();
        let found = p.free.iter().map(|(&at, &size)| (at, size, at.next_multiple_of(align)));
        let mut found = found.filter(|&(at, size, first)| first + len <= at + size);
        let Some((at, size, first)) = found.next() else { die("the arena is full") };
        drop(found);
        p.free.remove(&at);
        if first > at {
            p.free.insert(at, first - at);
        }
        if first + len < at + size {
            p.free.insert(first + len, at + size - first - len);
        }
        p.forget(first, len);
        grow(&LARGE, &LARGE_PEAK, len);
        ON.store(true, Relaxed);
        first as *mut u8
    }
    unsafe fn dealloc(&self, at: *mut u8, l: Layout) {
        let (base, a) = (BASE.load(Relaxed), at as usize);
        if base == 0 || a < base || a >= base + PAGES * PAGE {
            if ON.load(Relaxed) {
                LITTLE.fetch_sub(l.size().min(LITTLE.load(Relaxed)), Relaxed);
            }
            return unsafe { System.dealloc(at, l) };
        }
        let on = ON.swap(false, Relaxed);
        let (mut first, mut len) = (a, shape(l.size()).0);
        let p = pager();
        p.forget(first, len);
        LARGE.fetch_sub(len, Relaxed);
        if let Some(size) = p.free.remove(&(first + len)) {
            len += size;
        }
        if let Some((&before, &size)) = p.free.range(..first).next_back()
            && before + size == first
        {
            p.free.remove(&before);
            (first, len) = (before, size + len);
        }
        p.free.insert(first, len);
        ON.store(on, Relaxed);
    }
}
