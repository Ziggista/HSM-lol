//! What the user sees and presses.
//!
//! Core 1, which runs the commands, writes a [`Page`] into a mailbox and
//! waits until core 0 says it has been drawn; only then do the buttons
//! count.  So a transaction can't be approved while its page is missing.
//!
//! NEXT (GPIO 19) goes to the next page.  On the last page APPROVE (GPIO 16)
//! agrees and NEXT refuses.  Every page needs its own press, seen from
//! released to down.

use core::fmt::Write as _;
use heapless::String;
use pico2hsm_wallet::{Checked, Destination, Network, Output, Policy};

/// Characters in a line of the 240 x 135 screen.
pub const COLUMNS: usize = 26;
pub const LINES: usize = 5;

/// This firmware can't tell that a screen is there (its data line goes one
/// way), only that nothing started to drive one.
pub const SW_NO_SCREEN: u16 = 0x6401;
/// How long each page waits for a press.
pub const PAGE_TIMEOUT_S: u64 = 60;

/// What the buttons do on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// NEXT goes on to page `.0 + 1` of `.1`.
    Next(u8, u8),
    /// The last page.
    Decide,
    /// Nothing is asked.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line([u8; COLUMNS]);

impl Line {
    const EMPTY: Self = Self([b' '; COLUMNS]);

    fn new(text: core::fmt::Arguments<'_>) -> Self {
        // Every text below fits; the display tests check it.
        let mut s: String<COLUMNS> = String::new();
        let fits = s.write_fmt(text).is_ok();
        debug_assert!(fits, "{text}");
        let mut line = Self::EMPTY;
        for (to, from) in line.0.iter_mut().zip(s.bytes()) {
            *to = from;
        }
        line
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap_or_default().trim_end()
    }
}

/// One screen full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: Line,
    pub lines: [Line; LINES],
    pub buttons: Buttons,
    /// Something the user should look at twice.
    pub warn: bool,
}

macro_rules! line {
    ($($arg:tt)*) => { Line::new(format_args!($($arg)*)) };
}

fn text(title: Line, lines: &[Line]) -> Page {
    let mut p = Page {
        title,
        lines: [Line::EMPTY; LINES],
        buttons: Buttons::None,
        warn: false,
    };
    for (to, from) in p.lines.iter_mut().zip(lines) {
        *to = *from;
    }
    p
}

/// Test coins have their own name, as in other wallets.
fn coins(satoshi: u64) -> Line {
    line!(
        "{}.{:08} tBTC",
        satoshi / 100_000_000,
        satoshi % 100_000_000
    )
}

/// An address in groups of four, five to a line, as people compare it.
fn address(address: &str) -> [Line; 4] {
    let mut out = [Line::EMPTY; 4];
    for (line, part) in out.iter_mut().zip(address.as_bytes().chunks(20)) {
        for (i, group) in part.chunks(4).enumerate() {
            line.0[i * 5..i * 5 + group.len()].copy_from_slice(group);
        }
    }
    out
}

fn network(wallet: &Policy) -> &'static str {
    match wallet.network() {
        Network::Test => "Testnet, test coins",
        Network::Regtest => "Regtest, test coins",
    }
}

/// The page shown when the screen starts.
pub fn hello() -> Page {
    text(
        line!("pico2hsm"),
        &[line!("Test coins only."), line!("The screen works.")],
    )
}

pub fn new_key(slot: u8) -> Page {
    text(
        line!("NEW WALLET KEY"),
        &[
            line!("Key slot {slot}"),
            Line::EMPTY,
            line!("Back it up before you"),
            line!("receive any coins."),
        ],
    )
}

pub fn receive(index: u32, to: &str) -> Page {
    let [a, b, c, d] = address(to);
    text(line!("RECEIVE, No. {index}"), &[a, b, c, d])
}

const WALLET_PAGES: usize = 2;

/// The pages of a wallet to register.
pub fn wallet(w: &Policy, i: usize) -> Page {
    let (m, n) = w.size();
    if i == 0 {
        return text(
            line!("NEW WALLET"),
            &[
                line!("{m} of {n} must sign"),
                line!("{}", network(w)),
                Line::EMPTY,
                line!("Next: the check code."),
            ],
        );
    }
    let mut groups = [line!(""), line!("")];
    let code = w.code();
    for (line, half) in groups.iter_mut().zip(code.chunks(8)) {
        let g = |k: usize| u16::from_be_bytes([half[k], half[k + 1]]);
        *line = line!("{:04X} {:04X} {:04X} {:04X}", g(0), g(2), g(4), g(6));
    }
    text(
        line!("WALLET CHECK CODE"),
        &[
            groups[0],
            groups[1],
            Line::EMPTY,
            line!("Do all {n} devices show"),
            line!("this same code?"),
        ],
    )
}

/// Outputs worth a page: everything but proven change.
fn shown<'a>(tx: &'a Checked<'_>) -> impl Iterator<Item = &'a Output> {
    tx.outputs()
        .filter(|o| o.destination != Destination::Change)
}

