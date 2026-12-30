# Security policy (draft)

Version 0.2, 30 December 2026 (evening). **Self-assessment only. This module is not validated by NIST or any lab, and has not been independently audited.** The layout follows the section order NIST asks for in a FIPS 140-3 security policy, so an assessor can find things. It describes the target in the [product specification](product-spec.md). The "Status" columns say what exists today. "Built" means it is in the firmware and passes its tests on a PC and in an emulator; **nothing has run on a real board.** "Written" means it uses the SE052F or the share sealing, which are in the release and reviewed but have only been tested against a software model of that chip.

Target: **FIPS 140-3 Level 1 overall**, with stronger features in some areas.

| Area | Target level | Note |
| --- | --- | --- |
| 1 Specification | 1 | |
| 2 Interfaces | 1 | |
| 3 Roles and authentication | 2 | Role-based login |
| 4 Firmware security | 2 | Signature check at start-up |
| 5 Operational environment | Not applicable | Fixed firmware |
| 6 Physical security | 1 | Tamper-evident case aimed at 2 |
| 7 Non-invasive security | 1 | Documented, untested |
| 8 Key management | 1 | |
| 9 Self-tests | 1 | |
| 10 Life-cycle assurance | 1 | |
| 11 Mitigation of other attacks | Claimed | |

## 1. General

- **Name:** DIY PQC HSM (working name).
- **Type:** hardware module, multi-chip standalone.
- **Versions:** board version 3; firmware pico2hsm with this project's changes, branch `firmware`, built with the approved-mode feature set. The exact commit is recorded with each release.
- **Not covered:** board version 4 and its MCX W72 signing chip, and the separate Bitcoin signing build, which needs secp256k1 and so can't be an approved-mode build.

## 2. Module specification

**Boundary:** the whole circuit board inside its case. Everything on the board is inside the boundary; the USB cable and the PC are outside.

**Main parts:** RP2354A microcontroller (runs all firmware), NXP SE052F secure element (FIPS 140-3 Level 3, certificate 5139, used as an embedded validated component), two M95P08 memory chips, three buttons, two lights.

**Modes:** one approved mode. The approved-mode firmware build leaves non-approved algorithms out, so there is no switch to get wrong.

### Approved algorithms

| Function | Algorithm | Standard | Where | Status |
| --- | --- | --- | --- | --- |
| Post-quantum signatures | ML-DSA-65: key generation, sign (hedged), verify | FIPS 204 | Main chip, mldsa-native | Built. All 175 applicable NIST test cases pass on an emulated processor |
| Signatures | ECDSA P-256, P-384, P-521; RSA 2048 to 4096 with PKCS#1 v1.5 or PSS | FIPS 186-5 | Main chip | Built |
| Hashing | SHA-224 to SHA-512; SHAKE256 inside ML-DSA | FIPS 180-4, FIPS 202 | Main chip | Built |
| Encryption of stored keys | AES-256-GCM | SP 800-38D | Main chip | Built |
| Backup wrapping, ML-DSA keys | AES-256 key wrap with padding, key from HKDF | SP 800-38F | Main chip | Built |
| Key derivation | HKDF-SHA-256 | SP 800-56C | Main chip | Built |
| PIN hashing | PBKDF2-HMAC-SHA-256 | SP 800-132 | Main chip | Built |
| Random numbers | HMAC_DRBG SHA-256, reseeded every 1,000 requests | SP 800-90A | Main chip | Built |
| Noise source | The RP2350's generator, with SP 800-90B style health tests | Not validated | Main chip | Built |
| Extra random bytes | 32 bytes from the SE052F mixed in at each start; no entropy claimed for them | SE052F's own certificate | Both | Written |
| Message authentication | HMAC-SHA-256, AES-CMAC | FIPS 198-1, SP 800-38B | Main chip | Built |
| Sealing a share for its holder | ECDH P-256 together with ML-KEM-768 | SP 800-56A, FIPS 203 | Main chip | Written. The ML-KEM code is checked against one fixed vector only |
| Link to the SE052F | SCP03 with AES-128 | GlobalPlatform; inside the SE052F's certificate | Both | Written |

No algorithm implementation in the main chip has a NIST algorithm certificate. Evidence offered instead: NIST's published test vectors, run on the device build where they exist (ML-DSA-65 so far).

### Not approved, and left out of the approved build

