# How well the storage survives failures

1 January 2027. Nothing here has run on a real board of any family.

**Since this review:** Ziggista agreed to steps 1 and 2 below. The 100-leg family 6 board now has the larger backup chips, and its [storage and recovery rules](../hsm-board-v6/storage.md) are written. The rest of this page describes the state before that.

## Short answer

**The concern is justified for family 6, and partly for family 5a.**

1. **Family 5a's three copies of the keys are built and pass their tests.** They survive any two of the three memories failing.
2. **The 64 MB self-repairing storage isn't built.** No code for it exists in the repository. Family 5a's firmware only checks and wipes that chip.
3. **Family 6 loses the copy inside the main chip, and hasn't replaced it properly on paper.** The firmware itself also moves to the 64 MB chip, as a single copy, so that chip dying stops the box. The ball version is the same.
4. **No number of memory chips saves a box whose main chip or SE052F dies.** Only a backup kept outside the box does, and it doesn't cover every kind of key.

**Recommendation:** fit larger backup chips (same footprint, at most about A$5 more a box), keep a second copy of the firmware on them, write family 6's three-copy rules before porting, and keep a second box with a practised restore. Build the 64 MB self-repair later.

## What survives what

| Failure | 5a, firmware today | Family 6 and ball version, as documented | With the recommendation |
| --- | --- | --- | --- |
| 64 MB flash chip | Nothing lost, nothing is stored there | **Box doesn't start.** The firmware is only there. Keys should still be on both backup chips, but the documents say to format and restore an outside backup | Starts from a backup chip, keys intact |
| One backup chip (M95P08) | Nothing lost | Should be fine, not specified | Nothing lost |
| Both backup chips | Nothing lost, no spare copy left | Should be fine, not specified | Nothing lost, no spare copy left |
| 64 MB flash and one backup chip | Nothing lost | As the first row | Starts, keys intact |
| Worn or flipped spots in one memory | Repaired | Not specified | Repaired |
| Part of the main chip's own flash | Key store, PIN counts and settings are repaired | **Gap:** the SE052F pairing sits in one 8 KB sector, and no second copy is described | Second copy described and tested |
| Power cut during a write | Old or new state, never a mix | The same in a prototype, which used a stand-in for the key store | The same, tested on the real key store |
| SE052F | **HSM keys lost, box can't be set up again** | **Everything lost** | The same. Restore on a second box |
| Main chip | **Everything lost, SE052F too** | **Everything lost, SE052F too** | The same. Restore on a second box |
| Whole box lost or burnt | **Everything lost** | **Everything lost** | The same. Restore on a second box |

"Everything lost" means on that box. Keys with an outside backup come back on another one.

## What is real and what is only written down

