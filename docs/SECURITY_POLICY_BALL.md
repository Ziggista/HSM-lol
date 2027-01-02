# Security policy: family 6, ball version

Version 0.1, 1 January 2027. **Draft and self-assessment. NIST hasn't validated this box, no lab has seen it, and no board exists yet.** The sections follow the order that SP 800-140B asks for. How each claim is proven is in [NIST policies](NIST_POLICIES.md).

Target: FIPS 140-3 Level 1. This page describes the **approved release** only. The ordinary build and the bench build aren't covered.

## 1. General

| | |
| --- | --- |
| Name | DIY PQC HSM, family 6, ball version |
| Kind | Hardware module, several chips, standalone |
| Firmware | `hsm-h7` built with `approved-release`, and `loader-h7`. The commit is recorded with each release |
| Board | `hsm-board-v6/ball` on `main`, revision A, with rev C's key board |
| Area 5, operational environment | Fixed firmware. No other program can be loaded |
| Area 8, non-invasive security | Not claimed, not measured |

## 2. The module

**Boundary:** the case with both circuit boards and everything on them. The USB cables, the PC and the terminal are outside.

### Parts that matter for security

| Part | On the board | What it does |
| --- | --- | --- |
| STM32H7S3L8H6H, chip revision B | U1 | Runs the loader and the firmware. Random source with entropy certificate E255. Its hidden key makes half of the store key |
| SE052F2HN2/Z019HJ | U6 | Counts wrong PINs, keeps the other half of the store key and the secret behind the PINs. Certificate 5139 |
| W25Q512JVEIQ, 64 MB | U7 | Firmware and key store. Not trusted |
| M95P32, 4 MB, two | U3, U4 | A copy of both. Not trusted |
| APS256XXN-OB9-BG, 32 MB | U13 | Working memory for the program code. No keys |
| MCXW727 | U10 | Fitted, but this build (`approved-release`) has no code for it and lets go of its wires. No keys |
| CH340C | U8 | Serial port. Sees text only |
| TCA9555 | U12 | Lights, and the DIP switches |

Libraries: `stm32h7/Cargo.lock` is the full list, with exact versions. ML-DSA is mldsa-native and ML-KEM is mlkem-native 2.1.0, both in `pqc/vendor` with their commits.

### Modes

There is one mode, the approved one, and no switch to leave it. What isn't approved is left out when the firmware is built. `80 54 64 00 00` answers with byte 5 = 1 in this build. That single sign stands for every service.

### Algorithms

None has a NIST algorithm certificate yet.

| Algorithm | Standard | Used for |
| --- | --- | --- |
| ML-DSA-87, -65 | FIPS 204 | Signatures. The firmware's own signature |
| ML-KEM-1024, -768 | FIPS 203 | Sharing secrets. Sealing shares |
| ECDSA, ECDH: P-384, P-521 | FIPS 186-5, SP 800-56A | Signatures. Key agreement. Sealing shares (P-384) |
| RSA 2048 to 4096, signing | FIPS 186-5 | Signatures |
| AES-256-GCM | SP 800-38D | Key store, with nonces made in the box. A service for the PC, also with the box's nonce |
| AES-CBC, CTR, CMAC | SP 800-38A, 38B | Service for the PC |
| AES-256 KWP | SP 800-38F | Backups and shares |
| SHA-256, -384, -512, HMAC | FIPS 180-4, 198-1 | Throughout |
| PBKDF2 | SP 800-132 | PINs: 10,000 rounds, 128-bit random salt |
| HKDF | SP 800-56C; 800-133 with 800-108 | Share keys. Store and backup keys |
| HMAC_DRBG, SHA-256 | SP 800-90A | All random numbers |

## 3. Interfaces

| Port | In | Out |
| --- | --- | --- |
| `PC`, USB-C | Smart-card commands, data, power | Answers, status codes |
| `SERIAL USB`, USB-C | Two-letter commands, text blocks | Text. No power to the board |
| Keys and `OK` | PINs, paper share digits | |
| `APPROVE` | Consent to one action | |
| DIP switches | Keys on, wipe (5), W72 power (6), backup lock (8). 7 does nothing in this build | |
| Screen and lights | | What is being approved, status, errors |
| `RESET`, `BOOT` | Restart. ST's own loader on an open chip | |
| Debug rows for both processors | Shut on a closed chip. Absent on a production board | |
| Case switch | Opening the case | |