Ed25519, X25519, secp256k1 keys and key derivation, triple-DES, SHA-1 signatures, RSA decryption, and shares in clear. ChaCha20-Poly1305 code is in the source but no command calls it. The full list is in the firmware's `docs/APPROVED_MODE.md`.

### Not approved, but present and not relied on

- **The chip's secure boot** uses secp256k1. It stays on as an extra layer. The claimed firmware integrity check is the one in section 5.
- **Shamir secret sharing** over GF(2^8) splits the backup key. It is treated as a split-knowledge procedure. The approved build refuses to give out or accept a share in clear: each is sealed for its holder's key, and for the restoring board's key on the way back (written, not yet in the release).
- **Backups of EC, RSA and AES keys** use the SmartCard-HSM format (AES-CBC and CMAC), so that OpenSC can read them. That key derivation isn't an approved one. ML-DSA backups don't use it.
- **SmartCard-HSM XOR shares** can still enter the device unencrypted.

## 3. Interfaces

One physical port: USB-C, carrying the smart-card (CCID) protocol.

| Logical interface | What |
| --- | --- |
| Data input | Command data: messages to sign, wrapped keys, shares, certificates |
| Data output | Signatures, public keys, wrapped keys, shares, certificates |
| Control input | Command headers; APPROVE, reset and boot buttons |
| Status output | Response status codes; green and red lights |
| Power | USB 5 V |

The debug pads are inside the case and disabled by fuse on a locked board. The boot button allows firmware loading only (section 5).

## 4. Roles, services and authentication

| Role | Logs in with | Attempts | Can do |
| --- | --- | --- | --- |
| User | PIN, 6 to 16 characters | Set at initialisation, 1 to 15, default 3 | Generate keys, sign, read public keys, export wrapped keys, delete keys, repair storage |
| Security Officer (SO) | SO-PIN, 8 random bytes | 5 | Initialise, set a new user PIN, start and restore the key split, set per-key policy, enter update mode, repair storage |
| Anyone | Nothing | | Read status and public certificates, run self-tests |

- Attempts are spent before the comparison, so pulling power doesn't give a free try.
- With the SE052F set up (written, not yet in the release): each PIN is turned into a 16-byte key with PBKDF2 and a fuse secret, sent over the encrypted link, and compared inside the SE052F, which also counts attempts. The main chip's own counter is kept as well. There is no PUK; the SO sets a new user PIN.
- Each use of a private key and each key export also needs a press of APPROVE within 30 seconds. The SO can turn that off for the use of one key, never for export.
- Update mode needs the SO-PIN and a press.
- Login state ends on unplugging, reset, or re-selecting the application.

## 5. Firmware security

- **Integrity at start-up:** the firmware verifies an ML-DSA-65 signature over its own image before offering any service. Status: built. It finds damage; it doesn't keep out other firmware, because its public key is inside the image. Secure boot does that.
- **Loading:** new firmware is loaded through an update command that needs the SO-PIN and a press of APPROVE, or through the boot button inside the case. The command wipes all memory before the chip's loader starts. Status: built, emulator only. A locked board runs only images signed by one of its own two keys, whose fingerprints are in its fuses.
- **Signing keys:** each released board has its own working key and spare, held by its owner. (Test boards share one test key, are marked as such, and are not released.) The provisioner deletes their copy at handover. No key is shared between boards, and no slot is left for adding one.
- **Release key:** the start-up signature check uses a separate project release key. It shows the image is the published one and gives no ability to load firmware.
- **No downgrade:** a rollback version in the chip's own rollback fuses. Status: built as an option and left out of the stage 1 release. Once a board has run a build with it, that board refuses any image without one, so whether stage 2 releases carry it from the start is an open decision.
- **Flash layout:** its signature is not enforced by the chip, because that fuse is left off. The production layout makes the space outside the firmware slots read-only to the loader instead. Untested until a locked board exists.

## 6. Operational environment

Not applicable. The firmware is fixed and the module runs no other code.

## 7. Physical security

- Production-grade parts and board.
- A case sealed so that opening it leaves visible marks. Status: drawn, not printed.
- The SE052F has its own tamper resistance (its certificate claims Level 4 physical security per NXP).
- The main chip's flash is inside its package, so there is no separate flash chip to clip onto for the working copy.

## 8. Non-invasive security

No side-channel testing has been done. ML-DSA uses a library tested for secret-independent timing on other processors. Published attacks on this chip family exist (fuse read-out by laser; a side-channel attack on its AES code). This is a stated limit.

## 9. Sensitive security parameters

