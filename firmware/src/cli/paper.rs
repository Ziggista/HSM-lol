//! Shares of the backup key on paper: eight rows on the box's own screen,
//! typed back on its own keys.  They never go over the cable.
//!
//! A row is seven bytes and a check, in hex.  The check also covers the
//! row's number, so a mistyped or swapped row is found at once.

use super::term::say;
use super::{line16, Env, No, Yes};
use crate::port::keypad::{Key, Keys};
use crate::port::pin_pad::{read_shown, TIMEOUT_MS};
use crate::port::screen::{lines, Line, Lines, COLUMNS, ROWS as SCREEN};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

pub const SHARE: usize = 56;
const ROW: usize = COLUMNS / 2 - 1;
const ROWS: usize = SHARE / ROW;
const _: () = assert!(ROWS * ROW == SHARE && ROWS % SCREEN == 0);

fn check(row: usize, bytes: &[u8]) -> u8 {
    Sha256::new()
        .chain_update(b"pico2hsm share row")
        .chain_update([row as u8])
        .chain_update(bytes)
        .finalize()[0]
}

fn row(share: &[u8; SHARE], n: usize) -> Line {
    let bytes = &share[n * ROW..][..ROW];
    let mut l = Line::new();
    for b in bytes.iter().chain(&[check(n, bytes)]) {
        for d in [b >> 4, b & 15] {
            let _ = l.push(char::from(b"0123456789ABCDEF"[usize::from(d)]));
        }
    }
    l
}

/// Show a share until somebody has written it down.
pub fn show(env: &mut Env<'_>, share: &[u8; SHARE]) -> Yes {
    let pages = ROWS / SCREEN;
    let mut page = 0;
    let mut keys = Keys::default();
    let mut text = Lines::default();
    let done = 'pages: loop {
        for (i, l) in text.iter_mut().enumerate() {
            l.zeroize();
            *l = row(share, page * SCREEN + i);
        }
        env.desk.show(&text);
        loop {
            if let Err(stop) = env.desk.pause() {
                break 'pages Err(stop.into());
            }
            let down = env.desk.keys().unwrap_or(0);
            match keys.step(down) {
                Some(Key::Down) if page + 1 < pages => page += 1,
                Some(Key::Up) if page > 0 => page -= 1,
                // Nobody is done before they have seen all of it.
                Some(Key::Enter) if page + 1 < pages => page += 1,
                Some(Key::Enter) => break 'pages Ok(()),
                _ => continue,
            }
            break;
        }
    };
    text.iter_mut().for_each(Zeroize::zeroize);
    env.desk
        .show(&lines(["SHARE IS GONE", "from this screen", "", ""]));
    done
}

/// Wait for ENTER, so that nobody else is looking when a share appears.
pub fn ready(env: &mut Env<'_>, text: &Lines) -> Yes {
    env.desk.show(text);
    let mut keys = Keys::default();
    let end = env.desk.now_ms() + 5 * TIMEOUT_MS;
    loop {
        env.desk.pause()?;
        let down = env.desk.keys().unwrap_or(0);
        match keys.step(down) {
            Some(Key::Enter) => return Ok(()),
            Some(Key::Back) => return Err(No::Cancelled),
            _ if env.desk.now_ms() > end => return Err(No::TimedOut),
            _ => {}
        }
    }
}

/// Have a share typed on the box's keys.
pub fn read(env: &mut Env<'_>, n: u8) -> Yes<Zeroizing<[u8; SHARE]>> {
    say!(
        env,
        "Type it on the box, row by row. It never goes over this cable."
    );
    let mut share = Zeroizing::new([0u8; SHARE]);
    for r in 0..ROWS {
        let title = line16(format_args!("SHARE {n} ROW {}/{ROWS}", r + 1));
        let mut hint = "as on the paper";
        let mut text = Zeroizing::new([0u8; COLUMNS]);
        let mut len = 0;
        loop {
            read_shown(env.desk, &title, hint, &mut text, &mut len).map_err(|sw| {
                if env.port.cancelled() {
                    No::Cancelled
                } else {
                    No::Sw(sw)
                }
            })?;
            let digit = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
            let mut bytes = Zeroizing::new([0u8; ROW + 1]);
            for (b, two) in bytes.iter_mut().zip(text.chunks(2)) {
                *b = digit(two[0]) << 4 | digit(two[1]);
            }
            if bytes[ROW] == check(r, &bytes[..ROW]) {
                share[r * ROW..][..ROW].copy_from_slice(&bytes[..ROW]);
                break;
            }
            hint = "WRONG: compare";
        }
    }
    env.desk.show(&lines(["SHARE IS IN", "", "", ""]));
    Ok(share)
}