Nothing comes out of the data ports during the start-up tests or in the error state, apart from the status.

## 4. Roles, services and login

| Role | Logs in with | Limit |
| --- | --- | --- |
| Officer | SO-PIN, 8 to 16 characters | Tries counted in the SE052F |
| User | PIN, 6 to 16 characters | The same, 1 to 15 tries, chosen at set-up |
| Anyone | Nothing | |

Level 1 asks for no login. This one is extra. A login ends on unplugging, restart or logging out.

**What a service does to a secret:** G makes it, R reads or uses it, W writes it, Z wipes it.

| Service | Role | Press | Secrets |
| --- | --- | --- | --- |
| Show status, version, self-test result, health, log | Anyone | | |
| Read certificates and public keys | Anyone | | |
| Repeat the self-tests: unplug and plug in | Anyone | | |
| Log in, log out | User, officer | | PIN: R |
| Set up (wipes a used box) | Officer | No, the PINs are typed on the box | All: Z. PINs, store secrets: G W |
| Change a PIN | Its owner | | PIN: R W |
| New user PIN | Officer | | User PIN: W |
| Make a key | User | | Private key: G W |
| Sign | User | Yes, unless the officer turned it off for that key | Private key: R |
| ECDH, open an ML-KEM secret | User | The same | Private key: R. Shared secret: G, given to the PC |
| AES and MAC | User | The same | AES key: R |
| Delete a key | User | | Private key: Z |
| Back up a key | User | Yes | Private key, backup key: R. Leaves encrypted |
| Bring a key in from a backup | User | | Backup key: R. Private key: W |
| Make and split the backup key | Officer | Yes | Backup key: G W. Shares leave encrypted for each holder |
| Put the backup key back | Officer | | Shares: R, Z. Backup key: W |
| Change a key's press rule, set the clock | Officer | Yes | |
| Accept an older key store, or start an empty one | Officer | Yes | All, with an empty one: Z |
| Mend the copies | User, officer | | |
| Update the firmware | Officer | Yes | Keys stay |
| Wipe: switch 5, then `APPROVE` for 10 seconds | Anyone at the box | Yes | All: Z |

The ECDH and ML-KEM secrets go to the PC in clear. They belong to the PC's own protocol, and a lab may ask for them to leave encrypted.

## 5. Firmware security

1. The loader compares itself with a SHA-384 value, and tests its own ML-DSA-87 and SHA-384 first.
2. It checks the firmware's ML-DSA-87 signature in the memory where it will run, twice.
3. Firmware older than the lowest accepted version is refused, by the loader and again through the SE052F.
4. The firmware tests its algorithms and then checks its own signature.
5. New firmware is checked when it arrives, and again by the loader.

**Limit:** the code runs unencrypted from a memory chip next to the processor. Someone with probes in an open box can read it and could try to change it while it runs.

## 6. Operational environment

Not applicable: the firmware is fixed.

## 7. Physical security

Standard parts of production quality in a case. A case switch restarts a closed chip when the case is opened. No seals, potting or opaque case is claimed at Level 1.

## 8. Non-invasive security

Nothing is claimed and nothing was measured.

## 9. Secrets

| Secret | Made by | Kept | Leaves the box | Wiped by |
| --- | --- | --- | --- | --- |
| Main chip's hidden key | ST, at the factory | Main chip, usable only by its AES block | Never | Can't be. It opens nothing once the SE052F is wiped |
| Store key | Half from the hidden key, half random | The random half in the SE052F | Never | Wipe, set-up |
| Secret behind the PINs | Box | SE052F, behind each PIN | Never | Wipe, set-up |
| Private keys and AES keys | Box, or a backup | Three memories, encrypted twice with AES-256-GCM | Only encrypted (KWP) | Delete, wipe, set-up |
| Backup key | Box | As a private key | Only as shares, each encrypted for its holder | Wipe, set-up |
| PINs | People | Nowhere. The SE052F holds a key made from each | Never | Change, wipe, set-up |
| Link keys to the SE052F | From the hidden key, at each start | SE052F | Never | Not wiped |
| Generator state, keys in use | Box | Inside the main chip | Never | Overwritten after use. Power off |

**Entropy:** the seed is 96 bytes from the certified source, set as in its certificate E255. Its settings and version are read back at each start, and a source that differs gives no numbers. The SE052F's bytes are mixed in and count for nothing. The generator gets a new seed after 1,000 requests or 16 KB.

