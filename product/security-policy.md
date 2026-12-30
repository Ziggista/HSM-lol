# Security policy (draft)

Version 0.1, 30 December 2026. **Self-assessment only. This module is not validated by NIST or any lab, and has not been independently audited.** The layout follows the section order NIST asks for in a FIPS 140-3 security policy, so an assessor can find things. It describes the target in the [product specification](product-spec.md). The "Status" columns say what exists today.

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
- **Versions:** board version 3; firmware pico2hsm with this project's ML-DSA patch, version to be fixed at M1.

## 2. Module specification

**Boundary:** the whole circuit board inside its case. Everything on the board is inside the boundary; the USB cable and the PC are outside.

**Main parts:** RP2354A microcontroller (runs all firmware), NXP SE052F secure element (FIPS 140-3 Level 3, certificate 5139, used as an embedded validated component), two M95P08 memory chips, three buttons, two lights.

**Modes:** one approved mode. The approved-mode firmware build leaves non-approved algorithms out, so there is no switch to get wrong.

### Approved algorithms

| Function | Algorithm | Standard | Where | Status |
| --- | --- | --- | --- | --- |
| Post-quantum signatures | ML-DSA-65: key generation, sign (hedged), verify | FIPS 204 | Main chip, mldsa-native | Built; emulator only |
| Signatures | ECDSA P-256, P-384, P-521; RSA 2048 to 4096; Ed25519 | FIPS 186-5 | Main chip | In upstream |
| Hashing | SHA-256, SHA-384, SHA-512; SHAKE256 inside ML-DSA | FIPS 180-4, FIPS 202 | Main chip | In upstream |
| Encryption of stored keys | AES-256-GCM | SP 800-38D | Main chip | In upstream |
| Backup wrapping | AES-256 key wrap with padding, or AES-256-GCM | SP 800-38F, 38D | Main chip | Planned (fix F5) |
| Key derivation | HKDF-SHA-256 | SP 800-56C | Main chip | In upstream; wider use planned |
| PIN hashing | PBKDF2-HMAC-SHA-256, 16-byte salt | SP 800-132 | Main chip | In upstream |
| Random numbers | HMAC_DRBG SHA-256 | SP 800-90A | Main chip | Planned (fix F2) |
| Random seed | SE052F generator, mixed with the RP2350 generator | SP 800-90B (SE052F) | Both | Planned (M2) |
| Message authentication | HMAC-SHA-256, AES-CMAC | FIPS 198-1, SP 800-38B | Main chip | In upstream |

No algorithm implementation in the main chip has a NIST algorithm certificate. Evidence offered instead: NIST's published test vectors run on the device build.

### Not approved, and left out of the approved build

X25519, secp256k1 user keys, triple-DES, ChaCha20-Poly1305, SHA-1 signatures.

### Not approved, but present and not relied on

- **The chip's secure boot** uses secp256k1. It stays on as an extra layer. The claimed firmware integrity check is the one in section 5.
- **Shamir secret sharing** over GF(2^8) splits the backup key. It is treated as a split-knowledge procedure, and from M2 each share is encrypted with an approved method before output.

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
| User | PIN, 6 to 16 characters | Set at initialisation, 1 to 15, default 3 | Generate keys, sign, read public keys, export wrapped keys, delete keys |
| Security Officer (SO) | SO-PIN, 8 random bytes | 5 | Initialise, reset the user PIN, start and restore the key split, set per-key policy |
| Anyone | Nothing | | Read status and public certificates, run self-tests |

- Attempts are spent before the comparison, so pulling power doesn't give a free try.
- From M2 the attempt limit is enforced inside the SE052F.
- Each signature and each key export also needs a press of APPROVE, unless the SO has turned that off for a key.
- Login state ends on unplugging, reset, or re-selecting the application.

## 5. Firmware security

- **Integrity at start-up:** the firmware verifies a signature over its own image (ML-DSA-65 or ECDSA P-256) before offering any service. Status: planned (fix F1).
- **Loading:** new firmware is loaded through an update command that needs the SO-PIN and a press of APPROVE, or through the boot button inside the case. A locked board runs only images signed by one of its own two keys, whose fingerprints are in its fuses.
- **Signing keys:** each released board has its own working key and spare, held by its owner. (Test boards share one test key, are marked as such, and are not released.) The provisioner deletes their copy at handover. No key is shared between boards, and no slot is left for adding one.
- **Release key:** the start-up signature check uses a separate project release key. It shows the image is the published one and gives no ability to load firmware.
- **No downgrade:** a rollback version in the fuses. Status: upstream supports it for larger boards; to be confirmed for the 2 MB layout.

