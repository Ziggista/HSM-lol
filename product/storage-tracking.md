# Storage tracking

Version 1, 1 January 2027. **Built and tested on emulated boards. It has never run on a real chip.**

The ball board keeps its keys and firmware on three memory chips. Chips like these wear out a little with every erase. So the box keeps a record of how each chip is doing: how worn every sector is, what went wrong where, and what lies where. Each chip holds the record for all three, with its history, so losing a chip doesn't lose its past.

This page is our own specification: what is tracked, how it is stored, what the numbers mean, and what to do about them. Another program can be written from it alone.

## In short

| | |
| --- | --- |
| **Chips** | One 64 MB flash (Winbond W25Q512JV) and two 4 MB backup chips, A and B (ST M95P32) |
| **Tracked for every sector** | Erase cycles, faults, slowest erase or corrected reads, and what it holds |
| **Tracked for every chip** | Life used, spare room, faults of six kinds, erase time, amount written |
| **History** | The last 496 to 512 records and the last 11 to 12 maps. With one record a day that is over a year of records and about 12 days of maps |
| **Written** | A few minutes after each start, then once a day, and within an hour of a fault |
| **Room** | 560 KB on each chip |
| **Read with** | `hsm-flash.py` on the PC, or `HL` on the box's serial port |

## Rules it follows

