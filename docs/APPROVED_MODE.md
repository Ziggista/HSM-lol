# Self-tests, the approved-mode build and the APPROVE button

This firmware has not been validated under FIPS 140-3 or tested by a lab.
This page says what follows the standards and what doesn't.

## In every build

| What | How | Where |
|---|---|---|
| Random numbers | HMAC_DRBG with SHA-256 (SP 800-90A), seeded from the chip's TRNG, reseeded after 1,000 requests or 16 KB, whichever is first | `crypto/drbg.rs`, `rng.rs` |
| Noise source checks | Start-up test, repetition count and adaptive proportion (SP 800-90B 4.4); any failure resets the chip | `crypto/drbg.rs` |
| Known-answer tests | SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, AES-CBC, CMAC, AES-KWP and the DRBG before the key store opens; ECDSA, ECDH, ML-DSA-65 and -87, ML-KEM-768 and -1024 before the first command; RSA before its first use | `crypto/selftest.rs` |
| New key pairs | ECDSA and ML-DSA sign and verify once; ML-KEM makes and opens one secret; RSA does one checked private operation | `crypto/asymmetric.rs`, `rsa_pool.rs`, `pqc.rs` |
| Firmware self-check | ML-DSA-87 signature over the image, at every start | `tools/sign-firmware.py` |
| Error state | Any failure refuses every command with `6F5F` until a restart passes | `80 54 64 00 00` reports it |

The status answer is 37 bytes: version (1), 1 = passed, the failed test
(`selftest::Test`), firmware signature (1 good, 2 absent or bad), 1 = approved
mode. An image without a signature runs only in development builds. If a test
fails before the key store opens, the board blinks red for two seconds, restarts
and does not appear on USB.

The firmware self-check finds damage. It does not keep out other people's
firmware, because its public key is inside the image. That is the job of secure
boot (`PROVISIONING.md`).

`docs/evidence/acvp-cortex-m33.txt` is the log of the 510 NIST ACVP vectors that
apply, run on an emulated Cortex-M33: 175 each for ML-DSA-65 and -87 (25 key
generation, 120 signing, 30 verification) and 80 each for ML-KEM-768 and -1024
(25 key generation, 25 encapsulation, 20 decapsulation, 10 key checks). To repeat it, build `pqc/m33` for
`thumbv8m.main-none-eabihf` and run `acvp` in QEMU's `mps2-an505` machine.

## Switched off

NIST's [transitions page](https://csrc.nist.gov/projects/crypto-transitions/timelines)
(read on 2026-12-31) lists these as deprecated now, and as disallowed for new
signatures and key agreement after 2027. No build has them unless it asks for
the feature `deprecated-algorithms`. No ready-made image does. The code for P-256
and secp256k1 is not in the image either, which saves about 51 KB.

| Off | Instead | What stops working |
|---|---|---|
| P-256, secp256k1, Brainpool curves | P-384, P-521, ML-DSA-87 | Making, importing and using such keys. A stored one stays, but can't sign |
| Ed25519 and X25519 (OpenPGP) | P-384, P-521 or RSA | GnuPG and SSH keys on those curves |
| BIP32 and SLIP-0010 derivation | - | Wallet-type keys |
| SHA-1 and SHA-224 signatures | SHA-256 or longer | Very old certificate and card software |
| RSA signing of a block that isn't PKCS#1 v1.5 with SHA-256 or longer, or PSS | - | TLS 1.0 and 1.1 logins, software that pads in its own way |
| HMAC keys under 128 bits | Longer keys | - |
| 3DES for the PIV management key | AES-192 (algorithm `0A`), same default key | PIV tools that only know 3DES |
| Backups in the SmartCard-HSM format (AES-CBC and a separate MAC) | AES-256 key wrap (KWP), key by HKDF-SHA-384 | A real SmartCard-HSM can't read a new backup of an EC, RSA or AES key |
| Sending the DKEK from board to board, member certificates and state hashes (`80 54` with P1 `35` to `38`, `3A`, `3B`, `3D`, `45`, `46`, `49`, `4A`); they use P-256 keys | Sealed shares (`mldsa-ca.py split`) | The cluster and sync daemon |
| Sealing shares for a version 1 key (P-256 and ML-KEM-768) | Version 2 keys | New splits for old holder keys |

Still on: restoring backups in every older format. A backup of a key on a curve
that is off is refused with `6A81`. Old signatures are checked on the computer,
which also opens shares sealed for old keys; neither needs the board.

