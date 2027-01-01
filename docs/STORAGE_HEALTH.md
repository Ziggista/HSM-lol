# Health of the three memory chips

The ball board (family 6) records how worn its 64 MB flash and its two 4 MB backup chips are, what lies in which sector, and what went wrong where. Each of the three chips holds the records about **all three**, with their history. `tools/python/hsm-flash.py` reads them and says what to do.

**It has never run on a real chip.** The emulated boards have no real wear.

## Using it

```sh
cd tools/python
python3 hsm-flash.py health               # how the chips are, and what to do
python3 hsm-flash.py map                  # what lies where now, and how worn it is
python3 hsm-flash.py map --since 3        # what moved or wore since map 3
python3 hsm-flash.py map --chip a --sector 300
python3 hsm-flash.py history
python3 hsm-flash.py plan firmware.bin    # what installing this image would do
python3 hsm-flash.py save DIR
```

- It asks the box over USB and needs no PIN. It only reads.
- With `--flash FILE`, `--backup-a FILE` or `--backup-b FILE` it needs no box: each file is a chip read out from its start. One chip is enough.
- `health` and `plan` end with 0 (well), 3 (plan ahead) or 4 (act now). `--json` is for programs.
- On the box, `HL` shows life used and failed sectors for each chip, and says when to replace one.

## When it says something

| Sign | Plan ahead | Act now |
| --- | --- | --- |
| Life used: most worn sector against the maker's promise | 80% | 100% |
| Years left at the present pace (after 7 days of records) | Under 2 | |
| Spare places of the key store | Under 50% | Under 10% |
| A sector failed an erase or a write | Any | In the firmware's place, which can't move |
| Erase time of the flash | 1.5 times its first values, or 300 of 400 ms | |
| 2 wrong bits corrected at once (backups) | Any | |
| Bits lost that the chip couldn't correct (backups) | | In two records in a row |
| The same sector wrong 3 times | Any | |
| Copy of the key store not up to date, or no answer | | Any, unless the backup lock is on |
| Copy of the firmware wrong and not mended | Any | |
| Records of another box on a chip | Any | |

`plan` refuses an image that is for another chip, too large, or older than the box's security version. It also refuses while a chip is missing, the backup lock is on, or a sector in the way has failed before. It doesn't check the signature: the box does.

These limits are choices, not the makers' rules. The makers promise 100,000 erase cycles a sector for the W25Q512JV and 500,000 for the M95P32.

## The open specification

The values follow the **OCP Datacenter NVMe SSD Specification 2.8**, "SMART / Health Information Extended" (log page C0h), from the Open Compute Project under its open licence (OWFa 1.0). The critical warning bits, percentage used and spare are those of NVMe's own SMART log (02h).

It was written for SSDs. This is how far it fits these chips:

