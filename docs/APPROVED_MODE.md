# Self-tests, the approved-mode build and the APPROVE button

This firmware has not been validated under FIPS 140-3 or tested by a lab.
This page says what follows the standards and what doesn't.

## In every build

| What | How | Where |
|---|---|---|
| Random numbers | HMAC_DRBG with SHA-256 (SP 800-90A), seeded from the chip's TRNG, reseeded every 1,000 requests | `crypto/drbg.rs`, `rng.rs` |
| Noise source checks | Start-up test, repetition count and adaptive proportion (SP 800-90B 4.4); any failure resets the chip | `crypto/drbg.rs` |
| Known-answer tests | SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, AES-CBC, CMAC, AES-KWP and the DRBG before the key store opens; ECDSA, ECDH, ML-DSA-65 and ML-KEM-768 before the first command; RSA before its first use | `crypto/selftest.rs` |
| New key pairs | ECDSA and ML-DSA sign and verify once; RSA does one checked private operation | `crypto/asymmetric.rs`, `rsa_pool.rs`, `pqc.rs` |
| Firmware self-check | ML-DSA-65 signature over the image, at every start | `tools/sign-firmware.py` |
| Error state | Any failure refuses every command with `6F5F` until a restart passes | `80 54 64 00 00` reports it |

The status answer is 37 bytes: version (1), 1 = passed, the failed test
(`selftest::Test`), firmware signature (1 good, 2 absent or bad), 1 = approved
mode. An image without a signature runs only in development builds. If a test
fails before the key store opens, the board blinks red for two seconds, restarts
and does not appear on USB.

The firmware self-check finds damage. It does not keep out other people's
firmware, because its public key is inside the image. That is the job of secure
boot (`PROVISIONING.md`).

`docs/evidence/acvp-mldsa65-cortex-m33.txt` is the log of all 175 NIST ACVP
vectors for ML-DSA-65 that apply (25 key generation, 120 signing, 30
verification), run on an emulated Cortex-M33. To repeat it, build `pqc/m33` for
`thumbv8m.main-none-eabihf` and run `acvp` in QEMU's `mps2-an505` machine.

## Approved mode (`--features approved-mode`)

Use `applet-openpgp`, not `applet-openpgp-curve25519`; the build refuses both.

| Left out or refused | Instead |
|---|---|
| Ed25519 and X25519 (OpenPGP) | P-256, P-384, P-521 |
| secp256k1 keys, BIP32 and SLIP-0010 derivation | - |
| SHA-1 signatures and digests under 28 bytes | SHA-224 or longer |
| RSA signing of a block that isn't PKCS#1 v1.5 with SHA-2, or PSS | - |
| RSA decryption, because the card can't tell PKCS#1 v1.5 from OAEP | ECDH |
| DKEK shares in clear, out or in (`80 54 62`, `80 54 63 00`) | Shares sealed for each holder and for the restoring board |
| Triple-DES PIV management key | AES-192 (algorithm `0A`), same default key |

The ChaCha20-Poly1305 functions in the source are called by no command.

Still not approved in this mode:

- Backups of EC, RSA and AES keys use the SmartCard-HSM format (AES-CBC and
  CMAC with SHA-256(DKEK \|\| counter)), so that OpenSC can read them. ML-DSA
  backups use HKDF and AES-256 KWP.
- SmartCard-HSM XOR shares (KEY DOMAIN) enter the device unencrypted.
- ML-KEM-768 (the `ml-kem` crate) is checked against OpenSSL with one fixed
  vector. It has not been run against the NIST ACVP vectors, and its authors say
  it has had no independent audit.
- For a PSS block padded by the host, the device can't see which hash was used.
- The TRNG has no SP 800-90B entropy assessment. Its raw samples can't be read
  continuously, so the health tests in `drbg.rs` see the output after the
  block's own decorrelation. They catch a stuck or strongly biased source, not
  a slow loss of entropy.
- The TRNG is the only noise source. Upstream also hashed in low ADC bits, with
  no estimate of what they were worth; this version doesn't. On boards with a
  secure chip, 32 bytes from its generator are mixed in at each start, and no
  entropy is claimed for them ([SECURE_CHIP.md](SECURE_CHIP.md)).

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