| Claim | State | Evidence |
| --- | --- | --- |
| Three copies A, B and C, repaired from each other | **Built** in the shared firmware, used by version 3, version 5 and 5a | `firmware/src/storage/mirror.rs`, [`firmware` branch](https://github.com/ziggista/hsm-lol/tree/firmware) at `59593a7` |
| Survives losing any two copies, random damage, and a cut at every write | **Tested on a PC.** I ran the 41 storage and wipe tests again today and all passed | Same branch, `mirror_tests.rs`, `store_v2_tests.rs` |
| Losing one copy, then another, on the whole firmware | Has an emulator test, which I didn't rerun | `stm32u5/tests/test_emulated.py` |
| Reed-Solomon, 4 data and 12 repair parts, "any 4 of 16" | **Not built.** An earlier note says the maths was tried in a short program. That program isn't in the repository | [Requirements review](../hsm-board-v5a/requirements-review.md#self-repair-on-the-64-mb-chip); [specification](../product/large-spec.md), item F8 "Not built" |
| Keys on the 64 MB chip | **Not built.** "No keys are stored there" | `docs/STM32U5.md` on the `firmware` branch |
| Family 6 storage | **Design only.** No port exists | [Architecture](../hsm-board-v6/architecture.md) |

### Copy C in family 6

**Confirmed: copy C can't stay inside the main chip.** The key store takes 1 MB. The chip has 64 KB, and the loader, version record and pairing use all of it.

The 64 MB chip takes its place, so **three copies are still possible**. Two things get worse:

- **The trusted copy is gone.** In family 5a the copy inside the main chip always wins, because nobody can swap it. In family 6 all three are outside. The [SE052F design](../hsm-board-v6/se052f-state.md) fixes this with a number and hash of the newest state.
- **The recovery rule ignores the backup chips.** That design says a dead flash means "`FORMAT STORE`, then restore the backup". Neither it nor the architecture says how chips A and B are read, checked or repaired.

The same SE052F hash allows something better: **any copy that matches it is genuine**, so the box can safely start from A or B.

### Smaller gaps, also in 5a

- **Copies are checked at start-up, on request, when a read fails, and when the backup lock is turned off.** Nothing checks them on a schedule, so a box left on for months doesn't notice slow damage.
- **With the backup lock on (switch 8), a new key is only in the main chip** until the lock is off. The screen and a red light say so.
- **Outside backups don't cover everything.** Keys made in the W72, keys marked "no export" and keys with a use limit can't be backed up. I found no backup command for PIV or OpenPGP keys.

## Options

Prices are per box with two chips, at US$1 = A$1.54 plus GST, from shop pages and stored copies read today. Both chips below are ST's and share a package.

| Option | Covers | Cost | Compromise |
| --- | --- | --- | --- |
| **1. Larger backup chips, M95P32 (4 MB) in place of M95P08 (1 MB)** | Makes room for option 2. The 1 MB chips are full | About A$3 to A$5 more at JLCPCB (US$2.46 against 1.12 to 1.55 each, for 10). Up to about A$2 more at PCBWay, if it buys at Mouser's US$1.30 | JLCPCB showed 11, read live. 5 boxes need 10, and 10 boxes need 20. Mouser showed 65,380, read live. The firmware already accepts this chip's ID, but that is untested |
| **2. A signed firmware copy on A and B** | Family 6 starts with a dead 64 MB chip | Firmware work | The loader has about 10 KB spare and needs 4 to 8 KB of it already. An update has to write three copies |
| **3. Written rules for three copies in family 6,** with the SE052F choosing | The gaps in the table above | Design work, then PC tests | None that I see. It has to come before the port |
| **4. A second box and a practised restore** | Main chip, SE052F, whole box | Nothing extra if you order 5. Otherwise a box is A$161 at JLCPCB or A$195 at PCBWay | Each new key has to be exported and imported into the second box. A second box is a second thing to guard. Keys that can't be exported stay uncovered |
| **5. Reed-Solomon on the 64 MB chip** | Bad spots inside that one chip | Firmware work | **Doesn't help if the chip itself dies.** For keys it adds little, because two other chips hold full copies |
| **6. A second 64 MB chip** | That chip dying | US$8.30 a chip, so about A$14, and a board change | Options 1 and 2 cover the same failure for less |
| **7. A second SE052F** | The SE052F dying | About US$8 a chip, so about A$14, and a board change | **Not recommended.** Two chips counting wrong PINs can disagree, and that can give a thief extra guesses |

### Your self-repair idea

It is sound, and better than plain copies inside one chip. Its best use is for data that is **only** on the 64 MB chip: W72 keys, logs, and anything too big for the backup chips. So I would keep it in the plan, after options 1 to 4.

## Recommended order

1. **Before ordering family 6 or the ball version:** change U3 and U4 to M95P32-IXMNT/E. Same pads, no redrawing.
2. **Before porting the firmware:** write option 3 into the family 6 design, including a second copy of the SE052F pairing, and carry the 5a storage tests over.
3. **In the loader:** option 2. Check early that it fits in 48 KB.
4. **Before any real key:** set up two boxes with the same backup key, and practise one restore. The [recovery runbook](../product/recovery-runbook.md) has the steps. Nobody has tried them on real hardware.
5. **In shared firmware, so 5a gains too:** a check of all copies on a schedule.
6. **Later:** option 5 for data that lives only on the 64 MB chip.

Family 5a's keys need no board change. Its larger backup chips would be optional, because its firmware is inside the main chip.

## Sources

- [M95P08](https://www.st.com/resource/en/datasheet/m95p08-i.pdf) and [M95P32](https://www.st.com/resource/en/datasheet/m95p32-i.pdf) data sheets: same commands and SO8N package, 100 years at 40 °C
- Prices and stock: [M95P32 at LCSC](https://www.lcsc.com/product-detail/C5267629.html), [M95P32 at Mouser](https://www.mouser.com/en/ProductDetail/STMicroelectronics/M95P32-IXMNT-E), [M95P08 at LCSC](https://www.lcsc.com/product-detail/C22396240.html), and [a stored JLCPCB listing](https://www.easygerber.com/m95p32-ixmnt-e-ic/p/YU305DUDED). Box prices are from the [family 6 README](../hsm-board-v6/README.md#price), 64 MB chip from the requirements review, SE052F from the [build plan](../hsm-board-build-plan.md)
- Ball version: [PR 36](https://github.com/ziggista/hsm-lol/pull/36). It uses the same three memory chips. Its 64 MB chip gets a faster port, which doesn't change what survives