fn sign_pages(tx: &Checked<'_>) -> usize {
    1 + shown(tx).count() + usize::from(tx.lock_time().is_some()) + 1
}

/// The pages of a transaction to sign.
pub fn sign(w: &Policy, tx: &Checked<'_>, i: usize) -> Page {
    let (m, n) = w.size();
    let count = shown(tx).count();
    if i == 0 {
        let code = w.code();
        return text(
            line!("SIGN TRANSACTION"),
            &[
                line!("From: {m} of {n} wallet"),
                line!(
                    "{:02X}{:02X} {:02X}{:02X} ...",
                    code[0],
                    code[1],
                    code[2],
                    code[3]
                ),
                line!("{}", network(w)),
                Line::EMPTY,
                line!("{count} output(s) to check"),
            ],
        );
    }
    if let Some(o) = shown(tx).nth(i - 1) {
        let own = o.destination == Destination::OwnWallet;
        return payment(i, count, o.amount, o.address.as_str(), own);
    }
    match tx.lock_time() {
        Some((time, is_date)) if i == 1 + count => lock(time, is_date),
        _ => total(tx.leaving(), tx.fee()),
    }
}

pub(crate) fn payment(i: usize, count: usize, satoshi: u64, to: &str, own: bool) -> Page {
    let [a, b, c, d] = address(to);
    let title = if own {
        line!("{i}/{count} TO OWN WALLET")
    } else {
        line!("{i}/{count} PAY TO")
    };
    text(title, &[coins(satoshi), a, b, c, d])
}

pub(crate) fn lock(time: u32, is_date: bool) -> Page {
    text(
        line!("VALID ONLY FROM"),
        &[
            if is_date {
                line!("Unix time {time}")
            } else {
                line!("block {time}")
            },
            line!("Often just today's block."),
        ],
    )
}

/// The last page.  The fee is part of what leaves.
pub(crate) fn total(leaving: u64, fee: u64) -> Page {
    // More than a tenth of the payments, unless it is small anyway.
    let high = fee > ((leaving - fee) / 10).max(10_000);
    let mut p = text(
        line!("LEAVES THE WALLET"),
        &[
            coins(leaving),
            line!("of which network fee"),
            coins(fee),
            if high {
                line!("CAREFUL: A HIGH FEE")
            } else {
                Line::EMPTY
            },
        ],
    );
    p.warn = high;
    p
}

/// Show `count` pages, one press each.  `Ok` only if the last one was
/// approved after all the others had been on the screen.
pub fn confirm(count: usize, page: &dyn Fn(usize) -> Page) -> Result<(), u16> {
    let mut result = Ok(());
    for i in 0..count {
        let last = i + 1 == count;
        let mut p = page(i);
        p.buttons = if last {
            Buttons::Decide
        } else {
            Buttons::Next(i as u8 + 1, count as u8)
        };
        result = ask(&p, last);
        if result.is_err() {
            break;
        }
    }
    blank();
    result
}

pub fn confirm_wallet(w: &Policy) -> Result<(), u16> {
    confirm(WALLET_PAGES, &|i| wallet(w, i))
}

pub fn confirm_sign(w: &Policy, tx: &Checked<'_>) -> Result<(), u16> {
    confirm(sign_pages(tx), &|i| sign(w, tx, i))
}

#[cfg(target_arch = "arm")]
pub use device::{ask, blank, run};

