extern crate std;
use crate::*;
use std::{vec, vec::Vec};

const P: usize = 1024;
const N: usize = 40;
struct Ram(Vec<u8>);
impl Outside for Ram {
    fn read(&mut self, at: usize, out: &mut [u8]) {
        out.copy_from_slice(&self.0[at..at + out.len()]);
    }
    fn write(&mut self, at: usize, data: &[u8]) {
        self.0[at..at + data.len()].copy_from_slice(data);
    }
}
type V = Vault<Software, Ram, N, P>;
const SLOT: usize = P + TAG;
fn vault(key: u8) -> V {
    Vault::new(Software::new(&[key; 32]), Ram(vec![0; V::ROOM]))
}
fn page(x: u8) -> [u8; P] {
    core::array::from_fn(|i| x ^ (i as u8) ^ (i >> 8) as u8)
}

#[test]
fn pages_come_back_and_are_hidden() {
    let mut v = vault(1);
    for n in 0..N {
        let mut b = page(n as u8);
        v.seal(n, &mut b).unwrap();
        assert_eq!(b, [0; P], "the buffer is wiped");
    }
    for n in 0..N {
        let mut b = [9; P];
        v.open(n, &mut b).unwrap();
        assert_eq!(b, page(n as u8));
        assert!(!v.outside().0.windows(16).any(|w| w == &b[..16]), "no plain bytes outside");
    }
}
/// The layout is plain AES-256-GCM, so the chip's own unit must give the same bytes. These are OpenSSL's, for the key
/// 03..03, the nonce 07000000 02000000 "SPv1" and page(2).
#[test]
fn the_format_is_standard_gcm() {
    let mut v = vault(3);
    v.seal(5, &mut page(1)).unwrap();
    v.seal(7, &mut page(2)).unwrap();
    let slot = &v.outside().0[7 * SLOT..8 * SLOT];
    assert_eq!(slot[..16], [0x8e, 0x3e, 0x1e, 0xb5, 0x69, 0x84, 0x47, 0x47, 0x5a, 0x12, 0x0c, 0xd0, 0x1b, 0x52, 0x41, 0x17]);
    assert_eq!(slot[P..], [0xc6, 0xb4, 0xf3, 0x14, 0x67, 0x08, 0xc7, 0x59, 0x9c, 0xca, 0xa9, 0xa5, 0x51, 0xc2, 0xaf, 0xd1]);
}
#[test]
fn an_unwritten_or_discarded_page_is_zero_and_ignores_the_outside() {
    let mut v = vault(1);
    v.outside().0.fill(0xaa);
    let mut b = page(1);
    v.open(3, &mut b).unwrap();
    assert_eq!(b, [0; P]);
    v.seal(3, &mut page(4)).unwrap();
    v.discard(3);
    v.open(3, &mut b).unwrap();
    assert_eq!(b, [0; P]);
}
#[test]
fn each_changed_byte_is_refused_and_kills_the_vault() {
    for at in 0..SLOT {
        let mut v = vault(1);
        v.seal(2, &mut page(7)).unwrap();
        v.seal(3, &mut page(8)).unwrap();
        v.outside().0[2 * SLOT + at] ^= 1 << (at % 8);
        let mut b = [1; P];
        assert_eq!(v.open(2, &mut b), Err(Refused::Dead));
        assert_eq!(b, [0; P], "nothing of a refused page is left");
        assert_eq!(v.open(3, &mut b), Err(Refused::Dead), "a good page stays shut too");
        assert_eq!(v.seal(3, &mut b), Err(Refused::Dead));
    }
}
#[test]
fn an_old_copy_is_refused_even_with_the_same_content() {
    let mut v = vault(1);
    v.seal(2, &mut page(7)).unwrap();
    let old = v.outside().0.clone();
    v.seal(2, &mut page(7)).unwrap();
    assert_ne!(old[2 * SLOT..3 * SLOT], v.outside().0[2 * SLOT..3 * SLOT], "a new nonce each time");
    v.outside().0 = old;
    assert_eq!(v.open(2, &mut [0; P]), Err(Refused::Dead));
}
#[test]
fn a_page_of_another_place_or_session_is_refused() {
    let mut v = vault(1);
    v.seal(2, &mut page(7)).unwrap();
    v.seal(3, &mut page(7)).unwrap();
    v.outside().0.copy_within(3 * SLOT..4 * SLOT, 2 * SLOT);
    assert_eq!(v.open(2, &mut [0; P]), Err(Refused::Dead));
    let (mut a, mut b) = (vault(1), vault(2));
    a.seal(0, &mut page(1)).unwrap();
    b.seal(0, &mut page(1)).unwrap();
    b.outside().0 = a.outside().0.clone();
    assert_eq!(b.open(0, &mut [0; P]), Err(Refused::Dead));
}
#[test]
fn write_numbers_never_wrap() {
    let mut v = vault(1);
    v.last = u32::MAX - 1;
    v.seal(0, &mut page(1)).unwrap();
    let mut b = page(2);
    assert_eq!(v.seal(0, &mut b), Err(Refused::Spent));
    assert_eq!(b, [0; P]);
    v.open(0, &mut b).unwrap();
    assert_eq!(b, page(1), "the last good version is intact");
}
#[test]
fn an_ended_vault_opens_nothing() {
    let mut v = vault(1);
    v.seal(0, &mut page(1)).unwrap();
    v.end();
    assert_eq!(v.open(0, &mut [0; P]), Err(Refused::Dead));
}

/// 20,000 random steps against a plain model.
#[test]
fn the_window_matches_plain_memory() {
    let mut w: Window<_, _, N, P, 3> = Window::new(vault(1));
    let mut plain = vec![[0u8; P]; N];
    let mut r = 1u64;
    for _ in 0..20_000 {
        r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (a, b, at) = ((r >> 33) as usize % N, (r >> 43) as usize % N, (r >> 53) as usize % P);
        match r >> 61 {
            0 | 1 => assert_eq!(w.get(a).unwrap(), &plain[a]),
            2..=4 => {
                w.get_mut(a).unwrap()[at] = r as u8;
                plain[a][at] = r as u8;
            }
            5 | 6 if a != b => {
                let (x, y) = w.both(a, b).unwrap();
                y[at] = x[at].wrapping_add(1);
                plain[b][at] = plain[a][at].wrapping_add(1);
            }
            _ => {
                w.discard(a);
                plain[a] = [0; P];
            }
        }
    }
    assert!(w.vault().seals() > 5_000);
}
#[test]
fn a_refusal_wipes_the_window() {
    let mut w: Window<_, _, N, P, 2> = Window::new(vault(1));
    for n in 0..4 {
        *w.get_mut(n).unwrap() = page(n as u8);
    }
    w.vault().outside().0[0] ^= 1;
    assert_eq!(w.get(0), Err(Refused::Dead));
    assert!(w.frames.iter().all(|f| f.bytes == [0; P]));
    assert_eq!(w.get(3), Err(Refused::Dead), "a page that was in the window is gone as well");
}
