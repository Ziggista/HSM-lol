//! The health records on the made-up memories of `vouched`'s tests.

extern crate std;
use super::super::vouched::tests::{cut_after, lived, set, writes, Board, Mem};
use super::super::vouched::{Medium, Standing};
use super::*;
use std::{vec, vec::Vec};

const NOW: Now = Now {
    utc: 1_800_000_000,
    minutes: 5,
    home: 0x1234,
    firmware: 3,
};
const REGION: core::ops::Range<usize> =
    FIRST as usize * SECTOR..(FIRST + SECTORS) as usize * SECTOR;

fn round(m: &mut Medium<'_>) {
    while !m.record_step(&NOW) {}
}

fn region(m: &Mem) -> &[u8] {
    &m.bytes[REGION]
}

fn pages(m: &Mem) -> Vec<Page> {
    let mut all: Vec<Page> = m.bytes[REGION]
        .chunks(PAGE)
        .filter_map(|b| Page::decode(NOW.home, b.try_into().unwrap()))
        .collect();
    all.sort_by_key(|p| p.number);
    all
}

/// The newest map: for each chip and sector (cycles, role, failures, wrong).
fn map(m: &Mem) -> Vec<Vec<(u32, u16, u8, u8)>> {
    let number = pages(m).last().unwrap().map;
    (0..CHIPS)
        .map(|c| {
            (0..MAPPED[c])
                .map(|s| {
                    let part = (c * 3 + s / PER_PART) as u32;
                    let at = map_place(number, part) as usize * SECTOR;
                    let b: &[u8; SECTOR] = m.bytes[at..at + SECTOR].try_into().unwrap();
                    assert!(is_map(b, NOW.home, number, part));
                    let e = &b[HEAD + s % PER_PART * ENTRY..][..ENTRY];
                    let n = u32::from_le_bytes([e[0], e[1], e[2], 0]);
                    (n, half(e, 4), e[6], e[7])
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_record_has_its_place_by_its_number() {
    for (newest, len, at, is) in [
        (1, 512, 1, Some(1)),
        (1, 512, 0, None),
        (1, 512, 2, None),
        (511, 512, 0, None),
        (512, 512, 0, Some(512)),
        (700, 512, 188, Some(700)),
        (700, 512, 189, Some(189)),
        (0, 12, 0, None),
    ] {
        assert_eq!(expected(newest, len, at), is, "{newest} {at}");
    }
    assert_eq!(FIRST + SECTORS, 768);
}

#[test]
fn all_three_hold_the_same_and_it_is_true() {
    let mut b = lived();
    let mut counted: Vec<Vec<u32>> = Vec::new();
    for turn in 0..5u8 {
        let mut m = b.start();
        for i in 0..20 {
            set(&mut m, 40 + usize::from(i), turn * 20 + i).unwrap();
        }
        drop(m);
        // The counts in RAM go with the power, so this has to be one start.
        let before: Vec<_> = b.mem.iter().map(|m| m.cycles.clone()).collect();
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        for i in 0..30 {
            set(&mut m, 140 + usize::from(i), turn * 20 + i).unwrap();
        }
        round(&mut m);
        round(&mut m);
        drop(m);
        assert!(region(&b.mem[0]) == region(&b.mem[1]) && region(&b.mem[1]) == region(&b.mem[2]));
        let map = map(&b.mem[1]);
        for c in 0..3 {
            let was = counted.get(c).cloned().unwrap_or(vec![0; 1024]);
            for s in 0..1024 {
                // Nothing made up; and only the last round's own may lack.
                let (least, most) = (was[s], was[s] + b.mem[c].cycles[s] - before[c][s]);
                let own = u32::from(s >= FIRST as usize && s < 768) * 2;
                let is = map[c][s].0;
                assert!(
                    is <= most && is + own >= most && is >= least,
                    "{c} {s}: {is} {most}"
                );
            }
        }
        counted = map
            .iter()
            .map(|c| c.iter().map(|e| e.0).collect())
            .collect();
    }
    let all = pages(&b.mem[2]);
    assert_eq!(all.len(), 10);
    let p = all.last().unwrap();
    assert_eq!((p.number, p.map, p.starts, p.utc), (10, 10, 5, NOW.utc));
    // 20 changes each time that no round saw, and a start's own.
    assert!(p.missed >= 80 && p.missed < 100, "{}", p.missed);
    for k in p.chips {
        assert_eq!((k.state, k.used, k.spare, k.warning), (7, 0, 100, 0));
        assert!(k.erases > 150 && k.mean < k.most && k.slowest == 500);
    }
}

#[test]
fn the_map_says_what_lies_where() {
    let mut b = lived();
    let mut m = b.start();
    round(&mut m);
    drop(m);
    let map = map(&b.mem[0]);
    for (c, chip) in map.iter().enumerate() {
        let count = |kind: u16| chip.iter().filter(|e| e.1 & 0xF000 == kind).count();
        // Those of `lived`, each a sector; three leaves.
        assert_eq!((count(role::STORE), count(role::LEAF)), (6, 3));
        assert_eq!((count(role::ROOTS), count(role::FIRMWARE)), (32, 256));
        assert_eq!((count(role::PAGES), count(role::MAP)), (32, 108));
        assert_eq!(count(role::WAITING), if c == 0 { 256 } else { 0 });
        for (s, e) in chip.iter().enumerate() {
            if e.1 == role::STORE + 250 {
                assert_eq!(b.mem[c].bytes[s * SECTOR..][..100], [5; 100]);
            }
        }
    }
}

#[test]
fn a_chip_that_was_away_gets_the_history_and_a_new_one_starts_at_zero() {
    for lost in 0..3 {
        let mut b = lived();
        round(&mut b.start());
        b.mem[lost].dead = true;
        for n in 0..20 {
            let mut m = b.start();
            set(&mut m, 7, n).unwrap();
            round(&mut m);
        }
        let other = (lost + 1) % 3;
        let last = *pages(&b.mem[other]).last().unwrap();
        assert_eq!(last.chips[lost].state & (ANSWERS | STORE_OK), 0);
        assert_eq!(last.chips[lost].since, 1);
        assert_eq!(pages(&b.mem[lost]).len(), 1);
        let mut new = b.clone();
        new.mem[lost] = Mem::new();
        b.mem[lost].dead = false;
        for (mut b, since) in [(b, 1), (new, 22)] {
            round(&mut b.start());
            assert!(region(&b.mem[0]) == region(&b.mem[1]), "{lost}");
            assert!(region(&b.mem[1]) == region(&b.mem[2]), "{lost}");
            let all = pages(&b.mem[lost]);
            assert_eq!(all.len(), 22);
            assert_eq!(all[21].chips[lost].since, since);
            assert_eq!(all[21].chips[lost].state, 7);
            let counted = map(&b.mem[lost])[lost].iter().map(|e| e.0).sum::<u32>();
            assert!(counted > 0 && counted <= b.mem[lost].cycles.iter().sum());
        }
    }
}

/// The power goes at every write of a round, with the ring's sector about to
/// be erased and without.  Nothing that was there is lost for good.
#[test]
fn a_cut_at_every_write_loses_no_history() {
    for earlier in [3, 15, 30] {
        let mut b = lived();
        for _ in 0..earlier {
            round(&mut b.start());
        }
        cut_after(None);
        round(&mut b.clone().start());
        let n = writes();
        assert!(n > 50, "{n}");
        for cut in 0..n {
            let mut b = b.clone();
            let mut m = b.start();
            cut_after(Some(cut));
            round(&mut m);
            drop(m);
            cut_after(None);
            let mut m = b.start();
            assert_eq!(m.standing(), Standing::Ready);
            round(&mut m);
            round(&mut m);
            drop(m);
            for m in &b.mem {
                let all = pages(m);
                assert!(all.len() as u32 >= earlier + 2, "{cut}");
                for (i, p) in all.iter().enumerate() {
                    assert_eq!(p.number, i as u32 + 1);
                }
                map(m);
            }
            assert!(region(&b.mem[0]) == region(&b.mem[1]), "{cut}");
            assert!(region(&b.mem[1]) == region(&b.mem[2]), "{cut}");
        }
    }
}

#[test]
fn locked_backups_are_not_written_and_it_is_no_fault() {
    let mut b = lived();
    round(&mut b.start());
    let was = [b.mem[1].bytes.clone(), b.mem[2].bytes.clone()];
    b.locked = true;
    for n in 0..3 {
        let mut m = b.start();
        set(&mut m, 9, n).unwrap();
        round(&mut m);
    }
    assert!(b.mem[1].bytes == was[0] && b.mem[2].bytes == was[1]);
    let p = *pages(&b.mem[0]).last().unwrap();
    assert!(p.locked && p.number == 4);
    assert_eq!(
        p.chips.map(|c| (c.state, c.warning)),
        [(7, 0), (5, 0), (5, 0)]
    );
    let mut m = b.start();
    m.lock_backups(false);
    round(&mut m);
    drop(m);
    assert!(region(&b.mem[0]) == region(&b.mem[1]) && region(&b.mem[1]) == region(&b.mem[2]));
    assert_eq!(pages(&b.mem[2]).len(), 5);
}

#[test]
fn faults_are_told_once_and_add_up() {
    let mut b = lived();
    // All but a few of backup A's free places stop working.
    let used: Vec<u32> = (0..256)
        .filter(|&s| b.mem[1].bytes[s as usize * SECTOR..][..SECTOR] != [0xFF; SECTOR])
        .collect();
    let mut m = b.start();
    round(&mut m);
    assert!(!m.record_due());
    drop(m);
    b.mem[1].stuck = (0..200).filter(|s| !used.contains(s)).collect();
    for s in b.mem[1].stuck.clone() {
        // Something to erase there.
        b.mem[1].bytes[s as usize * SECTOR] = 0;
    }
    let stuck = b.mem[1].stuck.len();
    let mut m = b.start();
    round(&mut m);
    assert!(!m.record_due());
    m.check_all();
    assert!(m.record_due());
    round(&mut m);
    drop(m);
    let p = *pages(&b.mem[0]).last().unwrap();
    let a = p.chips[1];
    assert_eq!(
        (usize::from(a.bad), usize::from(a.events[0])),
        (stuck, stuck)
    );
    assert_eq!(
        usize::from(a.bad),
        map(&b.mem[0])[1].iter().filter(|e| e.2 > 0).count()
    );
    assert!(a.spare < 100 && a.warning & UNRELIABLE == 0);
    assert_eq!(p.chips[0].bad + p.chips[2].bad, 0);
    // A flipped bit in the key store: wrong content, and mended.
    let at = (0..256)
        .find(|&s| b.mem[2].bytes[s * SECTOR..][..100] == [2; 100])
        .unwrap();
    b.mem[2].bytes[at * SECTOR + 9] ^= 1;
    let mut m = b.start();
    round(&mut m);
    drop(m);
    let k = pages(&b.mem[0]).last().unwrap().chips[2];
    assert_eq!((k.events[2], k.mended, k.state), (1, 1, 7));
    assert_eq!(map(&b.mem[0])[2][at].3, 1);
}

/// Whoever opened the box wrote there.
#[test]
fn nonsense_and_another_boxs_records_are_passed_over() {
    let mut other = lived();
    let mut m = other.start();
    let theirs = Now { home: 9, ..NOW };
    while !m.record_step(&theirs) {}
    drop(m);
    for how in 0..3 {
        let mut b = lived();
        for c in 0..3 {
            for (i, x) in b.mem[c].bytes[REGION].iter_mut().enumerate() {
                *x = match how {
                    0 => 0,
                    1 => (i * 31 + i / 77 + c) as u8,
                    _ => other.mem[c].bytes[REGION.start + i],
                };
            }
        }
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        for _ in 0..40 {
            round(&mut m);
        }
        set(&mut m, 3, 3).unwrap();
        drop(m);
        let all = pages(&b.mem[0]);
        assert_eq!((all.len(), all[39].number), (40, 40), "{how}");
        assert_eq!(all.last().unwrap().chips[0].since, 1);
    }
    let mut b = Board::new();
    b.mem[0].dead = true;
    round(&mut b.start());
}

#[test]
fn the_rings_go_round() {
    let mut b = Board::new();
    let mut m = b.start();
    for _ in 0..PAGES + 40 {
        round(&mut m);
    }
    drop(m);
    let all = pages(&b.mem[1]);
    assert!(all.len() as u32 > PAGES - 16 && all.last().unwrap().number == PAGES + 40);
    assert!(region(&b.mem[0]) == region(&b.mem[2]));
    // What the records themselves cost: in 552 rounds each sector of a map 46.
    let most = b.mem[0].cycles[REGION.start / SECTOR..]
        .iter()
        .max()
        .unwrap();
    assert!(*most <= 47, "{most}");
}