| OCP or NVMe field | Here |
| --- | --- |
| Physical Media Units Written | Yes, in bytes |
| Bad User NAND Blocks | Sectors that failed an erase or a write |
| User Data Erase Counts (maximum, minimum), NAND Avg Erase Count | Yes, for each sector |
| Percent Free Blocks, Available Spare | Places of the key store that are left over |
| Percentage Used | By the most worn sector |
| Uncorrectable Read Error Count | Content that didn't match its hash, and 3 wrong bits on the backups |
| Soft ECC Error Count | Backups only. The flash doesn't say what it corrects |
| XOR Recovery Count | Places mended from another chip: the same purpose, another method |
| Power Cycles, Power On Hours | Yes, without starts of under a few minutes |
| Critical Warning | Bits 0 (spare), 2 (unreliable), 3 (can't be written) |
| Physical Media Units Read, temperature, capacitor, PCIe and shutdown fields | No: these chips can't tell, or have none |

What SMART has no field for, and these chips need: the time an erase takes, and the map of each sector. On NOR flash like the W25Q512JV, erasing gets slower long before anything fails. The M95P32's erase time hardly changes with age, so there the corrected bits are the sign.

## What is recorded, and when

A round runs a few minutes after each start and then once a day, after the check of the key store and the firmware. It also runs with `RP`, and at most once an hour when something failed.

- **A page** of 256 bytes: the health of each chip, and up to 16 events with their sectors. The last 496 to 512 are kept.
- **A map**: for each sector of each chip its content, erase cycles, faults, and slowest erase or corrected reads. The last 11 to 12 are kept.

A chip that was away, locked or cut off gets what it missed from the others in the next round. A new chip is filled the same way, and its counts start at zero.

A round erases each of 9 map sectors once, and every 16th round a page sector. Each map sector's turn comes every 12 rounds, which is about 30 erases a year for a box that is always on.

## What it can't do

- **It is advice only.** Nobody vouches for these records, so whoever opens the box can change them. The firmware never uses them to decide which copy is right, where to write, or whether a key works.
- **Power cuts lose counts.** Between rounds the counts are in RAM. The key store's number tells how many changes went uncounted, and the tool estimates the erases from it. Starts of under a few minutes leave no record.
- **A wipe takes the records too**, and the wear counts start again at zero on worn chips. Use `save` before a wipe.
- **Anyone with USB access can read them**, without a PIN. They say how many changes there were and which sectors are in use, never anything about a key.
- **Writes by other tools aren't counted**, such as the first install.
- **Times need the clock** (`CK`). Without it the order is kept and the dates are missing.
- **No limit was tried on worn chips.**

## Format

The same on all three chips, little-endian, in sectors of 4,096 bytes from sector 628 (`0x274000`) on. The code is `firmware/src/storage/health_log.rs`.

| Sectors | What |
| --- | --- |
| 628 to 659 | Ring of 512 pages. Page `n` is at `n % 512` |
| 660 to 767 | Ring of 12 maps of 9 sectors. Map `n` is at `n % 12`: 3 sectors for the flash, 3 for A, 3 for B |

Numbers start at 1. A map counts only once a page names it.

### Page

| At | What |
| --- | --- |
| 0 | `HLOG` |
| 4 | Number |
| 8 | Seconds since 1970, or 0 |
| 12, 16 | Starts, minutes on |
| 20, 24 | Number of the key store's state, changes that weren't counted |
| 28, 32 | Newest map, security version of the firmware |
| 36, 37, 38 | Version (1), number of events, backup lock on |
| 40, 88, 136 | Flash, backup A, backup B: 48 bytes each |
| 184 | 16 events of 4 bytes: chip, kind, sector (2) |
| 248 | The box: CRC-32 of the main chip's number |
| 252 | CRC-32 of everything before |

Each chip:

| At | Bytes | What |
| --- | --- | --- |
| 0 | 1 | 1 answers, 2 key store whole, 4 firmware whole |
| 1, 2, 3 | 1 | Percentage used, spare, critical warning |
| 4 | 4 | Pages written: 256 bytes on the flash, 512 on the backups |
| 8 | 4 | Erases |
| 12, 16 | 4 | Erase cycles of the most worn sector, mean |
| 20, 22 | 2 | Most worn sector, number of failed sectors |
| 24 | 6 x 2 | Erase failed, write failed, wrong content, 1 bit corrected, 2 corrected, 3 wrong |
| 36 | 2 | Places mended |
| 38, 40 | 2 | Erase time since the last page, mean and slowest, in 0.1 ms |
| 42 | 2 | 0 |
| 44 | 4 | The page its counts began with |

### Map sector

| At | What |
| --- | --- |
| 0 | `HMAP` |
| 4, 8, 12 | Number, seconds since 1970, number of the key store's state |
| 16, 17, 18, 19 | Chip, part, version (1), 0 |
| 20, 24 | The box, 0 |
| 28 | CRC-32 of bytes 0 to 27 and 32 to 4095 |
| 32 | 508 sectors of 8 bytes |

Each sector: erase cycles (3 bytes), slowest erase in 2 ms steps or corrected reads (1), content (2), failures (1), times wrong (1).

| Content | Meaning |
| --- | --- |
| `0000` | Free |
| `1nnn` | Sector n of the key store |
| `2nnn` | Part n of its table |
| `3000` | Its root pages |
| `4nnn` | Part n of the firmware |
| `5000` | A waiting update |
| `6000`, `700n` | These records: pages, map n |
| `8000` | Took no write, left alone |
| `9000` | Not used |
| `F000` | Unknown, the copy is behind |

### Over USB

`80 54 6D <chip>` with an offset from sector 628 (4 bytes, big-endian) and a length up to 2,048 (2 bytes) gives those bytes. Chip 0 is the flash, 1 backup A, 2 backup B. No PIN. Other boards answer `6D00`.

## Sources

- [OCP Datacenter NVMe SSD Specification 2.8](https://www.opencompute.org/wp-content/uploads/2026/12/Datacenter-NVMe-SSD-Specification-v2.8-FINAL.pdf)
- Winbond W25Q512JV data sheet, revision B: 100,000 cycles, erase 50 ms typical and 400 ms at most
- ST M95P32 data sheet DS12964, revision 6, and AN5866: 500,000 cycles a page, what counts as a cycle, the error correction's flags

## Tests

| What | Where |
| --- | --- |
| Power cut at every write, lost, new and locked chips, damage, full rings | `cargo test -p pico2hsm-firmware ... health_log` |
| The tool | `tools/python/tests/test_hsm_flash.py` |
| Firmware and tool together on an emulated board | `stm32h7/tests/test_health.py` |
| The real drivers: erase time, corrected bits | `test_health_records` in `stm32h7/tests/test_whole.py` |