## 10. Self-tests

| When | What |
| --- | --- |
| In the loader | SHA-384 and ML-DSA-87, the loader's own check value, the firmware's signature |
| Before the hidden key is used | AES-256 in the chip's AES block, against FIPS 197 |
| Before the key store opens | SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, CBC, CMAC, KWP, DRBG |
| Before the first command | ECDSA, ECDH, ML-DSA, ML-KEM, then the firmware's signature |
| Before the first use | RSA |
| With each new key pair | Sign and check, or seal and open |
| All the time | Repetition and proportion tests on the random source |
| With new firmware | Signature and version |

After a failure the box gives no service until it has been restarted and passes.

## 11. States

| # | State | Gets there by | What works | Leaves to |
| --- | --- | --- | --- | --- |
| S0 | Off | No power | Nothing | S1 on power |
| S1 | Loader | Power, restart | Nothing. Blinks a code if it stops | S2 if all checks pass, S9 if not |
| S2 | Start-up tests | S1 | Nothing | S3, or S10 if a test fails. S8 if a wipe was asked for. S1 if the random source or an early test fails |
| S3 | Not set up | No PINs yet | Status, set-up | S4 after set-up |
| S4 | Ready | Set up, nobody logged in | Status, certificates, login | S5, S6, S7, S8 |
| S5 | User logged in | User's PIN | User's services | S4 on logging out, S7 |
| S6 | Officer logged in | Officer's PIN | Officer's services | S4 on logging out, S7 |
| S7 | Waiting for `APPROVE` | A service that needs a press | Only the press, for 30 seconds | Back to S5 or S6, done or refused |
| S8 | Wiping | Switch 5 and `APPROVE` for 10 seconds | Nothing, no USB | S3 when every copy reads empty. A power cut doesn't end it |
| S9 | Stopped | No good firmware, or a damaged loader | Red blinks | S0 |
| S10 | Error | A failed self-test or key-pair test | Status only, everything else `6F5F` | S0 |
| S11 | Key store refused | Old, foreign or damaged store, or no SE052F | Status, `OD` and `AS` for the officer | S4 after `AS`, S8 |

User and officer can be logged in together.

## 12. Life cycle

- **Source:** this repository. Each release records its commit, build command and checksum.
- **Set-up, closing and end of life:** [NIST policies](NIST_POLICIES.md).
- **Guides:** [the ball board](STM32H7.md), [serial commands](SERIAL_CLI.md), [USB commands](SC_HSM_APDU_REFERENCE.md), [approved mode](APPROVED_MODE.md).

## 13. Other attacks

| Attack | What is built | What it doesn't stop |
| --- | --- | --- |
| Guessing PINs | The SE052F counts before it compares | Someone who watches you type |
| Swapping or winding back the memories | The SE052F keeps a hash of the newest key store | Destroying all copies |
| Malware on the PC | Each use needs a press, and serial signing shows the name first. PINs are typed on the box | Over USB the screen can't always show what is signed. Keys with the press turned off |
| Older, weaker firmware | Lowest accepted version, held twice | A weakness in the newest one |
| Glitches in power or clock | Signature read and checked twice, random pauses, the AES block run twice | A planned attack by a lab. Never tried |
| Timing of RSA | A random factor in each operation, and the result checked | The library's arithmetic still isn't constant-time (RUSTSEC-2023-0071) |
| A fault during signing | RSA and ML-DSA signatures are checked before they go out. Each new pair is tried once | ECDSA signatures aren't checked each time |
| Opening the case | The switch restarts a closed chip | A cut switch wire |
| Changing the program in the working memory, with probes | Every piece runs only from a copy inside the chip that fits its hash ([how](STM32H7.md#the-program-runs-inside-the-chip)) | Reading the program, and seeing which piece is fetched when |
| Measuring power or radio waves | Nothing | All of it |

## Known gaps

1. No algorithm certificates and no lab. NIST doesn't accept our emulators as proof.
2. Everything here was tested on a PC, an emulated chip and our own model. No real chip has run it.
3. NXP's security policy for the SE052F hasn't been compared with our set-up.
4. Whether the certificate for the random source covers our 200 MHz bus is a question for ST or a lab.
5. A lab has to agree with HKDF for stored keys, and with updates that keep the keys.
