# Board family 6, ball version: STM32H7S3L8H6H

The firmware of [family 5a "Large"](STM32U5.md) on ST's STM32H7S3L8H6H (Cortex-M7 at 400 MHz, 64 KB of flash inside). The keys and the firmware are outside the chip: on the 64 MB flash and on two 4 MB backup chips (M95P32), each of which holds a full copy of both.

**It has never run on a real chip.** It builds, and it runs on two kinds of pretend board. [What was tested where](#what-was-tested-where) lists the gaps. Don't close a chip before the bench list there is done.

What is the same as on "Large" is in its guide: the screen, the APPROVE lights, zeroise, PINs on the keys, the build marker. The [two-letter commands](SERIAL_CLI.md) work on `SERIAL USB`.

## Parts

| Where | What |
| --- | --- |
| `firmware/src/storage/vouched*.rs` | The key store on three memories that nobody trusts |
| `firmware/src/port/*outside.rs` | Start-up, update, daily check and wipe of those memories |
| `u5boot/src/outside.rs` | The loader's decisions, tested on a PC |
| `stm32h7/hw` | The chip's registers |
| `stm32h7/loader` | The loader (41 KB of its 48 KB) |
| `stm32h7/inside`, `stm32h7/inside.py` | [Runs the firmware inside the chip](#the-program-runs-inside-the-chip), piece by piece |
| `stm32h7/app` | The firmware: pins, clocks, USB, serial port (852 KB of 1 MB, of which 184 KB is [M-of-N signing](../threshold/README.md)) |
| `stm32h7/emu*` | The same firmware on an emulated Cortex-M7 (QEMU) |
| `stm32h7/tests` | Tests, and `whole.py`, a model of the whole board |
| `stm32h7/fill`, `tools/python/first_load.py` | Put the first firmware onto a new board |
| `stm32h7/image.py` | Makes, signs and checks images |

Build one program at a time:

```sh
cd stm32h7
cargo build --release -p loader-h7        # HSM_BOOT_KEYS=... for your own keys
cargo build --release -p hsm-h7           # for the bench: runs on an open chip
cargo build --release -p hsm-h7 --no-default-features --features all-modules,serial-cli   # for a closed chip
cargo build --release -p hsm-h7 --no-default-features --features approved-release        # closed chip, NIST-approved functions only
python3 image.py loader target/thumbv7em-none-eabihf/release/loader-h7 loader.bin        # adds the loader's check value
python3 image.py make target/thumbv7em-none-eabihf/release/hsm-h7 hsm.bin --key owner --security 1 --release 2.3.0
```

## Start-up

1. The chip starts the loader in its own flash.
2. The loader checks the option bytes. A closed chip with another lock missing goes no further.
3. It compares its own 48 KB with the SHA-384 value at their end and tests its own signature check, then takes the first good image from the 64 MB flash, backup A or backup B.
4. It copies the image to the working memory and checks the copy there, twice: ML-DSA-87 signature, SHA-384 hash and version. The first part, the core, is copied into the chip first, and it is that inside copy that is checked and runs. From then on nothing runs from the working memory, and nobody can write to it.
5. An image older than the lowest accepted version is refused. That version goes up only once a newer image starts from the 64 MB flash.
6. The loader hides itself until the next reset and starts the image.

Red blinks instead of a start:

| Blinks | Meaning |
| --- | --- |
| 1 | No good image on any of the three memories |
| 2 | Only images that are too old |
| 3 | The chip's own flash failed |
| 4 | The chip is closed, but another lock is missing |
| 5 | The signature check itself doesn't work |
| 6 | The working memory doesn't answer |
| 7 | The loader itself is damaged, or was written without its check value |
| 8 | The chip hasn't been given 192 KB of code memory ([first loading](#setting-up-a-new-board) does that) |

If the board starts over and over with a dark screen, the chip's noise source has failed, its settings didn't hold, or its hardware AES gave a wrong answer to a known question.

## The program runs inside the chip

The firmware is about 900 KB and the chip has 620 KB inside, most of it taken by variables. So the program stays in the 32 MB working memory, where someone with probes could change it while it runs. What runs is always a checked copy inside:

1. After the linker, `inside.py` cuts the whole program, not only the crypto, into about 320 pieces of up to 4 KB (the largest is 12 KB). Code that is used all the time is the core.
2. The image carries a SHA-256 hash of every piece in the core, and the image is signed. The loader checks the signature over the copy of the core that is inside.
3. When something calls a function in another piece, the core copies that piece into the chip, hashes **the copy**, and runs it only if the hash is right.
4. Constants outside, such as tables and texts, are closed to the processor. A read stops in the fault handler, which fetches the 1 KB around it, checks it the same way and answers from there.
5. A piece that is still wrong at the third try restarts the chip. It comes up again from the 64 MB flash. The reason is kept in the third backup register: `FA120000` for code, `FA120001` for constants.

| Memory inside | What for |
| --- | --- |
| 192 KB code memory (ITCM): the chip's most | About 110 KB core, 75 KB where pieces take turns, 8 KB checked constants. Read-only except while a piece comes in. The only memory that code can run from |
| 328 KB main memory | 128 KB stack, and variables |
| 64 KB and 32 KB small memories | Variables |

192 KB is an option of the chip (`ITCM_AXI_SHARE` = 2), and the full main memory another (`ECC_ON_SRAM` off). **Both have to be set on every board.** `first_load.py` does it, and both can be changed back while the chip is open. The loader blinks 8 times without them.

Good to know when changing the firmware:

- `image.py make` runs `inside.py`. It stops the build if the core, the variables or one function gets too large.
- **The compiler must not "outline"** (`.cargo/config.toml` turns it off): that makes functions which share code in ways that break between pieces. `inside.py` refuses such a build.
- `inside-profile.txt` says which functions work together. A wrong or old one is never unsafe, only slow. After large changes, make a new one with `inside_profile.py`.
- Variables and stack leave about 7 KB free in the default build.
- **All commands and USB share the 128 KB stack**, and running out of it restarts the chip. The deepest job, M-of-N signing, takes 102 KB, and USB's interrupt about 5 KB on top. The tests keep 12 KB free for USB, because neither emulator has it. In `run.rs`, large values belong in statics or in functions that are not inlined: what `main` holds is gone for good.

## The three memories

| At | 64 MB flash | Backup A, backup B |
| --- | --- | --- |
| 1 MB | Firmware | The same firmware |
| 2 MB | Key store | The same key store |
| 2.45 to 3 MB | [Health records](STORAGE_HEALTH.md) | The same records |
| 4 MB | An update that waits | |

The SE052F keeps a hash of the newest key store and the PIN counts. So no copy has to be trusted: one that is old, damaged or from another box doesn't match.

| What happens | What the box does |
| --- | --- |
| One memory is lost or damaged | Works on. Screen and red light say which. It is mended as soon as the chip takes it |
| Two are lost | Keys still work; new keys are refused |
| Power fails during a change | The change is either done or dropped. Nothing else is lost, and no PIN try comes back |
| All copies are older than the SE052F remembers | Refused. `OD` opens the store to read only, and `AS` accepts it, with the officer's PIN and a press |
| The SE052F is missing, or another box's | Nothing opens |

After each start, and then once a day, it reads all three copies of the key store and of the firmware, and mends what differs.

Then it records how worn each chip is, what lies where, and what went wrong: see [STORAGE_HEALTH.md](STORAGE_HEALTH.md). `hsm-flash.py health` says when to replace a chip.

**Losing the SE052F loses the keys**, whatever is on the three memories. Only a backup (`BK`) helps then.

### Backup lock (switch 8)

Switch 8 on: the firmware sets both chips' write protection and the switch holds it. Nothing can change them until the switch is off. Meanwhile:

- new keys are refused, because only one memory could take them;
- updates are refused;
- the screen says `Backups locked`, and then `Backups behind` after any change.

Switch 8 off: both chips are brought up to date by themselves.

### A wipe with the lock on

The steps are the same as without it: switch 5 on, let go of `APPROVE`, then hold it for 10 seconds.

1. The random key that everything in the key store is encrypted with is overwritten in the SE052F, its only home, and read back. From then on the locked copies can't be decrypted, not even by this box.
2. The 64 MB flash is erased. The locked chips don't change.
3. The screen says `KEYS DESTROYED`, `Switch 8 off`, `to erase copies`. The light stays red, and there is no USB. It stays so after a restart.
4. Turn switch 8 off. Both chips are erased without another press, and the screen says `ALL KEYS WIPED`.

If the SE052F doesn't answer, or has never held this box's key, the screen says `WIPE NOT DONE` instead, because locked copies could then still be readable.

**What can be read from the locked chips until they are erased:** the firmware, how often the store changed, PIN tries left, and the number and kinds of keys. No key, no certificate and no PIN.

**The switch alone protects nothing.** It only holds a setting that the firmware has to make, so a new chip isn't protected by it.

## The W72 and switch 7

The NXP W72 is a second chip that makes and uses ML-DSA-87 keys of its own, for issuing CAs. What it is, how the two chips talk and how to load it: [w72/README.md](../w72/README.md). **No real W72 has run any of this.**

| Switch | Off | On |
| --- | --- | --- |
| 6 | The W72 has no power, and the main chip lets go of all its wires | It has power |
| 7 ("7 SPARE" on the first boards) | The user PIN is the box's. It opens the keys in the main chip | The user PIN is the W72's own. It opens the W72's keys and no others |

- **Switch 7 only chooses whose PIN the box asks for. It protects nothing by itself.** Each PIN opens a secret of its own in the SE052F, which counts the wrong ones, and what is stored of a W72 key is encrypted under the W72's secret.
- Moving it ends the user's login. Moving it while a PIN is typed cancels that, and costs no try. The screen says `PIN is for W72` while it is on.
- PC programs need to know nothing about it: for them there is one user PIN.
- The officer sets the W72's PIN, also when it was forgotten: switch 7 on, then `NP` or `mldsa-ca.py new-user-pin`.
- A box without an SE052F that works has no W72 PIN, and so no keys there.

| To do | On the serial port | From a PC |
| --- | --- | --- |
| See how it is | `WS` | `mldsa-ca.py signing-chip` |
| Tie a new W72 to the box, once | `WP`, as officer | `mldsa-ca.py signing-chip --pair` |
| Make a key, switch 7 on | `GK 2` | `mldsa-ca.py keygen --key 2 --in-chip --pub issuing.pub` |
| Ask for its certificate, switch 7 on | `MR 2 "CN=Lab Issuing"` | `mldsa-ca.py csr` |
| Sign that with the root, switch 7 off | `SR 1` | `mldsa-ca.py intermediate` |

A wipe makes the W72 forget the box, after all else is gone. The last screen says `W72 NOT wiped` if it has no power, and `W72 not reached` if it doesn't answer. Either way its keys are lost: what was stored of them is wiped, and the W72 itself keeps none.

`approved-release` leaves all of this out, since NXP's ML-DSA in the W72 has no certificate that we know of.

## Setting up a new board

You need both USB cables (`PC` gives power, `SERIAL USB` carries the data), the board's RESET and BOOT buttons, and no probe.

```sh
pip install pyserial 'cryptography>=47'
(cd stm32h7 && cargo build --release -p fill-h7)
python3 tools/python/first_load.py stm32h7/target/thumbv7em-none-eabihf/release/loader-h7 hsm.bin
```

1. It asks you to hold BOOT, press RESET, and let go of BOOT. That starts ST's own loader, which is in every chip.
2. It writes the firmware to the 64 MB flash and the loader into the chip, and reads both back. Most of it is the wait for the serial line: 90 seconds or more for a full-size firmware.
3. The board restarts, and the tool prints how the firmware's self-tests went. Leave the board on for five minutes: it fills both backup chips itself.
4. Then `SU 5` on the serial port, or `mldsa-ca.py set-up`.

Good to know:

- **It stops before writing anything** if the firmware isn't signed with the key that the loader accepts, if the signature is wrong, if the chip or the flash is another, or if the firmware is older than the board allows.
- **It adds the loader's check value itself.** With another programmer, write the file that `image.py loader` makes. The plain `loader-h7` blinks 7 times.
- **If a cable comes out, run it again.** What is there already isn't written twice.
- **Keys stay.** It writes only the firmware's place and the loader's, so it also mends a board whose firmware is broken.
- **It works only on an open chip.** On a closed one, ST's loader doesn't start.
- ST's loader can't reach the 64 MB flash. So the tool first puts a small program of ours, `fill-h7`, into the chip's working memory, and that one writes.
- On Windows the port is a `COM` number: name it, such as `--port COM5`, if the tool doesn't find it.

Closing a chip has never been tried. The loader expects these option bytes:

| What | Value |
| --- | --- |
| `NVSTATE` | `0x51`, closed |
| `IROT_SELECT` | `0x6A`, our loader instead of ST's |
| `WRPS` | sectors 0 to 5 protected |
| `HDP` area | blocks 0 to 223, which is sectors 0 to 6 |

**The chip's hidden key changes when it is closed.** Everything stored before is lost, so close first, then set up.

## Compromises

- **Someone with probes can still read the program**, and see which piece is fetched when, so roughly what the box is doing. The working memory isn't encrypted. It holds no keys: those, all variables and the stack are inside the chip.
- **Changing it stops the box** but can't make it do something else. The exception is code that looks at the image as a whole, to compare it with the copies on the flash or to check its signature: it reads the working memory as it is. A changed byte there gives a wrong answer about the image, never other code.
- **No split into trusted and other code.** All of the firmware runs with full rights inside. A mistake in the USB code is as bad as one in the crypto.
- **Calls between pieces cost time**, and interrupts wait while a piece is checked. What an interrupt calls directly always stays inside, or a frequent one could stop all other work. Nobody has measured it on a chip.
- **The main memory's own error correction is off**, or 72 KB of it would be missing. A flipped bit there isn't put right.
- **Slower than the chip can go:** 400 of 600 MHz, and 50 MHz to both fast memories, so that no setting depends on a tuning that ST says can fail.
- **PIV and OpenPGP PIN counts** are only as good as the key store's state. The SE052F counts the SmartCard-HSM PINs itself.
- **An open chip** uses a key that everyone can work out. It is for the bench.
- **An SE052F can't move to another main chip.** It stays paired with the first.
- **Each start writes once** to the three memories and the SE052F.
- **Updates wait for all three memories.** With the backups locked, an update is refused.
- **Keys in the W72 have no backup**, and its PIN is only as far from the officer as the firmware keeps it: [the W72](#the-w72-and-switch-7).

## Differences from the specification

`product/family-6-ball-spec.md` on `main` was written at the same time. This is what was built where it says something else:

| Subject | Built |
| --- | --- |
| A change that power cut short | Dropped, not finished later |
| Pairing with the SE052F | At the first start. The link's keys are worked out from the chip's hidden key, not stored |
| PIV and OpenPGP PIN counts | In the key store, which the SE052F vouches for |
| Who installs an update | The firmware, not the loader |
| `OD` | Opens to read only, as the way to `AS` |
| Encryption of the working memory (M3) | Not yet |
| Most sensitive code inside the chip (M6) | All of the code runs inside, from checked pieces |

## What was tested where

| Part | PC tests | Emulated Cortex-M7 | Model of the whole board | Real board |
| --- | --- | --- | --- | --- |
| Key store on three memories, power cuts, recovery | Yes | Yes | First start and restarts | No |
| Applets and crypto | Yes | Yes | The start-up self-tests | No |
| Loader's decisions: copies, old and wrong images | Yes | Yes | Yes | No |
| Updates | Yes | Yes | No | No |
| Health records, and `hsm-flash.py` | Yes | Yes | Yes, with erase times and corrected bits | No |
| SE052F | Against a model | Against the model | Against the model, over I2C | No |
| First loading of a new board | No | No | Yes; ST's own loader is made up from its application notes | No |
| Backup lock, zeroise | Yes | Yes | Yes, with the chips' write protection | No |
| The finished loader and firmware, pins, clocks, memory drivers, light and screen chips | No | No: stand-ins | Yes | No |
| Keys, serial port, battery clock | Keys | No | Yes | No |
| Closed chip: hidden loader, case switch | No | No | Yes, as the manual describes it | No |
| A dead memory, SE052F or noise source | Yes | Yes | Yes | No |
| The W72: its link, PIN, keys, wipe, and no feeding it through a wire | Yes, its own C code with a pretend enclave | No | Yes, the same | No |
| Damaged loader, uncertified noise source, wrong hardware AES | Loader | No | Yes | No |
| `approved-release` | Yes | No | Starts on a closed chip, and refuses a half-closed one | No |
| Pieces and constants changed in the working memory; no code outside the code memory | The core's check | No | Yes, with the chip's memory protection | No |
| **USB** | No | No: a stand-in | No: only its absence | No |
| Speeds, signal quality, temperature, power use | No | No | No | No |
| Flash cut short by a power loss inside the chip | Yes | No | No | No |

**The model is ours**, made from the data sheets. Where we read a data sheet wrongly, the model is wrong in the same way.

First on a bench chip, in this order: clocks and power; the working memory and the 64 MB flash; the loader's blinks without an image; the backup chips; noise source and hidden key; SE052F; USB; then one chip taken through every lock. The [NIST policies](NIST_POLICIES.md) have the full list, with what to keep as proof. **The noise source may stop the first board:** its settings and version are compared strictly, and no real chip has tried that.

```sh
cd stm32h7
cargo build --release -p emu-loader-h7 && cargo build --release -p emu-h7
cargo build --release -p loader-h7 && cargo build --release -p fill-h7 && cargo build --release -p hsm-h7
(cd ../threshold/pc && cargo build --release)
python3 -m pytest tests                  # needs QEMU, `unicorn` and the test boot key (U5_BOOT_KEY)
```
