# Board version 5: STM32U5A5

The same firmware on ST's STM32U5A5RJT6Q (Cortex-M33 at 160 MHz, 2,496 KB of RAM in one piece, 4 MB of flash inside).

**It has never run on a real chip.** It builds, its chip-independent parts are tested on a PC, and the whole firmware runs on an emulated Cortex-M33. [What was tested where](#what-was-tested-where) lists the gaps. Don't lock a chip before the bench list there is done.

## Parts

| Where | What |
| --- | --- |
| `firmware/src/port/` | What a chip must offer (`Chip`, page flash, SPI, I2C), start-up and command loop on one core, firmware update |
| `u5boot/` | The loader's decisions: image format, install, rollback log. No hardware, tested on a PC |
| `stm32u5/hw` | Registers that the loader and the firmware both use |
| `stm32u5/loader` | The first-stage loader (60 KB of its 64 KB, 22 KB of it the ML-DSA-87 check) |
| `stm32u5/app` | The firmware for the board: pins, clocks, USB (655 KB of its 824 KB) |
| `stm32u5/emu`, `stm32u5/tests` | The firmware in QEMU, and the tests that drive it |
| `stm32u5/threshold` | Measures whether threshold signing fits; not part of the firmware |
| `stm32u5/image.py` | Makes, signs and checks images |

`stm32u5/` is a workspace of its own. Build its programs one at a time: together, Cargo would give the loader the firmware's features.

```sh
cd stm32u5
cargo build --release -p loader-u5        # HSM_BOOT_KEYS=... for your own keys
cargo build --release -p hsm-u5           # for the bench: runs on an open chip
cargo build --release -p hsm-u5 --no-default-features --features all-modules    # for a locked chip
B=target/thumbv8m.main-none-eabihf/release
python3 image.py new-key owner            # owner.pem and owner.seed: back both up
python3 image.py public owner             # for HSM_BOOT_KEYS
python3 image.py make $B/hsm-u5 hsm.bin --key owner --security 1 --release 2.3.0
python3 image.py bench $B/loader-u5 hsm.bin all.bin      # for 0x08000000, new chip
```

## Start-up

The chip's boot ROM checks no signatures. It can only be told to always start at one address, so the first check is our own loader:

1. With the option bytes below, every start goes to the loader at 0x0C000000, in pages that can't be written.
2. The loader checks the option bytes. If the debug port is closed but another lock is missing, it stops.
3. If a signed image is waiting, not older than the lowest accepted version, it is installed. A power cut at any point starts the copy again.
4. The installed image's two signatures (ECDSA P-256 and ML-DSA-87), its SHA-384 hash and its version are checked twice, with a random pause between. Both signatures must be good and from the same owner, so breaking one algorithm isn't enough to make an image.
5. The lowest accepted version goes up to this image's. There is no way down.
6. The loader hides its own pages and the version log until the next reset, checks that they read as zero, and starts the image.

**There is one installed image and no way back to the one before.** A signed image that doesn't work makes a locked device useless, so try each release on an open board first.

Red light instead of a start: one blink = no good image, two = too old, three = the version log can't be written, four = half-locked chip.

## Flash

| Pages (8 KB) | What | After start-up |
| --- | --- | --- |
| 0–7 | Loader | Hidden, never writable |
| 8–9 | Lowest accepted version | Hidden |
| 10–112 | Installed image, 824 KB | Running |
| 113–215 | Waiting image, 824 KB | Written by an update |
| 216–255 | PIN counters, binding, RSA key pool, tag log | |
| 256 | Spare | |
| 257–511 | Key store, copy C | Copies A and B are in the M95P08 chips |

The flash takes 16 bytes at a time, once per erase, and a write cut short makes those bytes unreadable for good. `port/flash.rs` puts one 4 KB store sector in each 8 KB page and uses the other half for bytes that the store writes again.

## Storage key

SAES encrypts two fixed blocks under the chip's hidden key (DHUK), and the storage key is derived from the result. Code can use the hidden key but never read it.

**At protection level 0 the hidden key is the same in every chip.** So:

- a release build refuses to open the key store on an open chip;
- a bench build uses the public key and says so;
- locking changes the storage key, and everything stored before is lost. Lock first, then INITIALIZE.

## Firmware update

EXTRAS (`80 54 6E`), see `firmware/src/port/update.rs`. It needs the SO-PIN and one press of APPROVE. `image.py split` prints the commands. The firmware checks the hash and that the ML-DSA-87 signature is intact, and refuses an older version than its own; the loader decides whose signatures count.

ST's USB loader in ROM (hold `BOOT`) works only on an open chip.

## Locking a chip

No tool does this yet, on purpose: every step has to be tried on bench chips first. Names are those in STM32CubeProgrammer.

| Step | Option bytes | Can it be undone? |
| --- | --- | --- |
| 1. TrustZone on, before anything runs (the loader and firmware are linked for it) | `TZEN=1` | Yes, with a full erase |
| 2. Loader and image written, started, tested | | Yes |
| 3. Secure area: whole bank 1 and 2 | `SECWM1` and `SECWM2` start 0, end 0xFF | Yes |
| 4. Hide pages 0–9 | `HDP1EN=1`, `HDP1_PEND=9` | Yes |
| 5. Write-protect pages 0–7 | `WRP1A` start 0, end 7, `UNLOCK=0` | Only with a full erase, and not after step 7 |
| 6. Fixed start address | `SWAP_BANK=0`, `SECBOOTADD0=0x180000`, `BOOT_LOCK=1` | Only at protection level 0 |
| 7. **Close the debug port** | `RDP=0xCC` | **Never**, unless a password (`OEM2KEY`) was set before. With it, whoever knows the password can take the chip back to level 1 over the debug holes |

Before step 7: the loader must be built with your own key (`HSM_BOOT_KEYS`). `image.py bench` warns about the shared test key, which anyone in the project can sign with.

Then restart, check `80 54 6E 00` (last four bytes: debug closed, loader fixed, key secret, tamper on) and INITIALIZE.

A locked chip also watches the case switch (PC13 to ground = open), its supply, its temperature and faults in its crypto blocks. An alarm restarts it; while the switch stays closed to ground it keeps restarting.

## USB

High speed (480 Mbit/s), smart-card reader and log port as on the other boards. The firmware offers 512-byte packets only, which a port or hub limited to 12 Mbit/s can't use. embassy-usb has no way to describe both.

## Size, and threshold signing

The slot takes a program of up to 842,752 bytes. The firmware with every module is about 655,000, and both signatures take 7,232. With one threshold ML-DSA signer's code linked in, about 27 KB was left before ML-DSA-87 and ML-KEM came in; now it is about 9 KB (added up, not built). That build has no commands, share storage or prompts for threshold signing yet.

```sh
export RUSTUP_TOOLCHAIN=stable       # unless 1.99.1 has the thumbv8m target too
stm32u5/threshold/run.sh size        # links the signer in and compares with the slot
OPT=z stm32u5/threshold/run.sh ram   # one signer on an emulated Cortex-M33, in the RAM left free
```

Both fetch the threshold code from its own branch. `ram` checks every answer against a PC's. Built small, as it has to be here, a signer peaks at 823 KiB for 2 of 3 and 1,265 KiB for 3 of 5 in the smaller mode; the full 3 of 5 runs out of memory. The heaviest step takes 2.4 to 4.8 billion instructions, so at least 15 to 30 seconds at 160 MHz.

## What was tested where

| Part | PC tests | Emulated Cortex-M33 | Real chip |
| --- | --- | --- | --- |
| Applets, crypto, key store, PIN counters | Yes | Yes | No |
| Store on 16-byte flash, power cuts | Yes, every write | Yes, every write of making a key | No |
| Loader decisions, install, rollback | Yes, every write | Yes, seven cuts | No |
| Start-up, command loop, watchdog task on one core | No | Yes | No |
| Update commands | Yes | Yes | No |
| Three copies, one lost | Yes | Yes | No |
| SE052F driver | Yes, against a model | No: "no secure chip" only | No |
| USB on this chip | No | No | No |
| Flash, SAES, noise source, tamper, SPI, I2C, clocks, power | No | No: made-up stand-ins | No |
| Option bytes, hiding the loader, the jump to the image | No | No | No |
| Screen and NEXT button | No driver for this board | | |

First on a bench chip, in this order: start with `TZEN=1` and blink; clocks and USB; a flash write cut short really gives a failed read and not a crash; noise source and SAES; both memory chips; SE052F; the loader's hiding with protection level 0; then one chip taken through every lock.

QEMU 8.2 has no STM32U5. `stm32u5/emu` uses its `mps2-an505` machine with the same processor type and amount of RAM. Its times say nothing about the board.
