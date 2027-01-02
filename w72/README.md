# The W72 signing chip (family 6, ball version)

The ball board has a second chip, an NXP MCX W72 (MCXW727AMFTBT). Its
EdgeLock enclave makes ML-DSA-87 keys and signs with them. This directory
holds the W72's firmware. The main chip's side is
`firmware/src/secure_chip/w72.rs` (the link), `firmware/src/protocol/sc_hsm/w72_pin.rs`
(the PIN) and `stm32h7/app/src/w72.rs` (the wires), built with the feature `w72`.
It began on board version 4, which had another main chip.

**None of this has run on a real W72 yet.** The W72's code has been tested on
a PC against a stand-in enclave that follows NXP's manual, and together with the
main chip's finished firmware on a model of the whole board. It compiles for
the real chip. Run the [bench image](#the-bench-image) first.

## Two kinds of ML-DSA-87 key

| | Made in the main chip (`D8`) | Made in the W72 (`DC`) |
|---|---|---|
| Private key is used in | the main chip's memory | the W72's enclave only |
| PIN | the box's | the W72's own, with DIP switch 7 on |
| Backup, 2-of-3 shares | yes | **no** |
| If its chip dies | restore on another board | **the key is gone** |
| Good for | a root CA | an issuing CA the root can replace |

A `DC` key never falls back to the other kind: without its W72 the command
fails with `6F10`. The PC tool and the serial commands refuse to make a root
with one.

## What protects a W72 key

- The enclave has no permanent storage. It hands out each key as a blob
  encrypted under a secret of that one chip, and the main chip stores the blob
  in its three-copy key store (4 keys at most).
- Part of each blob is also encrypted under a secret that the board's SE052F
  gives out only for the W72's PIN. The SE052F counts the wrong ones. Without an
  SE052F there is no such PIN, and no key.
- The PIN, the APPROVE press, key policy and use counts are checked by the main
  chip, as for every other key. The W72 trusts whoever holds the pairing key, so
  a broken main chip can ask it for signatures while the PIN is open. It can't
  get the key out.
- **The officer can set a new W72 PIN.** For that, a copy of the PIN's secret is
  kept under the one that the SO-PIN opens. The firmware keeps the box's user out
  of it, not a separate chip.
- Link traffic is encrypted and authenticated, with a fresh key for each
  session. A W72 taken off its board signs for nobody.
- The main chip verifies each signature before it gives it out.

## Commands

| Command | Data | Auth | Response |
|---|---|---|---|
| `80 54 69 00` | none | none | pairing (0 none, 1 paired, 2 unreadable, 3 enclave broken), life cycle, firmware version (2) |
| `80 54 69 01` | none | SO-PIN and a press | pairs the W72, once |
| `80 54 69 02` | none | none | switch 7 on, PIN set, tries left, PIN verified, then the numbers of the W72's keys |
| `00 2C 02 81` | the new PIN | SO-PIN, switch 7 on | sets the W72's PIN |
| `00 46 <ref> 00` | `5F 29 01 DC` | W72 PIN and a press | public key, as for `D8` |
| `80 68 <ref> D8` | the message | W72 PIN | signature, 4627 bytes |

`D9` (sign a hash) and WRAP are refused for a W72 key. From a PC or a terminal:
[docs/STM32H7.md](../docs/STM32H7.md#the-w72-and-switch-7).

## Build

Needs `arm-none-eabi-gcc`, `git` and `make`.

```sh
cd w72
./fetch.sh   # NXP's sources, at fixed commits, into w72/nxp/ (not in git)
make         # build/w72.bin and build/w72-bench.bin
```

`fetch.sh` also gets the enclave firmware that the W72 must load at each
start. It is under NXP's own licence, not an open one, so it is not in this
repository. Read `nxp/sss/firmware/LICENSE` before you give anyone an image or
a board that contains it.

Tests on a PC, and the main chip's image with the tests of both on the modelled board:

```sh
cargo test -p w72-host --target x86_64-unknown-linux-gnu
cargo test --lib --target x86_64-unknown-linux-gnu -p pico2hsm-firmware \
    --no-default-features --features stm32h7s3,serial-cli,rsa,w72 w72
cd stm32h7 && cargo build --release -p loader-h7 && cargo build --release -p hsm-h7
python3 -m pytest tests/test_whole.py -k w72       # needs U5_BOOT_KEY
```

## The bench image

`w72-bench.bin` answers what NXP's documents leave open. Load it at address 0
with a debug probe on the W72's own row (J8), with DIP switch 6 on, let it run (nobody has timed it), halt the chip and read the text in
`bench_log` (its address is in `build/w72-bench.elf`; `print bench_log` in
gdb). The last line is `done`. It burns no fuse and writes no flash.

| Question | Line to look at | If the answer is bad |
|---|---|---|
| Does the enclave start without the 32 MHz crystal? | anything at all | "does not load" or "does not open": fit the crystal, or raise the core voltage |
| Is a product key unreadable? | `SECRET key can be read (must be 0)` | stop; don't use the W72 for keys |
| Can its public key still be read? | `public key can be read` | `enclave_generate` must drop NoPlainRead until it has read it |
| Do blobs open again? | `blob into slot 00000008` | nothing works without this |
| Are the rights still there afterwards? | `properties` on that line, against `87 properties` | the check in `enclave_sign` refuses the key |
| How long does a signature take? | `signed and verified` | over 60 s: raise `WORK_MS` in `w72.rs` |
| Could a key be made elsewhere and brought in? | `written back` | if it is `1`, a backup of W72 keys becomes possible |

The W72's start-up code is NXP's, which turns the chip's analog glitch
detector off. Whether it can stay on is another question for the real chip.

## Setting up a board

The order matters. The keys that encrypt the blobs can change with the W72's
life cycle, so lock it before you pair it or make a key.

1. Load `w72.bin` at address 0 through the debug holes.
2. Try it while the main chip is open too: only then does its firmware accept an
   unlocked W72.
3. **Can't be undone:** close the W72, so that debug access ends. This needs a
   signed image, the hash of your signing keys in the fuses
   (`CUST_PROD_OEMFW_AUTH_PUK`), then `LIFECYCLE` (fuse 0x0A) set to `0x1F`.
   In the boot loader, set property 34 (FuseProgramVoltage) to 1 before
   burning and **back to 0 straight after**: the supply pin takes the higher
   voltage for 20 seconds in the chip's whole life.
4. Pair: `WP` on the serial port, or `80 54 69 01`. A closed main chip refuses
   to pair an unlocked W72.
5. Switch 7 on, `NP` for its PIN, then `GK`.

Step 3 has no script here yet, and `make` does not sign the image. NXP's SPSDK
does both. Work it out on a spare chip first.

The main chip can't load the W72 yet either. The wires for it are there
(BOOT_CONFIG and the same SPI pins), but the code isn't.

A wipe (switch 5, then `APPROVE` for 10 seconds) makes the W72 forget the pairing,
if it has power; then it can be paired again. After a change of its life cycle, the
pairing and all W72 keys are lost for good.

## The link

| STM32H7S3 | W72 | |
|---|---|---|
| PM8 | PTA4 | BOOT_CONFIG, held low |
| PM14 | PTB3 | data to the main chip |
| PM12 | PTB0 | chip select |
| PM11 | PTB2 | clock |
| PM13 | PTB1 | data to the W72 |
| PA8 | PTC5 | READY, pulled up on the board |
| PA11 | PTD0 | reset: driven low or let go, never high |

DIP switch 6 cuts the W72's power. The main chip lets go of all these wires
whenever it isn't using the W72, and at once when the switch goes off, so that none
of them feeds it.

SPI mode 0, most significant bit first, 1.5625 MHz (SPI5). One frame is one chip-select
period. READY high means a frame is waiting to be read, low that one can be
sent. After a reset it is high until the W72 has started.

A frame is `type | 01 | body length (2, little endian) | body`, 12,288 bytes at
most.

| Type | To the W72 | From the W72 |
|---|---|---|
| 1 greeting | | pairing state, life cycle (4), firmware (2), nonce (32) |
| 2 pair | key (32), in clear, once | HMAC(key, "hsm4 paired" \| nonce) |
| 3 session | nonce (32) | a sealed, empty answer |
| 4 sealed | AES-256-GCM of a request | AES-256-GCM of status and data |
| 5 error | | a code; then silence until a reset |

The main chip resets the W72 to start each session. The session keys are
HMAC-SHA256(pairing key, "hsm4 link 1" \| `R` or `W` \| W72's nonce \| main chip's
nonce), one for each direction, with a counter as the GCM nonce and the header
as associated data. The pairing key is HKDF(storage master key, "hsm4 w72
pairing v1"), so the main chip stores nothing; the W72 keeps it as a blob in the
last 8 KB of its flash.

The pairing key crosses the board in clear, once. Pair a board while it is in
your hands.

## Files

| | |
|---|---|
| `src/enclave.c` | NXP's enclave calls, and which rights a key gets |
| `src/device.c` | frames, sessions, commands |
| `src/bench.c` | the bench image's work |
| `target/` | clocks, pins, SPI, flash, `main` |
| `vendor/sss/` | NXP's headers (BSD-3-Clause) for the tests on a PC |
| `host/` | the stand-in enclave and those tests |
