Copy of w72/README.md on branch claude/project-thread-cez963 of github.com/Ziggista/HSM-lol, where the code is (2026-12-30).

# The W72 signing chip (board version 4)

Board version 4 has a second chip, an NXP MCX W72 (MCXW727AMFTBT). Its
EdgeLock enclave makes ML-DSA-65 keys and signs with them. This directory
holds the W72's firmware; the RP2354A's side is
`firmware/src/secure_chip/w72.rs`, built with the feature `rp2354a_v4`.

**None of this has run on a real W72 yet.** The W72's code has been tested on
a PC against a stand-in enclave that follows NXP's manual, and it compiles for
the real chip. Run the [bench image](#the-bench-image) first.

## Two kinds of ML-DSA key

| | Made on the RP2354A (`D5`) | Made in the W72 (`D7`) |
|---|---|---|
| Private key is used in | the RP2354A's memory | the W72's enclave only |
| Backup, 2-of-3 shares | yes | **no** |
| If its chip dies | restore on another board | **the key is gone** |
| Good for | a root CA | an issuing CA the root can replace |

A `D7` key never falls back to the other kind: without its W72 the command
fails with `6F10`.

## What protects a W72 key

- The enclave has no permanent storage. It hands out each key as a blob
  encrypted under a secret of that one chip, and the RP2354A stores the blob
  in its three-copy key store (4 keys at most).
- The user PIN, the APPROVE press, key policy and use counts are checked by the RP2354A,
  as for every other key. The W72 trusts whoever holds the pairing key, so a
  broken RP2354A can ask it for signatures. It can't get the key out.
- On a board whose SE052F is set up, part of each blob is also encrypted under
  a secret that the SE052F gives out only for the right PIN
  (`docs/SECURE_CHIP.md`).
- Link traffic is encrypted and authenticated, with a fresh key for each
  session. A W72 taken off its board signs for nobody.
- The RP2354A verifies each signature before it gives it out.

## Commands

| Command | Data | Auth | Response |
|---|---|---|---|
| `80 54 69 00` | none | none | pairing (0 none, 1 paired, 2 unreadable, 3 enclave broken), life cycle, firmware version (2) |
| `80 54 69 01` | none | SO-PIN and a press | pairs the W72, once |
| `00 46 <ref> 00` | `5F 29 01 D7` | user PIN | public key, as for `D5` |
| `80 68 <ref> D5` | the message | user PIN | signature, 3309 bytes |

`D6` (sign a hash) and WRAP are refused for a W72 key.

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

Tests on a PC, and the RP2354A's image:

```sh
cargo test -p w72-host --target x86_64-unknown-linux-gnu
cargo test --lib --target x86_64-unknown-linux-gnu -p pico2hsm-firmware --features w72
cargo build --release -p pico2hsm-firmware --no-default-features \
    --features rp2354a_v4,rsa,applet-piv,applet-openpgp-curve25519
```

## The bench image

`w72-bench.bin` answers what NXP's documents leave open. Load it at address 0
with a debug probe on the board's SWDIO (PTA0), SWCLK (PTA1), reset, 3.3 V and
GND holes, let it run (nobody has timed it), halt the chip and read the text in
`bench_log` (its address is in `build/w72-bench.elf`; `print bench_log` in
gdb). The last line is `done`. It burns no fuse and writes no flash.

| Question | Line to look at | If the answer is bad |
|---|---|---|
| Does the enclave start without the 32 MHz crystal? | anything at all | "does not load" or "does not open": fit the crystal, or raise the core voltage |
| Is a product key unreadable? | `SECRET key can be read (must be 0)` | stop; don't use the W72 for keys |
| Can its public key still be read? | `public key can be read` | `enclave_generate` must drop NoPlainRead until it has read it |
| Do blobs open again? | `blob into slot 00000008` | nothing works without this |
| Are the rights still there afterwards? | `properties` on that line, against `65 properties` | the check in `enclave_sign` refuses the key |
| How long does a signature take? | `signed and verified` | over 60 s: raise `WORK_MS` in `w72.rs` |
| Does ML-DSA-44 work? | the `44` lines | leave it out |
| Could a key be made elsewhere and brought in? | `written back` | if it is `1`, a backup of W72 keys becomes possible |

The W72's start-up code is NXP's, which turns the chip's analog glitch
detector off. Whether it can stay on is another question for the real chip.

## Setting up a board

The order matters. The keys that encrypt the blobs can change with the W72's
life cycle, so lock it before you pair it or make a key.

1. Load `w72.bin` at address 0 through the debug holes.
2. Try it with development builds of both sides. A development build of the
   RP2354A firmware (`insecure-dev-keystore`) also accepts an unlocked W72.
3. **Can't be undone:** close the W72, so that debug access ends. This needs a
   signed image, the hash of your signing keys in the fuses
   (`CUST_PROD_OEMFW_AUTH_PUK`), then `LIFECYCLE` (fuse 0x0A) set to `0x1F`.
   In the boot loader, set property 34 (FuseProgramVoltage) to 1 before
   burning and **back to 0 straight after**: the supply pin takes the higher
   voltage for 20 seconds in the chip's whole life.
4. Pair: `80 54 69 01`. A release build refuses to pair an unlocked W72.
5. Make keys with `D7`.

Step 3 has no script here yet, and `make` does not sign the image. NXP's SPSDK
does both. Work it out on a spare chip first.

The RP2354A can't load the W72 yet either. The wires for it are there
(BOOT_CONFIG and the same SPI pins), but the code isn't.

The RP2354A pairs with a W72 once. After a change of the RP2354A's storage
key, or of the W72's life cycle, the pairing and all W72 keys are lost.

## The link

| RP2354A | W72 | |
|---|---|---|
| GPIO23 | PTA4 | BOOT_CONFIG, held low |
| GPIO24 | PTB3 | data to the RP2354A |
| GPIO25 | PTB0 | chip select |
| GPIO26 | PTB2 | clock |
| GPIO27 | PTB1 | data to the W72 |
| GPIO28 | PTC5 | READY |
| GPIO29 | PTD0 | reset, open drain |

SPI mode 0, most significant bit first, 1 to 2 MHz, driven by software on the
RP2354A so that SPI1 stays with storage chip A. One frame is one chip-select
period. READY high means a frame is waiting to be read, low that one can be
sent.

A frame is `type | 01 | body length (2, little endian) | body`, 12,288 bytes at
most.

| Type | To the W72 | From the W72 |
|---|---|---|
| 1 greeting | | pairing state, life cycle (4), firmware (2), nonce (32) |
| 2 pair | key (32), in clear, once | HMAC(key, "hsm4 paired" \| nonce) |
| 3 session | nonce (32) | a sealed, empty answer |
| 4 sealed | AES-256-GCM of a request | AES-256-GCM of status and data |
| 5 error | | a code; then silence until a reset |

The RP2354A resets the W72 to start each session. The session keys are
HMAC-SHA256(pairing key, "hsm4 link 1" \| `R` or `W` \| W72's nonce \| RP2354A's
nonce), one for each direction, with a counter as the GCM nonce and the header
as associated data. The pairing key is HKDF(storage master key, "hsm4 w72
pairing v1"), so the RP2354A stores nothing; the W72 keeps it as a blob in the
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