1. **Every chip holds the record of all three.** One chip is enough to read everything.
2. **It is advice, never proof.** Whoever opens the box can change the record. The firmware never uses it to decide which copy of a key is right, where to write, or whether a key works.
3. **It says nothing about keys.** It shows that a sector is in use, not what is in it.
4. **A power cut may lose the newest record, never the older ones.**
5. **It costs the chips almost nothing.** See [What it costs](#what-it-costs).

## Using it

```sh
cd tools/python                           # on the `firmware` branch
python3 hsm-flash.py health               # how the chips are, and what to do
python3 hsm-flash.py map                  # what lies where now, and how worn it is
python3 hsm-flash.py map --since 3        # what moved or wore since map 3
python3 hsm-flash.py map --chip a --sector 300
python3 hsm-flash.py history              # every record, newest last
python3 hsm-flash.py plan firmware.bin    # what installing this firmware would do
python3 hsm-flash.py save DIR             # keep the record as files
```

These commands only read. They ask the box over USB and need no PIN. With `--flash`, `--backup-a` or `--backup-b` and a file they need no box: the file is a chip read out from its start, or one that `save` wrote.

`health` and `plan` end with 0 (well), 3 (plan ahead) or 4 (act now), so a script can use them. `--json` is for programs.

Save the record before you wipe a box: a wipe erases it too.

## What the signs mean

| Sign | What it tells | Plan ahead | Act now |
| --- | --- | --- | --- |
| Life used | Erase cycles of the most worn sector, against what the maker promises | 80% | 100% |
| Years left | The same, at the pace of the last records (at least 7 days) | Under 2 years | |
| Spare room | Free places left for the key store to move to | Under 50% | Under 10% |
| Failed sector | An erase or a write didn't take | Any | If it lies where the firmware is, which can't move |
| Erase time, flash | Erasing slows down as this kind of chip wears, before anything fails | 1.5 times its first values, or 300 ms | |
| 1 bit corrected, backups | The chip mended a reading error by itself | No need: watch whether it grows | |
| 2 bits corrected, backups | The most it can mend | Any | |
| 3 bits wrong, backups | It couldn't mend them. Another chip's copy did | | In two records in a row |
| Wrong content | A sector didn't hold what it should. A power cut can do it once | The same sector 3 times | |
| Copy behind, or no answer | This chip no longer protects you | | Any, unless the backup lock is on |
| Firmware copy wrong | It wasn't mended either | Any | |
| Another box's record | Someone put in a chip from another box | Any | |

**Plan ahead** means buy the part. **Act now** means back up the keys (`BK`), then replace the chip. The box fills a new chip by itself, and its counts start at zero.

The makers promise 100,000 erase cycles for each sector of the W25Q512JV and 500,000 for the M95P32. The other limits are our choice. No worn chip has been tried.

### The two kinds of chip wear differently

- **The flash gets slower.** An erase takes about 50 ms when new, and the maker allows 400. The chip doesn't say when it corrects a bit, so time is the early sign.
- **The backups don't get slower.** They say how many bits they corrected in each read, so that is their early sign.

### Before installing firmware

`plan` says which sectors an image would use, and how worn they would be afterwards. It advises against it when:

- the image is for another chip, damaged in length, or too large;
- its security version is older than the box's;
- a chip didn't answer, or the backup lock was on;
- a sector in the way has failed before, or is at the end of its life.

It doesn't check the signature. The box does that.

## How it works

### Counting

The firmware counts in its own memory while it works: each erase, each write, how long an erase took, and each fault. On the backups, writing a page is also a cycle, because the chip erases it first.

### A round

After each start, and then once a day, the box checks its key store and its firmware. Then it makes a round:

1. Read the records on all three chips and find the newest.
2. Give each chip the records it lacks, from the others.
3. Write a new **map**: every sector of every chip, with the new counts added.
4. Write a new **page**: the health of each chip, and the map's number. Only now does the map count.

A round also runs with `RP`, and at most once an hour when something failed. It writes the same to all three chips.

| If | Then |
| --- | --- |
| Power fails during a round | The older records stand. The next round mends what was half written |
| A chip was away | It gets what it missed when it is back |
| A chip is new | It gets the whole history. Its own counts start at zero |
| The backup lock is on | The backups are left alone, which is no fault. They catch up afterwards |
| The box is wiped | The record goes too, and starts again at 1 |

### What it costs

Each map has 9 sectors, and its place is used again after 12 rounds. For a box that is always on, that is about 30 erases a year for each of those sectors, of the 100,000 or 500,000 promised.

## Limits

- **Power cuts lose counts:** everything since the last round, at most about a day. The box records how many changes went uncounted, and the tool estimates the erases from that. If the box is switched off within its first few minutes, there is no record of that start.
- **After a wipe, wear counts start again at zero** although the chips are as worn as before.
- **Anyone with USB access can read the record.** It tells how busy the box is.
- **Writing by other tools isn't counted**, such as the very first install.
- **Without the clock set (`CK`)** the order of the records is known, but not their dates.
- **Not tracked:** how often something was read, and temperature.

# Format, version 1

For writing another program that reads the records. Numbers are little-endian. A sector has 4,096 bytes. All three chips use the same place, from sector 628 (byte `0x274000`).

| Sectors | What |
| --- | --- |
| 628 to 659 | 512 pages of 256 bytes. Page `n` is in place `n % 512` |
| 660 to 767 | 12 maps of 9 sectors. Map `n` is in place `n % 12`: 3 sectors for the flash, 3 for A, 3 for B |

To read them:

1. Take every page whose checksum is right. The highest number is the newest. Numbers start at 1.
2. Leave out pages of another box.
3. Use a map only if a page names its number and the checksums of all its sectors are right.
4. Fill what one chip lacks from the others.
5. Don't accept a version you don't know.

## Page

| At | Bytes | What |
| --- | --- | --- |
| 0 | 4 | `HLOG` |
| 4 | 4 | Number |
| 8 | 4 | Seconds since 1970, 0 if the clock isn't set |
| 12 | 4 | Starts |
| 16 | 4 | Minutes the box was on |
| 20 | 4 | Number of the key store's state |
| 24 | 4 | Changes of the key store that weren't counted |
| 28 | 4 | Newest map |
| 32 | 4 | Security version of the firmware |
| 36 | 1 | Version of this format: 1 |
| 37 | 1 | Number of events |
| 38 | 1 | 1 if the backup lock was on |
| 39 | 1 | 0 |
| 40 | 3 x 48 | Flash, backup A, backup B |
| 184 | 16 x 4 | Events: chip (1), kind (1), sector (2) |
| 248 | 4 | The box: CRC-32 of the main chip's number |
| 252 | 4 | CRC-32 of bytes 0 to 251 |

Chips are 0 (flash), 1 (A) and 2 (B). Each has 48 bytes:

| At | Bytes | What |
| --- | --- | --- |
| 0 | 1 | Sum of 1 (answers), 2 (key store up to date), 4 (firmware right) |
| 1 | 1 | Life used, in percent, 255 at most |
| 2 | 1 | Spare room, in percent |
| 3 | 1 | Warnings: sum of 1 (little spare room), 4 (unreliable), 8 (can't be written) |
| 4 | 4 | Pages written: of 256 bytes on the flash, of 512 on the backups |
| 8 | 4 | Erases |
| 12 | 4 | Erase cycles of the most worn sector |
| 16 | 4 | Erase cycles, mean |
| 20 | 2 | The most worn sector |
| 22 | 2 | Number of failed sectors |
| 24 | 6 x 2 | Count of each kind of event |
| 36 | 2 | Places mended |
| 38 | 2 | Mean erase time since the page before, in 0.1 ms. 0 if not measured |
| 40 | 2 | Slowest erase since then, in 0.1 ms |
| 42 | 2 | 0 |
| 44 | 4 | The page this chip's counts began with |

Kinds of event: 1 erase failed, 2 write failed, 3 wrong content, 4 one bit corrected, 5 two bits corrected, 6 three bits wrong.

## Map sector

| At | Bytes | What |
| --- | --- | --- |
| 0 | 4 | `HMAP` |
| 4 | 4 | Number |
| 8 | 4 | Seconds since 1970, or 0 |
| 12 | 4 | Number of the key store's state |
| 16 | 1 | Chip |
| 17 | 1 | Part, 0 to 2 |
| 18 | 1 | Version of this format: 1 |
| 19 | 1 | 0 |
| 20 | 4 | The box |
| 24 | 4 | 0 |
| 28 | 4 | CRC-32 of bytes 0 to 27 and 32 to 4,095 |
| 32 | 508 x 8 | One entry for each sector |

Part `p` begins with sector `508 * p`. The map covers the first 1,280 sectors of the flash, which is all the box uses, and all 1,024 of each backup. Each entry:

| At | Bytes | What |
| --- | --- | --- |
| 0 | 3 | Erase cycles |
| 3 | 1 | Flash: slowest erase, in steps of 2 ms. Backups: number of corrected reads |
| 4 | 2 | What it holds |
| 6 | 1 | Rounds in which an erase or write failed |
| 7 | 1 | Times its content was wrong, 3 wrong bits included |

| Holds | Meaning |
| --- | --- |
| `0000` | Free |
| `1nnn` | Sector `nnn` of the key store |
| `2nnn` | Part `nnn` of its table |
| `3000` | Its root pages |
| `4nnn` | Part `nnn` of the firmware |
| `5000` | A waiting update |
| `6000`, `700n` | This record: pages, map place `n` |
| `8000` | Took no write, left alone until the next start |
| `9000` | Not used |
| `F000` | Unknown, because this copy is behind |

CRC-32 is the usual one (as in ZIP and PNG).

## Over USB

Command `80 54 6D`, chip number in P2, no PIN. Data: where to begin, counted from sector 628 (4 bytes), and how many bytes, 2,048 at most (2 bytes). Both are big-endian, as in every card command. The answer is those bytes. Boards without this record answer `6D00`.

# Where it comes from

The design and the format are our own. Names for some values were borrowed from an open specification, the [OCP Datacenter NVMe SSD Specification](https://www.opencompute.org/wp-content/uploads/2026/12/Datacenter-NVMe-SSD-Specification-v2.8-FINAL.pdf), and the program output (`--json`) uses them so that tools made for SSDs understand it. You don't need it to read this page or the records.

The promised cycles and erase times come from the makers' data sheets: Winbond W25Q512JV revision B, ST DS12964 revision 6 and ST AN5866.

The code: [firmware](https://github.com/Ziggista/HSM-lol/blob/firmware/firmware/src/storage/health_log.rs), [PC tool](https://github.com/Ziggista/HSM-lol/blob/firmware/tools/python/hsm-flash.py), and [how it is tested](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STORAGE_HEALTH.md#tests).