#[cfg(target_arch = "arm")]
mod device {
    use super::*;
    use crate::display::{Panel, Screen, ScreenDriver};
    use crate::display_snapshot::SeqLock;
    use crate::presence::{hw, Press, SW_NOT_APPROVED};
    use core::sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release, SeqCst},
    };
    use embassy_time::{block_for, Duration, Instant, Timer};

    const WORDS: usize = 1 + (COLUMNS * (LINES + 1)).div_ceil(4);
    /// Core 1 writes, core 0 reads.  Word 0: number of the page (16 bits),
    /// its warning and buttons; 0 means a dark screen.
    static PAGE: SeqLock<WORDS> = SeqLock::new();
    /// The number of the page that core 0 finished drawing.  `NOBODY` until
    /// the screen has been started.
    static DRAWN: AtomicU32 = AtomicU32::new(NOBODY);
    const NOBODY: u32 = u32::MAX;
    /// Core 1 only.
    static NUMBER: AtomicU32 = AtomicU32::new(0);

    fn pack(p: &Page, number: u32) -> [u32; WORDS] {
        let mut w = [0; WORDS];
        let (kind, a, b) = match p.buttons {
            Buttons::None => (0, 0, 0),
            Buttons::Next(a, b) => (1, u32::from(a), u32::from(b)),
            Buttons::Decide => (2, 0, 0),
        };
        w[0] = number << 16 | u32::from(p.warn) << 15 | kind << 12 | (a & 0x3F) << 6 | (b & 0x3F);
        let chars = core::iter::once(&p.title).chain(&p.lines).flat_map(|l| l.0);
        for (i, c) in chars.enumerate() {
            w[1 + i / 4] |= u32::from(c) << (8 * (i % 4));
        }
        w
    }

    fn unpack(w: &[u32; WORDS]) -> Page {
        let line = |n: usize| {
            Line(core::array::from_fn(|c| {
                let i = n * COLUMNS + c;
                (w[1 + i / 4] >> (8 * (i % 4))) as u8
            }))
        };
        let (a, b) = ((w[0] >> 6 & 0x3F) as u8, (w[0] & 0x3F) as u8);
        Page {
            title: line(0),
            lines: core::array::from_fn(|n| line(n + 1)),
            buttons: match w[0] >> 12 & 7 {
                1 => Buttons::Next(a, b),
                2 => Buttons::Decide,
                _ => Buttons::None,
            },
            warn: w[0] >> 15 & 1 != 0,
        }
    }

    pub fn blank() {
        PAGE.write([0; WORDS]);
    }

    /// Show a page and wait for its button.
    pub fn ask(page: &Page, last: bool) -> Result<(), u16> {
        if DRAWN.load(Acquire) == NOBODY {
            return Err(SW_NO_SCREEN);
        }
        // 1 ..= 65535, so never the dark screen's 0.
        let number = NUMBER.load(Relaxed) % 0xFFFF + 1;
        NUMBER.store(number, Relaxed);
        PAGE.write(pack(page, number));

        let pause = || {
            crate::WATCHDOG_HEARTBEAT.fetch_add(1, Relaxed);
            block_for(Duration::from_millis(5));
        };
        let end = Instant::now() + Duration::from_secs(3);
        while DRAWN.load(Acquire) != number {
            if Instant::now() > end {
                return Err(SW_NO_SCREEN);
            }
            pause();
        }
        let end = Instant::now() + Duration::from_secs(PAGE_TIMEOUT_S);
        let (mut next, mut approve) = (Press::default(), Press::default());
        let mut tick = 0u32;
        let result = loop {
            let (n, a) = (
                next.sample(hw::is_down(hw::NEXT)),
                approve.sample(hw::is_down(hw::APPROVE)),
            );
            // NEXT wins when both are down: it never signs anything.
            if n {
                break if last { Err(SW_NOT_APPROVED) } else { Ok(()) };
            }
            if a && last {
                break Ok(());
            }
            if Instant::now() > end
                || crate::SESSION_EPOCH.load(SeqCst) != crate::APDU_EPOCH.load(SeqCst)
            {
                break Err(SW_NOT_APPROVED);
            }
            // The green light asks for APPROVE, so it blinks only there.
            hw::set(hw::GREEN, !last || tick / 25 % 2 == 0);
            tick += 1;
            pause();
        };
        hw::set(hw::GREEN, true);
        result
    }

    /// The screen's task on core 0.
    pub async fn run<P: Panel>(mut screen: ScreenDriver<'_, P>) -> ! {
        // Asleep to awake, so that the light goes on with the first picture.
        screen.sleep().await;
        screen.wake().await;
        screen.show(&Screen::Wallet(hello())).await;
        DRAWN.store(0, Release);
        let mut dark_at = Some(Instant::now() + Duration::from_secs(5));
        let mut drawn = 0;
        loop {
            Timer::after_millis(20).await;
            if dark_at.is_some_and(|t| Instant::now() > t) {
                screen.sleep().await;
                dark_at = None;
            }
            let Some(words) = PAGE.read() else {
                continue;
            };
            let number = words[0] >> 16;
            if number == drawn {
                continue;
            }
            if number == 0 {
                screen.sleep().await;
            } else {
                screen.wake().await;
                screen.show(&Screen::Wallet(unpack(&words))).await;
            }
            dark_at = None;
            drawn = number;
            DRAWN.store(number, Release);
        }
    }
}

#[cfg(not(target_arch = "arm"))]
pub fn blank() {}

/// Tests on a PC: record the page, and press if the test said so.
#[cfg(not(target_arch = "arm"))]
pub fn ask(page: &Page, _: bool) -> Result<(), u16> {
    mock::PAGES.with(|p| p.borrow_mut().push(*page));
    match mock::PRESSES.with(|n| n.replace(n.get().saturating_sub(1))) {
        0 => Err(crate::presence::SW_NOT_APPROVED),
        _ => Ok(()),
    }
}

/// The user of a test on a PC.  Nobody presses anything unless told to.
#[cfg(not(target_arch = "arm"))]
pub mod mock {
    extern crate std;
    use super::Page;
    use core::cell::{Cell, RefCell};
    use std::vec::Vec;
    std::thread_local! {
        pub(super) static PAGES: RefCell<Vec<Page>> = const { RefCell::new(Vec::new()) };
        pub(super) static PRESSES: Cell<u32> = const { Cell::new(0) };
    }
    /// Run `f` with a user who presses the right button `presses` times;
    /// also returns the pages that were shown.
    pub fn user<R>(presses: u32, f: impl FnOnce() -> R) -> (R, Vec<Page>) {
        PAGES.with(RefCell::take);
        PRESSES.with(|n| n.set(presses));
        let r = f();
        PRESSES.with(|n| n.set(0));
        (r, PAGES.with(RefCell::take))
    }
}