`mldsa-ca.py modules` warns if a board holds keys that need the feature. To
have it back: `tools/modules.py build OUT --only rsa+deprecated`, or add
`deprecated-algorithms` to the Cargo features (`applet-openpgp-curve25519` turns it on too).

Not ours to switch off: the RP2350's boot ROM checks firmware with secp256k1 and
knows nothing else. The firmware checks itself with ML-DSA-87 after that.

## What is left of the algorithms that end in 2030

Australia's ISM guidelines accept ML-DSA-65, ML-KEM-768, SHA-256, RSA and
elliptic curves only until 2030, and ask for ML-DSA-87, ML-KEM-1024, SHA-384 or
-512 and AES-256 after that. New keys, new share holders and the firmware's own
check use the longer ones. These don't:

| Where | What | Why |
|---|---|---|
| Start-up of RP2350 boards (versions 1 to 4) | secp256k1 signature | The boot ROM knows nothing else |
| Keys in board version 4's W72 | ML-DSA-65 | The only set its firmware here has |
| Random generator, key store, PIN records, check values of the DKEK | SHA-256 | Changing them would lose every stored key |
| Backups of ML-DSA-65 keys, share keys of version 1 | SHA-256, ML-KEM-768 | So that those made earlier still open |

An old holder key keeps its strength. For version 2, make new holder keys and do
a new split, which needs a new DKEK and new backups.

## Approved mode (`--features approved-mode`)

Refuses more than the default build. It can't be combined with
`deprecated-algorithms`.

| Left out or refused | Instead |
|---|---|
| RSA decryption, because the card can't tell PKCS#1 v1.5 from OAEP | ECDH |
| DKEK shares in clear, out or in (`80 54 62`, `80 54 63 00`, and KEY DOMAIN with a 32-byte share, `6985`) | Shares sealed for each holder and for the restoring board |
| AES-GCM encryption with a nonce from the computer (`6D00`) | P1 `03`: the board makes the nonce |

The ChaCha20-Poly1305 functions in the source are called by no command.

Still not approved in this mode:

- The ML-DSA and ML-KEM code (mldsa-native and mlkem-native, portable C) passes
  NIST's vectors, but no lab has tested it in this firmware.
- For a PSS block padded by the host, the device can't see which hash was used.
- The firmware has no SP 800-90B entropy assessment of its own. ST has one for
  the STM32H7S3 (certificate E255); the ball board sets the block as it says and
  reads the settings back. The TRNG's raw samples can't be read
  continuously, so the health tests in `drbg.rs` see the output after the
  block's own decorrelation. They catch a stuck or strongly biased source, not
  a slow loss of entropy.
- The TRNG is the only noise source. Upstream also hashed in low ADC bits, with
  no estimate of what they were worth; this version doesn't. On boards with a
  secure chip, 32 bytes from its generator are mixed in at each start, and no
  entropy is claimed for them ([SECURE_CHIP.md](SECURE_CHIP.md)).

### How keys are made from other keys

Two methods go by the name HKDF here, and NIST covers both halves:

| Step | NIST text |
|---|---|
| Extract: HMAC(salt, secret) | SP 800-133 rev 2, section 6.3, key extraction from key material |
| Expand | SP 800-108 rev 1, feedback mode, counter of 8 bits, empty first block |

A lab has to agree with this reading.

### On the ball board: `approved-release`

`cargo build --release -p hsm-h7 --no-default-features --features approved-release`
in `stm32h7` is this mode for a closed chip. It leaves out more, and the
compiler refuses to put it back:

| Left out | Why |
|---|---|
| M-of-N signing | Not a NIST method |
| PIV and OpenPGP cards | They start with PINs that everyone knows, and their PIN counts aren't held by the SE052F. The PIV management key also lies in clear in the key store |
| The bench's key store | Its key can be worked out by anyone |

So Windows logon, GnuPG and M-of-N need the ordinary build.

## The APPROVE button (`approve-button`, part of `rp2354a_raid`)

A button from GPIO 16 to ground must be pressed once for:

- every use of a private or secret key, in all three applets
- every key export, the start of a DKEK split and sending the DKEK to a peer
- a change to a key's need for a press, and update mode

The green light blinks while the device waits, for up to 30 seconds. Without a
press the red light flashes and the answer is `6600`; no use is counted.

The security officer can turn the button off for one key with
`80 54 65 <ref> 01 01` (`00` turns it on again; no data reads it). For PIV, use
touch policy "never" when the key is made. Export always needs a press.

## Update mode

`80 54 66 00 00` with the SO-PIN and a press restarts into BOOTSEL, for a board
whose case hides the boot button. All RAM is wiped first, because BOOTSEL can
read RAM and a restart doesn't clear it.
