//! The lowest security version the loader still starts: an append-only log
//! over two pages, so it survives a power cut at any point and never goes
//! down.
//!
//! One quad-word a record: `"SVER" | version | !version | page generation`.

use crate::flash::{PageFlash, PAGE, QUAD};

const MAGIC: [u8; 4] = *b"SVER";
const PER_PAGE: u32 = PAGE / QUAD as u32;

fn encode(version: u32, gen: u32) -> [u8; QUAD] {
    let mut q = [0u8; QUAD];
    q[..4].copy_from_slice(&MAGIC);
    q[4..8].copy_from_slice(&version.to_le_bytes());
    q[8..12].copy_from_slice(&(!version).to_le_bytes());
    q[12..].copy_from_slice(&gen.to_le_bytes());
    q
}

fn decode(q: &[u8; QUAD]) -> Option<(u32, u32)> {
    let w = |i: usize| u32::from_le_bytes([q[i], q[i + 1], q[i + 2], q[i + 3]]);
    (q[..4] == MAGIC && w(4) == !w(8)).then(|| (w(4), w(12)))
}

/// What one page holds: its highest version, its generation, its first
/// never-written slot.
fn scan(flash: &dyn PageFlash, page: u32) -> (Option<(u32, u32)>, u32) {
    let mut best: Option<(u32, u32)> = None;
    let mut free = PER_PAGE;
    for i in (0..PER_PAGE).rev() {
        let mut q = [0u8; QUAD];
        let sound = flash.read(page * PAGE + i * QUAD as u32, &mut q);
        if sound && q == [0xFF; QUAD] {
            if free == i + 1 {
                free = i;
            }
            continue;
        }
        if let Some((v, g)) = decode(&q).filter(|_| sound) {
            best = Some(best.map_or((v, g), |(bv, bg)| (bv.max(v), bg.max(g))));
        }
    }
    (best, free)
}

/// The lowest version still accepted (0 on a new device).
pub fn floor(flash: &dyn PageFlash, first_page: u32) -> u32 {
    [first_page, first_page + 1]
        .iter()
        .filter_map(|&p| scan(flash, p).0)
        .map(|(v, _)| v)
        .max()
        .unwrap_or(0)
}

/// Record `version` if it is higher.  `false`: it could not be recorded.
pub fn raise(flash: &dyn PageFlash, first_page: u32, version: u32) -> bool {
    if version <= floor(flash, first_page) {
        return true;
    }
    let pages = [first_page, first_page + 1];
    let state = pages.map(|p| scan(flash, p));
    let gens = state.map(|(b, _)| b.map_or(0, |(_, g)| g));
    let cur = usize::from(gens[1] > gens[0]);
    let gen = gens[cur].max(1);
    for slot in state[cur].1..PER_PAGE {
        let at = pages[cur] * PAGE + slot * QUAD as u32;
        if flash.program(at, &encode(version, gen)) {
            return true;
        }
    }
    // Full: start the other page.  This one still holds the old floor.
    let next = pages[1 - cur];
    flash.erase(next) && flash.program(next * PAGE, &encode(version, gen + 1))
}

/// The same log for a chip that has a single page for it: two entries a
/// version, and never erased, so a cut can't lose it.  It is full after
/// [`RAISES`] versions; a loader that could start over there could also be
/// made to forget.
pub mod single {
    use super::*;

    pub const RAISES: u32 = PER_PAGE / 2;

    pub fn floor(flash: &dyn PageFlash, page: u32) -> u32 {
        scan(flash, page).0.map_or(0, |(v, _)| v)
    }

    /// Record `version` if it is higher.  `false`: it could not be recorded.
    pub fn raise(flash: &dyn PageFlash, page: u32, version: u32) -> bool {
        if version <= floor(flash, page) {
            return true;
        }
        let mut left = 2;
        for slot in scan(flash, page).1..PER_PAGE {
            if flash.program(page * PAGE + slot * QUAD as u32, &encode(version, 1)) {
                left -= 1;
                if left == 0 {
                    break;
                }
            }
        }
        left < 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    #[test]
    fn only_goes_up_across_many_page_changes() {
        let m = Model::leak(3);
        assert_eq!(floor(m, 1), 0);
        for v in 1..2000 {
            assert!(raise(m, 1, v));
            assert_eq!(floor(m, 1), v);
            assert!(raise(m, 1, v - 1), "nothing to do");
            assert_eq!(floor(m, 1), v);
        }
        assert_eq!(m.refused(), 0);
    }

    #[test]
    fn a_cut_leaves_the_old_or_the_new_floor() {
        for before in [0u32, 1, 511, 512, 513, 1024] {
            for cut in 1..=3 {
                let m = Model::leak(3);
                for v in 1..=before {
                    assert!(raise(m, 1, v));
                }
                m.cut_after(Some(cut));
                let done = raise(m, 1, before + 1);
                m.cut_after(None);
                let f = floor(m, 1);
                assert!(
                    f == before + 1 || (!done && f == before),
                    "{before} {cut} {f}"
                );
                assert!(raise(m, 1, before + 1));
                assert_eq!(floor(m, 1), before + 1);
                assert_eq!(m.refused(), 0);
            }
        }
    }

    #[test]
    fn a_single_page_keeps_the_highest_through_cuts_and_lost_entries() {
        for before in [0, 1, 7, single::RAISES - 1] {
            for cut in 0..=3 {
                let m = Model::leak(2);
                for v in 1..=before {
                    assert!(single::raise(m, 1, v));
                }
                m.cut_after(Some(cut));
                let done = single::raise(m, 1, before + 1);
                m.cut_after(None);
                let f = single::floor(m, 1);
                assert!(f == before + 1 || !done && f == before);
                assert!(single::raise(m, 1, before + 1) || before > 200);
                assert_eq!(m.refused(), 0);
            }
        }
        // One entry goes bad: the other still counts.
        let m = Model::leak(2);
        assert!(single::raise(m, 1, 5));
        m.tear(PAGE);
        assert_eq!(single::floor(m, 1), 5);
    }
}
