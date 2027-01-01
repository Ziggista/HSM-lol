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
| `stm32u5/app` | The firmware for the board, or for ["Large" rev C](#large-rev-c): pins, clocks, USB (538 KB of its 824 KB) |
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
python3 image.py new-key owner            # owner.seed: back it up
python3 image.py public owner             # for HSM_BOOT_KEYS
python3 image.py make $B/hsm-u5 hsm.bin --key owner --security 1 --release 2.3.0
python3 image.py bench $B/loader-u5 hsm.bin all.bin      # for 0x08000000, new chip
```

## Start-up

The chip's boot ROM checks no signatures. It can only be told to always start at one address, so the first check is our own loader:

1. With the option bytes below, every start goes to the loader at 0x0C000000, in pages that can't be written.
2. The loader checks the option bytes. If the debug port is closed but another lock is missing, it stops.
3. If a signed image is waiting, not older than the lowest accepted version, it is installed. A power cut at any point starts the copy again.
4. The loader tests its SHA-384 and ML-DSA-87 code against known answers. Then the installed image's ML-DSA-87 signature, its SHA-384 hash and its version are checked twice, with a random pause between.
5. The lowest accepted version goes up to this image's. There is no way down.
6. The loader hides its own pages and the version log until the next reset, checks that they read as zero, and starts the image.

**There is one installed image and no way back to the one before.** A signed image that doesn't work makes a locked device useless, so try each release on an open board first.

Red light instead of a start: one blink = no good image, two = too old, three = the version log can't be written, four = half-locked chip, five = the signature check itself doesn't work.

## Flash

| Pages (8 KB) | What | After start-up |
| --- | --- | --- |
| 0–7 | Loader | Hidden, never writable |
| 8–9 | Lowest accepted version | Hidden |
| 10–112 | Installed image, 824 KB | Running |
| 113–215 | Waiting image, 824 KB | Written by an update |
| 216–255 | PIN counters, binding, RSA key pool, tag log | |
| 256 | Mark of a wipe that isn't finished | Blank |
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

## "Large" rev C

```sh
cargo build --release -p hsm-u5 --features large
```

The same firmware with this board's pins, in `app/src/large.rs`. **Don't load the version 5 build on it, or this one on version 5:** two wires of the 64 MB flash are version 5's lights.

### The screen and the APPROVE lights

The screen says what waits for a press, such as `Sign`, `Key 1`, `ML-DSA`. The lights beside both `APPROVE` buttons are on exactly while a press would count. They stay dark if the button was already held down when the request came, until it is let go. They go out when the request is approved, refused or times out.

### Zeroise

1. Turn DIP switch 5 on. The screen says `ZEROISE ARMED` and the lights come on. From here every command is refused with `6985`, and a request that was waiting for a press is refused.
2. Hold `APPROVE` for 10 seconds. The screen counts down. Let go, or turn the switch off, and nothing has happened.
3. The board restarts and wipes: key store, PIN counters, binding, RSA key stock and all of both backup chips, then the secrets in the SE052F. It reads everything back. The 64 MB flash is checked too, and erased if it isn't blank, which can take 17 minutes. This firmware stores nothing there yet.
4. At `ALL KEYS WIPED`, turn switch 5 off. The board starts as a new one.

- **Pulling the plug doesn't stop it.** A mark in flash makes every start carry on until all of it is gone. There is no USB until then.
- **It never says "wiped" while a copy is left.** It says `WIPE NOT DONE` and names what is left: `Main`, `A`, `B` or `SE052F`. `APPROVE` tries again. If a memory chip is dead for good, the board stays like this until the chip is replaced, because nobody can say what is still on it.
- **With the backup lock on (switch 8), the countdown doesn't start.** The screen says to turn it off. If it goes on later, the wipe ends in `WIPE NOT DONE`.
- **The W72 isn't wiped**, because this firmware can't talk to it yet. If it has power, the last screen says `W72 NOT wiped`.
- The firmware itself stays, and so does an update that waits. Neither is secret.
- A long command, such as making an RSA-4096 key, has to end before the switch is noticed.
- It works without a screen too. The lights blink during the countdown. Then red blinks during the wipe, steady red means not done, and steady green means done.

### Backup lock

Turn DIP switch 8 on at any time. The firmware then sets both chips' write protection, and the switch holds it: nothing can be written or erased there until the switch is off. Keys made meanwhile are only on the main chip, and the screen says `Backups behind`, with the red light. Turning it off brings both chips up to date within seconds.

### Debug lights and the build marker

| Light | On when |
| --- | --- |
| 0 | A self-test failed; every command is refused |
| 1 | The key store doesn't work |
| 2, 3 | Backup A, B is missing, broken or behind |
| 4, 5 | Never |
| 6, 7 | Checksum of the installed image's build marker; both dark without one |

They show nothing that comes from a key or a PIN. During a wipe they stay as they were.

**The marker** is four bytes at offset 80 of an image's signed header, put there by `image.py make` before signing. Just before the lights' byte goes to the light chip, a short assembly routine (`firmware/src/port/marker.rs`) reads the marker and puts its 2-bit checksum on lights 6 and 7: all 16 pairs of bits XORed together, light 7 the higher bit of each pair.

The firmware doesn't know the value and its source doesn't give it. Keep it in a file outside the repository, as 8 hex digits, on the computer that signs:

```sh
export HSM_MARKER_FILE=/full/path/to/marker      # never commit it
python3 image.py make $B/hsm-u5 hsm.bin --key owner --security 1 --release 2.3.0
python3 image.py check hsm.bin --public ...      # says which lights will be on
```

- **Both dark** means no marker, or firmware loaded over the debug port without a header. One marker in four also has checksum 0, and `image.py` points it out.
- **It is a label, not protection.** Anyone who has an image can read the marker in it, and one wrong marker in four shows the same lights. Which images start is decided by the loader and the ML-DSA-87 signature alone.
- **Only the lights change.** The loader takes any marker, and keys, signing and self-tests don't look at it.
- No tool prints the value, and changing it needs no new build, only a new signature.

### PINs on the box's keys

With the key board plugged in, PINs are typed on the box and never cross USB. That is how it comes; every applet refuses a PIN from the computer with `6985` then, which costs no attempt.

- **Typing.** The screen names the PIN and shows a star for each character. `0` to `9` and `A` to `F` type, BACK deletes and, with nothing typed, cancels, ENTER ends. New PINs are typed twice. 60 seconds without a key end it. DIP switches 1 to 3 have to be on for the keys to work.
- **What PINs can be.** User PIN 6 to 16 characters, SO-PIN 16, PIV PIN 6 to 8 digits, PIV's PUK 6 to 8, OpenPGP 6 to 16 (its admin PIN 8 to 16). A PIN with any other character can't be typed.
- **One key at a time.** Two keys held together type nothing, because with three the wiring can show a fourth. So fast, overlapping typing loses characters; the stars show it.
- **Who checks.** The same code as before: the SE052F for the SmartCard-HSM PINs where it is fitted, the main chip alone for PIV and OpenPGP.
- **From the PC.** `mldsa-ca.py` and our PKCS#11 driver ask for the entry (`80 5C`, `docs/SC_HSM_APDU_REFERENCE.md`), and OpenSC, or any program that knows readers with a PIN pad, does it the standard way. A first set-up is `mldsa-ca.py set-up`; `sc-hsm-tool --initialize` sends PINs over USB, so it is refused.
- **For a login with nobody there**, such as OpenBao's: `mldsa-ca.py pins-from pc`, with the SO-PIN and a press. A program on the computer can then read PINs again. `pins-from box` goes back. Unplug the box once after either, so that the computer sees the change.

`firmware/src/port/keypad.rs` reads the keys, `pin_pad.rs` does the rest.

### What this board has that the firmware doesn't use yet

| Part | State |
| --- | --- |
| 64 MB flash | Checked and erased by a wipe. No keys are stored there |
| `SERIAL USB` port | Silent. The [two-letter commands](SERIAL_CLI.md) exist and run on the emulated board, but this board's port isn't connected to them yet |
| W72 | No link to it, not even a wipe |
| Clock and coin cell | Not set or read |
| Switch 7 | Not read |

## Size, and threshold signing

The slot takes a program of up to 842,752 bytes. The firmware for "Large" with every module is 551,116, and both signatures take 7,232. With one threshold ML-DSA signer's code linked in, 102,320 bytes are left (built and measured on 2026-12-31). M-of-N signing itself is only for the ball board: [threshold/README.md](../threshold/README.md).

What made that room, measured on the build for "Large":

| Change | Saved |
| --- | --- |
| P-256 and secp256k1 left out of builds without `deprecated-algorithms` | 51,976 bytes |
| One version of the `sha2` crate instead of two | 29,208 bytes |
| Its compact form (`sha2/force-soft-compact`) | 10,976 bytes |

The compact form needs 62 instructions a byte for SHA-256 instead of 49, and 99 instead of 108 for SHA-512, counted in the emulator on 16 KB. It has not been timed on the chip.

```sh
export RUSTUP_TOOLCHAIN=stable       # unless 1.99.1 has the thumbv8m target too
BOARD=large stm32u5/threshold/run.sh size   # links the signer in and compares with the slot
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
| Zeroise, APPROVE lights, backup lock | Yes: hold, mark, power cuts, locked and dead chips, SE052F model | Yes, with a stand-in for the panel | No |
| PIN entry on the keys | Yes: a model of the wires and diodes, every pair and triple of keys, the SE052F model | Yes, with the same model of the keys; OpenSC, OpenSSL and `mldsa-ca.py` through a stand-in for USB | No |
| [Two-letter commands](SERIAL_CLI.md) | Yes | Yes | No |
| Build marker, debug lights | No | Yes, all four checksums; not the light chip | No |
| "Large" rev C: its pins, light chip, screen, 64 MB flash | Screen text only | No | No |
| Version 5's screen and NEXT button | No driver | | |

First on a bench chip, in this order: start with `TZEN=1` and blink; clocks and USB; a flash write cut short really gives a failed read and not a crash; noise source and SAES; both memory chips; SE052F; the loader's hiding with protection level 0; then one chip taken through every lock.

QEMU 8.2 has no STM32U5. `stm32u5/emu` uses its `mps2-an505` machine with the same processor type and amount of RAM. Its times say nothing about the board.