| Parameter | Made by | Stored | Leaves the module | Wiped by |
| --- | --- | --- | --- | --- |
| Storage secret (64 bytes) | PC tool at provisioning, then discarded | Main chip fuses, read-locked | Never | Cannot be wiped; useless without the rest |
| SE052F storage secret (written) | Module's random generator, at INITIALIZE | Sealed inside the SE052F, once behind each PIN | Only to the main chip, over the encrypted link, for the right PIN | Initialise |
| Storage master key | Derived at each start | Memory only | Never | Power off |
| ML-DSA seeds, 32 bytes each | Module's random generator | Key store, AES-256-GCM, three copies | Only wrapped under the backup key | Delete key; initialise |
| Classical private keys | Module's random generator | Same | Only wrapped | Same |
| Backup key (DKEK), 32 bytes | Module's random generator | Key store. With the SE052F set up, in memory only while a PIN is verified | Only as 2-of-3 shares | Initialise |
| Shares | Module | Not stored | Once each, at the split, sealed for the holder's key | Not held |
| PIN and SO-PIN | Operator | Without the SE052F: salted PBKDF2 hashes. With it: nothing on the main chip to test a guess against | Never | Initialise |
| Chip-link keys (written) | Derived from the fuse secret at the first INITIALIZE on a provisioned board, replacing NXP's published keys | SE052F; re-derived by the main chip | Never | Not wiped. From then on the SE052F works with that main chip only |
| Firmware signing key fingerprints (two) | Provisioning, per board | Main chip fuses | Public | Not secret |
| Firmware signing private keys (two) | Provisioning, per board | **Outside the module,** with the owner | Not applicable | Owner's responsibility |

**Zeroisation:** INITIALIZE (with the SO-PIN) erases every key, the backup key and both PINs in all three copies. Replaced and deleted records are erased, not just unlinked, including after a power cut. Status: built.

**Random numbers:** no key is generated unless the generator seeded correctly at start-up; a failure resets the module.

## 10. Self-tests

| When | Test | Status |
| --- | --- | --- |
| Before the key store opens | Known-answer tests: SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, AES-CBC, CMAC, AES key wrap, DRBG | Built |
| Before the first command | Known-answer tests: ECDSA, ECDH, ML-DSA-65; firmware signature check. ML-KEM-768 with the share sealing | Built; ML-KEM written |
| Before first RSA use | RSA known-answer test | Built |
| Each new key pair | Sign and verify with the new key | Built |
| Each ML-DSA signature | Verify before output | Built |
| Continuous | Start-up, repetition and proportion tests on the noise source. They see its output after the chip's own conditioning, so they catch a stuck or strongly biased source, not a slow loss | Built |
| On demand | Unplug and replug; a status command reports the result | Built |

A failure before the key store opens makes the board blink red, restart, and stay off USB. Any later failure puts the module in an error state: every command refused until a restart passes.

## 11. Life-cycle assurance

- **Source control:** the firmware is a branch on a fixed upstream commit, in git. Each release records the commit, the build command and image checksums, and a second build gives the same bytes.
- **Delivery and set-up:** the [provisioning procedure](provisioning-procedure.md), with a record per board.
- **Guidance:** the [note for recipients](recipient-note.md) and the [recovery runbook](recovery-runbook.md).
- **Testing:** upstream's test suite, this project's own tests, the NIST ML-DSA vectors, emulator runs with storage damage, power cuts and two devices, and a written desk check of the fuse and boot code. Independent review: the [change review](../review/change-review-2026-12-30.md), which covers milestone 1 only. Hardware test evidence: none yet.
- **End of life:** INITIALIZE, then destroy the board.

## 12. Mitigation of other attacks

- Every ML-DSA signature is verified before release, so a fault during signing can't leak the key through a bad signature.
- The chip's glitch detector is enabled at provisioning.
- PIN attempts are counted before comparison.
- A press of APPROVE for each use of a key.
- The key store is kept in three copies, and the internal copy alone holds the counters, so a rewritten external chip can't bring back old PIN attempts.

## Known gaps against Level 1

1. No lab-tested algorithm certificates for the main chip's code.
2. The RP2350's own random source has no SP 800-90B validation, and it is the only source entropy is claimed for.
3. Classical key backups use the SmartCard-HSM format, whose key derivation isn't approved.
4. The ML-KEM code has not been run against NIST's vectors or audited.
5. Everything marked "Written" above has never met a real SE052F.
6. No hardware test evidence until real boards exist. The SE052F has only been tried as a software model.