## 6. Operational environment

Not applicable. The firmware is fixed and the module runs no other code.

## 7. Physical security

- Production-grade parts and board.
- A case sealed so that opening it leaves visible marks. Status: being designed.
- The SE052F has its own tamper resistance (its certificate claims Level 4 physical security per NXP).
- The main chip's flash is inside its package, so there is no separate flash chip to clip onto for the working copy.

## 8. Non-invasive security

No side-channel testing has been done. ML-DSA uses a library tested for secret-independent timing on other processors. Published attacks on this chip family exist (fuse read-out by laser; a side-channel attack on its AES code). This is a stated limit.

## 9. Sensitive security parameters

| Parameter | Made by | Stored | Leaves the module | Wiped by |
| --- | --- | --- | --- | --- |
| Storage secret (64 bytes) | PC tool at provisioning, then discarded | Main chip fuses, read-locked | Never | Cannot be wiped; useless without the rest |
| SE052F storage half (M2) | SE052F | Inside SE052F | Never | Initialise |
| Storage master key | Derived at each start | Memory only | Never | Power off |
| ML-DSA seeds, 32 bytes each | Module's random generator | Key store, AES-256-GCM, three copies | Only wrapped under the backup key | Delete key; initialise |
| Classical private keys | Module's random generator | Same | Only wrapped | Same |
| Backup key (DKEK), 32 bytes | Module's random generator | Key store | Only as 2-of-3 shares | Initialise |
| Shares | Module | Not stored | Once each, at the split; encrypted per holder from M2 | Not held |
| PIN and SO-PIN | Operator | As salted PBKDF2 hashes | Never | Initialise |
| Chip-link keys (M2) | Provisioning | Main chip fuses and SE052F | Never | Not wiped |
| Firmware signing key fingerprints (two) | Provisioning, per board | Main chip fuses | Public | Not secret |
| Firmware signing private keys (two) | Provisioning, per board | **Outside the module,** with the owner | Not applicable | Owner's responsibility |

**Zeroisation:** INITIALIZE (with the SO-PIN) erases every key, the backup key and both PINs in all three copies. Replaced and deleted records are erased, not just unlinked. Status: erase-on-replace is planned with the storage redesign.

**Random numbers:** no key is generated unless the generator seeded correctly at start-up; a failure resets the module.

## 10. Self-tests

| When | Test | Status |
| --- | --- | --- |
| Start-up | Firmware signature check | Planned |
| Before first use | Known-answer tests: ML-DSA-65 key generation, sign, verify; SHA-2; HMAC; AES-GCM; ECDSA; RSA; DRBG | Planned (fix F4) |
| Each ML-DSA key generation | Sign and verify with the new key | Planned |
| Each ML-DSA signature | Verify before output | Done |
| Continuous | Health tests on the raw random source | Planned (fix F3) |
| On demand | Unplug and replug | By design |

Any failure puts the module in an error state: red light, every command refused, until power is removed.

## 11. Life-cycle assurance

- **Source control:** the firmware is a published patch on a fixed upstream commit. Each release records the commit, the build command and image checksums.
- **Delivery and set-up:** the [provisioning procedure](provisioning-procedure.md), with a record per board.
- **Guidance:** the [note for recipients](recipient-note.md) and the [recovery runbook](recovery-runbook.md).
- **Testing:** upstream's test suite, this project's ML-DSA and split tests, the NIST vectors, and an emulator run of two devices. Hardware test evidence: none yet.
- **End of life:** INITIALIZE, then destroy the board.

## 12. Mitigation of other attacks

- Every ML-DSA signature is verified before release, so a fault during signing can't leak the key through a bad signature.
- The chip's glitch detector is enabled at provisioning.
- PIN attempts are counted before comparison.

## Known gaps against Level 1

1. No lab-tested algorithm certificates for the main chip's code.
2. The RP2350's own random source has no SP 800-90B validation; the SE052F's supplies the validated part from M2.
3. Everything marked "Planned" above.
4. No hardware test evidence until real boards exist.
