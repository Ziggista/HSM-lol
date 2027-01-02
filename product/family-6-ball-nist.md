# Family 6, ball version: annexure N, mapping to NIST

Version 0.2, 1 January 2027. Annexure to the [ball version specification](family-6-ball-spec.md). It maps what NIST asks of a cryptographic module to what this box does, with evidence for each claim.

**This is a self-assessment against FIPS 140-3 Level 1. It is not a certificate, and no lab has seen the box.** No board has been built, so every result here comes from a PC, an emulated chip or our own model of the board. NIST [doesn't accept emulation][t4] for testing a module's operation, so all of it would have to be repeated on a real box.

The firmware described is the `firmware` branch at commit [`be79d53`][fwc]. [Pull request 56](https://github.com/Ziggista/HSM-lol/pull/56) closed most gaps of version 0.1. All code links go to that commit.

## Result

| Status | Rows |
| --- | --- |
| Met | 38 |
| Partly | 21 |
| Not met | 0 |
| Hardware | 4 |
| Not applicable | 2 |
| **All** | **65** |

In version 0.1 it was 25 met, 27 partly and 7 not met.

**What we could fix without hardware is fixed, apart from RSA timing.** What is left needs one of three things:

1. **Dev boards.** Every "met" below rests on a PC, an emulated chip or our model. NIST accepts none of those.
2. **A lab,** for algorithm certificates and three questions about our reading of the rules (G6, G9 and row 3.5).
3. **A newer RSA library** (G12).

**Found on the way:** the ball board's P-521 signatures were wrong, and no other program would have accepted them. They are fixed, and now checked by OpenSSL on the emulated board.

## Dev, test and production

| Target | What it is | Can prove |
| --- | --- | --- |
| **Dev** | The first boards, with debug headers. Open chip, known keys | That design and hardware work together. **Never makes a NIST claim** |
| **Test** | PC tests, the emulated chip, our model of the whole board | That the logic is right. Exists today |
| **Production** | A later board without debug headers. Closed chip, approved release, the owner's keys | The only box that the NIST claim is for |

Each row below has two more columns:

- **For** is where the requirement has to hold. "All" means dev and production, so the dev board can prove the design. "Production" means that a dev board is allowed to fail it.
- **Proof** is where today's proof comes from, and then where the missing one has to come from.

| Proof today | Rows for all | Rows for production only |
| --- | --- | --- |
| Test setup | 41 | 10 |
| A document or file | 8 | 1 |
| None yet | 1 | 2 |

2 more rows don't apply at Level 1.

The rules for moving from one target to the next are in the [NIST policies][e3], with the test plan for the day the dev boards arrive.

## How to read the tables

| Status | Means |
| --- | --- |
| **Met** | The code or document exists and its test passes on a PC, an emulator or our model. **Still to be repeated on a real box** |
| **Partly** | Some of it is there. The row says what is missing |
| **Not met** | It is missing, or works against the requirement |
| **Hardware** | Can't be judged without a real board or a lab |
| **Not applicable** | The requirement doesn't reach this box at Level 1 |

- **"Approved release"** is the ball firmware built with [`approved-release`][e4]: no PIV, no OpenPGP, no M-of-N, no development key. The same source also makes the ordinary build, which these tables don't cover.
- **Where the requirements come from:** FIPS 140-3 takes its text from ISO/IEC 19790:2012 and 24759:2017, which cost money and which I haven't read. The wording here is mine, from NIST's free [summary of that standard][t5], its [implementation guidance][ig] (IG, 3 December 2026) and the publications linked in each row. A lab works from the full text, which has 340 test items for a Level 1 hardware module, [by NIST's count][t6].
- **G numbers** are gaps, with the fix further down.

## 1. What the module is (FIPS 140-3 area 2)

**Boundary:** the whole box: both circuit boards and everything on them, inside the case. The USB cables, the PC and the terminal are outside. Type: hardware module, several chips, standalone.

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 1.1 | A defined boundary, and a list of all hardware and firmware parts | [Table 5][t5] | Met | All | Document. Then: Lab | The boundary is above. The [security policy][e5] lists the parts that matter, and [one file][e6] every library |
| 1.2 | Only approved algorithms in the approved mode, or others with no security claimed | [IG 2.4.A][ig] | Met | Production | Test. Then: Dev, lab | The approved release leaves out [the retired curves][e7], [RSA decryption][e8], [shares in clear][e9] and [GCM encryption with the PC's nonce][e10] |
| 1.3 | M-of-N signing, which NIST has no standard for, isn't in the approved mode | [IG 2.4.A][ig] | Met | Production | Test. Then: Dev, lab | The compiler [refuses][e11] M-of-N, PIV, OpenPGP or the development key beside the approved mode |
| 1.4 | Each approved service shows that it is approved | [IG 2.4.C][ig] | Met | Production | Test. Then: Dev, lab | The box reports one [approved-mode sign for the whole build][e12]. NIST accepts a single one when the module offers nothing but approved services, as now |
| 1.5 | The SE052F is used as its certificate requires | [IG 1.A][ig], [certificate 5139][c5139] | Hardware | Production | None. Then: Dev, lab | The certificate is active until 10 March 2029, for Level 3, "when installed, initialized and configured as specified". The [driver][e1] has only met a software model. I haven't compared our set-up with NXP's security policy |

## 2. Interfaces (area 3)

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 2.1 | Every port, and what goes in and out of it, is specified | [Table 5][t5] | Met | All | Document. Then: Dev | USB commands: [reference][e13]. Serial commands: [guide][e14]. Screen, lights, switches and buttons: [ball guide][e15] and the [board README](../hsm-board-v6/ball/README.md) |
| 2.2 | Nothing comes out while the box tests itself or has failed a test | [Table 5][t5] | Met | All | Test. Then: Dev | Commands start [only after the tests][e16]. In the error state [every command is refused][e17], and only the status can be read |
| 2.3 | The debug port gives nothing away | [Table 5][t5] | Hardware | Production | Test. Then: Dev (one closed chip), production | A closed chip shuts it, and the loader [refuses a half-closed chip][e18] ([test on the model][e19]). No chip has ever been closed |

## 3. Roles, services and login (area 4)

**Roles:** the officer (SO-PIN) sets up, resets, changes settings and updates. The user (user PIN) makes and uses keys. PIV and OpenPGP have PINs of their own.

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 3.1 | An officer role, and documented roles and services | [Table 5][t5] | Met | All | Document. Then: Lab | The [security policy][e20] has one table with each service, its login, whether it needs a press, and the secrets it touches |
| 3.2 | Level 1 needs no login. If there is one, it "should" meet Level 2 | [SP 800-140E][e140] | Partly | All | Test. Then: Dev | Login is built, with the SE052F [counting wrong PINs][e21], also [through power cuts][e22]. The PIN's length falls short: row 11.2 |
| 3.3 | Services to show the version and the status, run the self-tests, and wipe | [Table 5][t5], [IG 9.7.B][ig] | Met | All | Test. Then: Dev | Version and status: `ST` ([code][e23]). Self-tests: unplug and plug in. Wipe: row 8.9 |
| 3.4 | New firmware is checked before it runs | [IG 10.3.F][ig] | Met | All | Test. Then: Dev | ML-DSA-87 signature, checked [on arrival][e24] and [again by the loader][e25]. A [foreign image][e26] and an [older one][e27] are refused |
| 3.5 | If an update replaces the whole image, all keys are wiped first | [IG 10.3.F][ig] | Partly | Production | Test. Then: Lab | Our updates keep the keys. NIST allows that when only the load test is claimed, and the loader and the SE052F stay as they are. A lab has to agree with that reading |

## 4. Firmware integrity and start-up (areas 5 and 6)

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 4.1 | All firmware is checked at start-up. A checksum is enough at Level 1, a signature from Level 2 | [Table 5][t5], [IG 10.2.A][ig] | Met | All | Test. Then: Dev | The loader [compares itself][e28] with a SHA-384 value ([test on the model][e29]), and checks the firmware's signature [in the working memory][e30], where it runs |
| 4.2 | The checking algorithm passes its own test first | [IG 10.2.A][ig] | Met | All | Test. Then: Dev | The loader [tests its checking code first][e31], and so does [the firmware][e32] |
| 4.3 | The firmware can't be changed by other programs | [Table 5][t5] | Met | Production | Test. Then: Dev, lab | Only signed firmware starts, and there is no way to load a program beside it. **Compromise:** the code [runs unencrypted from a memory outside the main chip][e33]. That is inside the box, so Level 1 allows it. Someone with probes in an open box could still change it |

## 5. Physical security and side channels (areas 7 and 8)

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 5.1 | Parts of normal production quality | [Table 5][t5] | Hardware | Production | None. Then: Production | Standard catalogue parts, in the [board files](../hsm-board-v6/ball/README.md). No box exists |
| 5.2 | Tests against side channels | [SP 800-140F][f140], [NIST's tables][t1] | Not applicable | - | - | NIST's page says this area isn't enforced yet. Nothing was measured. What the code does is in row 10.1 |

## 6. Algorithms

"Until" is from NIST's [transitions page][trans], last changed on 30 December 2026. It replaces the dates in SP 800-131A and IR 8547.

**Every row lacks the same thing: a NIST algorithm certificate (CAVP).** An accredited lab has to run those tests, so no row is more than "partly" (G14).

| # | Algorithm here | Standard | Until | Status | For | Proof | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 6.1 | ML-DSA-87 and -65 signatures | FIPS 204 | No end date | Partly | All | Test. Then: Dev, lab | NIST's 350 vectors for these two sets [pass on a PC][e34] (run today) and on an [emulated Cortex-M33][e35]. Not yet on this board's Cortex-M7 |
| 6.2 | ML-KEM-1024 and -768 | FIPS 203, SP 800-227 | No end date | Partly | All | Test. Then: Dev, lab | The same, with 160 vectors, including the checks of a received key |
| 6.3 | ECDSA and ECDH, P-384 and P-521 | FIPS 186-5, SP 800-56A | Acceptable through 2028, deprecated from 2029, gone from 2033 | Partly | All | Test. Then: Dev, lab | [Fixed known answers][e36]. P-521 is also [checked by OpenSSL on the emulated board][e37], since the fault above. A received point is [checked][e38] before use. The box returns the bare shared secret, so NIST would certify that step only |
| 6.4 | RSA 2048 to 4096 signatures | FIPS 186-5 | As 6.3 | Partly | All | Test. Then: Dev, lab | [Own key generator][e39] with tests. The PC does the hashing, and may pad PSS itself, so the box [can't see which hash was used][e40] |
| 6.5 | AES-256-GCM for stored keys | SP 800-38D | No end date | Partly | All | Test. Then: Dev, lab | The box makes each 96-bit nonce with its own random generator ([key store][e41], [second layer][e42]), which is NIST's scenario 2 in [IG C.H][ig] |
| 6.6 | AES-GCM encryption as a service for the PC | SP 800-38D, [IG C.H][ig] | No end date, with the box's nonce | Partly | All | Test. Then: Dev, lab | The approved release takes only [a nonce that the box makes][e43], and refuses one from the PC. Decrypting is as before |
| 6.7 | AES-CBC, CTR and CMAC for the PC | SP 800-38A, 38B | No end date | Partly | All | Test. Then: Dev, lab | [Code and tests][e44] |
| 6.8 | AES-256 key wrap (KWP) for backups and shares | SP 800-38F | No end date | Partly | All | Test. Then: Dev, lab | [Backups][e45] and [shares][e46]. It replaced AES-CBC with a separate MAC, which NIST now calls deprecated for wrapping. [Old backups][e47] in that format can still be restored |
| 6.9 | SHA-256, -384, -512 and HMAC | FIPS 180-4, 198-1 | No end date | Partly | All | Test. Then: Dev, lab | [Known answers][e48] at each start. NIST marks HMAC keys under 128 bits for retirement, and the box [refuses them][e49] |
| 6.10 | HKDF on the joint secret of ECDH and ML-KEM, for sharing a backup key | SP 800-56C, [IG D.S][ig] | No end date | Partly | All | Test. Then: Dev, lab | [Share box, version 2][e50]: P-384 with ML-KEM-1024, one fixed pair, hashed together as NIST allows |
| 6.11 | HKDF on a stored key, for backup and storage keys | SP 800-108, 800-133 | See G9 | Partly | All | Test. Then: Dev, lab | [Storage key][e51] and [backup key][e52]. Both halves of HKDF match a NIST text: [SP 800-133 section 6.3 and SP 800-108 feedback mode][e53]. I read both. A lab has to agree (G9) |
| 6.12 | PBKDF2 for PINs | SP 800-132, [IG D.N][ig] | No end date | Partly | All | Test. Then: Dev, lab | 10,000 rounds of HMAC-SHA-256, as NIST suggests, with [128 random bits of salt][e54] for each PIN and box |
| 6.13 | HMAC_DRBG with SHA-256 | SP 800-90A | No end date | Partly | All | Test. Then: Dev, lab | [30 NIST vectors][e55] pass |

## 7. Random numbers

The main chip's random source has its own NIST certificate, [E255][e255], for chip revision B. **The certificate covers ST's source only when it is set up exactly as ST tested it.**

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 7.1 | The certified settings | [E255][e255] and its [public use document][e255doc] | Met | All | Test. Then: Dev | Written as `0x08F01E00`, `0x6A92` and `0x2F83F` at 48 MHz, and [read back with the version][e56]. A source that differs [gives no numbers][e57]. **The first real chip may still surprise us here** |
| 7.2 | The certified conditions: 25 °C, 3.3 V, a 300 MHz bus | [E255][e255doc] | Partly | All | None. Then: ST or lab | Our [bus runs at 200 MHz][e58]. The 48 MHz clock that drives the source is the same. Ask ST or a lab whether that matters (G6) |
| 7.3 | Errors stop the output | [E255][e255doc], SP 800-90B | Met | All | Test. Then: Dev | Every word is [dropped if an error shows][e59], with one restart. After that the box restarts and [makes no keys][e57] |
| 7.4 | Health tests at the start and all the time | SP 800-90B, [IG 10.3.A][ig] | Met | All | Test. Then: Dev | In the certified source, and [our own on top][e60] ([test][e61]) |
| 7.5 | At least 112 bits of entropy behind each key | [IG 9.3.A][ig] | Met | All | Test. Then: Dev | The seed is [96 bytes][e62] straight from the source. The SE052F's extra bytes [count for nothing][e63] |
| 7.6 | The generator built as SP 800-90C says, with a new seed after 2¹⁷ bits | [IG D.U][ig] | Partly | All | Test. Then: Lab | It gets a new seed after [1,000 requests or 2¹⁷ bits][e64]. I haven't compared the rest of it with SP 800-90C. NIST asks for this only from 20 May 2028 |

## 8. Keys and other secrets (area 9)

| Secret | Where it is kept | Protected by | Goes when |
| --- | --- | --- | --- |
| Private keys of the HSM part | Three memories | AES-256-GCM twice: store key, then the secret in the SE052F behind the PIN | Deleted, set up again, or wiped |
| PIV and OpenPGP keys (not in the approved release) | Three memories | AES-256-GCM once, under the store key | Reset of that card, or wiped |
| Store key | Half worked out from the main chip's hidden key, half in the SE052F | Both chips needed | Wiped in the SE052F first |
| Secret behind the PINs | SE052F | PIN and a count of tries | Wiped |
| Backup key | Three memories, and as shares with people | As an HSM key. Shares: ML-KEM-1024 with P-384 | Set up again, or wiped |
| PINs | Nowhere. The SE052F holds a key made from each HSM PIN. PIV and OpenPGP keep a PBKDF2 hash | PBKDF2 | Changed or wiped |
| Generator state, keys in use | Main chip's own memory | Inside the chip | Overwritten after use, lost at power-off |
| Main chip's hidden key | Main chip | Only its AES block can use it | Can't be wiped. It opens nothing once the SE052F is wiped |

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 8.1 | Keys come from the approved generator | SP 800-133, [IG D.H][ig] | Met | All | Test. Then: Dev | All key generation draws from [one generator][e65] |
| 8.2 | Keys leave only encrypted, when a computer carries them | [IG 9.5.A, D.G][ig] | Met | Production | Test. Then: Dev | Export is [always wrapped][e66], and the approved release [gives no share in clear][e9] |
| 8.3 | Keys enter only encrypted, when a computer carries them | [IG 9.5.A, D.G][ig] | Met | Production | Test. Then: Dev | The approved release [refuses a share in clear][e67]. The PIV card, whose management key came in clear, isn't in it |
| 8.4 | Two separate steps before any secret comes out in clear | [IG 9.5.A][ig] | Met | Production | Test. Then: Dev | Only the normal build can show a share: [officer's PIN][e68], then `APPROVE`. The approved release can't |
| 8.5 | PINs are typed without showing them, and a new one twice | [IG 10.3.C][ig] | Met | All | Test. Then: Dev | [Stars on the screen][e69], and [two different entries are refused][e70]. [PINs over USB are refused][e71] |
| 8.6 | Stored secrets are protected by an approved method, or counted as clear | [IG 9.6.A][ig] | Partly | Production | Test. Then: Dev, lab | AES-256-GCM, as in the table above. The hardware AES behind it is now tested (row 9.7). A lab has to agree with HKDF (G9) |
| 8.7 | Old copies and swapped memories give nothing | Our own, beyond Level 1 | Met | All | Test. Then: Dev | [Old copies][e72] and [another box's memories][e73] are refused |
| 8.8 | Secrets in working memory are overwritten after use | [IG 9.7.B][ig] | Met | All | Test. Then: Dev | [Writes the compiler can't leave out][e74]. The [audit][e2] checked where they are used |
| 8.9 | A way to wipe all keys, and to see that it is done | [IG 9.7.B][ig] | Met | All | Test. Then: Dev | Switch 5, then `APPROVE` for 10 seconds. The [SE052F goes first][e75], every copy is read back, and only then does the screen say [ALL KEYS WIPED][e76] ([test][e77]). With switch 8 on, [the keys go at once][e78], and the locked copies, which nothing can read any more, when it goes off. The W72 isn't wiped. It holds no keys |

## 9. Self-tests (area 10)

NIST's list of what to test is [IG 10.3.A][ig]. Any failure leads to the [error state][e79].

| # | What | When | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 9.1 | SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, CBC, CMAC, KWP, DRBG | Before the key store opens | Met | All | Test. Then: Dev | [Code][e80], [test][e81] |
| 9.2 | ECDSA and ECDH with P-384 | Before the first command | Met | All | Test. Then: Dev | [Code][e82]. One curve of each kind is enough |
| 9.3 | ML-DSA: making a key, signing, checking | Before the first command | Met | All | Test. Then: Dev | Both sets, and [a bad signature][e83]. NIST also recommends, without requiring it, cases that exercise every retry path in signing. Not done |
| 9.4 | ML-KEM: making a key, sealing, opening, and the refusal path | Before the first command | Met | All | Test. Then: Dev | Both sets, [same place][e82] |
| 9.5 | RSA signature | Before its first use | Met | All | Test. Then: Dev | [Code][e84]. The box has no command that checks an RSA signature |
| 9.6 | The loader's own copy of SHA-384 and ML-DSA | Before the loader uses it | Met | All | Test. Then: Dev | [Code][e85]. NIST asks for each separate copy to be tested |
| 9.7 | **The chip's hardware AES,** which makes the storage key | Before its first use | Met | All | Test. Then: Dev | It answers [a known question of FIPS 197][e86] before it gets the hidden key ([test on the model][e87]) |
| 9.8 | Each new key pair works | When it is made | Met | All | Test. Then: Dev | [ECDSA][e88], [ML-DSA][e89], [ML-KEM][e90], [RSA][e91] |
| 9.9 | New firmware | When it is loaded | Met | All | Test. Then: Dev | Row 3.4 |
| 9.10 | The error state refuses everything until a restart passes | After any failure | Met | All | Test. Then: Dev | Answer `6F5F` ([code][e17]) |
| 9.11 | Tests repeated while the box runs, and a log of errors | Level 3 only | Not applicable | - | - | [IG 10.3.D and 10.3.E][ig]. Once a day the box does [read all three memories][e92]. Repeating the self-tests is proposed in row C8 of the specification |

## 10. Life cycle and other attacks (areas 11 and 12)

| # | NIST asks | Source | Status | For | Proof | Evidence, and what is missing |
| --- | --- | --- | --- | --- | --- | --- |
| 10.1 | A list of the other attacks the box is built against | [IG 12.A][ig] | Met | All | Document. Then: Lab | [One list][e93] of what is built, with what each does not stop |
| 10.2 | Everything under version control | [Table 5][t5] | Met | All | Document. Then: Lab | This repository, for hardware, firmware and documents |
| 10.3 | A finite state model | [Table 5][t5] | Met | All | Document. Then: Lab | [Twelve states][e94], with what works in each and how it is left |
| 10.4 | Source code with comments, and drawings | [Table 5][t5] | Met | All | Document. Then: Lab | [Firmware][e95], [schematic](../hsm-board-v6/ball/schematic.pdf) |
| 10.5 | Tests of every function that matters for security | [Table 5][t5], [Table 4][t4] | Hardware | All | Test. Then: Dev, production | [Run today](#test-runs-behind-this-page), but on PCs, emulators and our model only. [USB has run nowhere][e96] |
| 10.6 | Set-up steps, and guidance for officer and user | [Table 5][t5] | Partly | Production | Document. Then: Dev, production | [Set-up with a tool for the first firmware][e97], [first certificates][e98] and [how to build the approved release][e99]. Missing: tried steps for closing the chip |
| 10.7 | Known weaknesses (CVEs) tracked for every part | [IG 11.A][ig] | Partly | All | Test. Then: Each release | [Every library list is checked][e100], and [each finding has an answer][e101]. Missing: the fix for RSA (G12), and the check still has to be started by hand |
| 10.8 | A security policy in NIST's layout | SP 800-140B | Partly | All | Document. Then: Lab | [A draft for this box][e102], in the order of SP 800-140B. It waits for a real board and a lab |

## 11. What Level 2 would add

Level 2 isn't claimed. These rows aren't in the count.

| # | NIST asks | Source | Today |
| --- | --- | --- | --- |
| 11.1 | Seals or a case that shows opening, and that hides what is inside | [Table 5][t5] | Not there. An opaque case with seals would do. Potting is undecided |
| 11.2 | A PIN that meets SP 800-63B | [SP 800-140E][e140], [SP 800-63B-4][b63] | [6 characters][e103] for the user, [8][e104] for the officer. As the only factor, NIST now wants 15. A PIN that only unlocks a device needs 4, with at most 10 tries, and that is how ours works. A lab decides which one applies |
| 11.3 | No well-known default PINs | SP 800-63B-4 | The approved release has no PIV. In the ordinary build it starts with [`123456`][e105], as the PIV tools expect, and with the [well-known management key][e106] |
| 11.4 | Integrity by signature, and status after a wipe | [Table 5][t5] | Built |
| 11.5 | Secure delivery | [Table 5][t5] | [Notes for recipients](recipient-note.md) exist, for the older board |

## The gaps of version 0.1

| # | Gap | Now |
| --- | --- | --- |
| G1 | The PC chose the nonce for AES-GCM | **Closed.** PC programs have to ask with the new `P1` `03` |
| G2 | No approved build for the ball board | **Closed.** Compromise: it has no Windows logon, no GnuPG and no M-of-N |
| G3 | One salt for every box's PINs | **Closed** |
| G4 | Hardware AES never tested | **Closed** |
| G5 | Signature checked before its own test | **Closed** |
| G6 | Random source not read back | **Closed in firmware.** Open: ST's answer about our 200 MHz bus |
| G7 | Loader not checked | **Closed.** It now uses 41.3 of its 48 KB |
| G8 | New seed counted in requests only | **Closed** |
| G9 | HKDF for stored keys | **Argued, not changed.** A lab has to agree |
| G10 | A share and a PIV key in clear | **Closed** in the approved release |
| G11 | Wipe with switch 8 on, and the W72 | **The first is closed** ([pull request 52][pr52]). The W72 waits until something uses it |
| G12 | Library check missed this board | **Closed,** except RUSTSEC-2023-0071 in `rsa`. Its fix is a new main version, which needs code changes and a speed test on a board |
| G13 | Documents | **Written as drafts:** [security policy][e102] with parts, services, states and attacks |
| G14 | Certificates | Needs production boards, a lab and money. [The steps][e107] are written down |

## Where our own pages were wrong

- **Specification, row E3** said that the random source's settings are read back. That is true from this commit on.
- **Specification, row T6** says the second check for old firmware, in the SE052F, is only designed. [It is built.][e108]
- **Version 0.1 of this page** said that the ball board was fine because it had the newest `p521` library. That library was the cause of the wrong P-521 signatures.

## Test runs behind this page

Run on 1 January 2027 at commit `cbdb600`, in the cloud, not on cisco-v100.

| What | Result |
| --- | --- |
| Firmware tests on a PC, ball board, everything switched on | 723 passed, 3 skipped by design |
| Firmware tests on a PC, approved mode | 655 passed, 3 skipped by design |
| Loader logic on a PC | 15 passed |
| Firmware on an emulated Cortex-M7, and finished loader and firmware on our model of the board | 78 passed |
| Approved release on the model of a closed chip | 4 passed |
| Approved release for the real chip | Compiles: 638 KB |
| NIST's ML-DSA and ML-KEM vectors on a PC | 4 sets passed, at commit `a7bac82`. That code hasn't changed since |

Everything merged after that changed only comments and documents. Of the approved release, only the start and the locks were tried on the model. Its commands ran on a PC.

To repeat them: [the steps in the ball guide][e109].

## Sources

Read on 1 January 2027:

- [FIPS 140-3 implementation guidance][ig], 3 December 2026. I read the sections named on this page, not all of it
- NIST's module testing tables: [what may be emulated][t4], [requirements by area][t5], [number of test items][t6], [what isn't enforced][t1]
- [Algorithm end dates][trans], 30 December 2026
- [Entropy certificate E255][e255] and its [public use document][e255doc]
- [SE052F certificate 5139][c5139]
- [SP 800-140E][e140] and [SP 800-140F][f140]
- [SP 800-63B-4][b63], as excerpts
- SP 800-108 rev 1 and SP 800-133 rev 2, the sections on feedback mode and on keys made from other keys

**Not read:** ISO/IEC 19790 and 24759 (paid), NXP's security policy for the SE052F, and the SP 800-38, 56, 90 and 132 papers themselves. What this page says of those comes from the implementation guidance.

Earlier review: [FIPS re-check for rev C](../review/rev-c-fips-recheck-2026-12-31.md).

[fwc]: https://github.com/Ziggista/HSM-lol/tree/be79d53843fe18e84bb44f74b52e7516698b9d2e
[pr52]: https://github.com/Ziggista/HSM-lol/pull/52
[ig]: https://csrc.nist.gov/csrc/media/Projects/cryptographic-module-validation-program/documents/fips%20140-3/FIPS%20140-3%20IG.pdf
[t1]: https://pages.nist.gov/ACMVPDocs/te-tables/te-table1.html
[t4]: https://pages.nist.gov/ACMVPDocs/te-tables/te-table4.html
[t5]: https://pages.nist.gov/ACMVPDocs/te-tables/te-table5.html
[t6]: https://pages.nist.gov/ACMVPDocs/te-tables/te-table6.html
[trans]: https://csrc.nist.gov/projects/crypto-transitions/timelines
[e255]: https://csrc.nist.gov/projects/cryptographic-module-validation-program/entropy-validations/certificate/255
[e255doc]: https://csrc.nist.gov/CSRC/media/projects/cryptographic-module-validation-program/documents/entropy/E255_PublicUse.pdf
[c5139]: https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5139
[e140]: https://doi.org/10.6028/NIST.SP.800-140E
[f140]: https://doi.org/10.6028/NIST.SP.800-140F
[b63]: https://pages.nist.gov/800-63-4/sp800-63b.html
[e1]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/secure_chip/se05x/mod.rs
[e2]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/AUDIT_2026-10.md
[e3]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/NIST_POLICIES.md#L1
[e4]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/app/Cargo.toml#L23
[e5]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SECURITY_POLICY_BALL.md#L22
[e6]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/Cargo.lock#L3
[e7]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L33
[e8]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/decrypt.rs#L126
[e9]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L52
[e10]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L558
[e11]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/lib.rs#L54
[e12]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L74
[e13]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SC_HSM_APDU_REFERENCE.md#L1
[e14]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SERIAL_CLI.md#L1
[e15]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/STM32H7.md#L1
[e16]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/run.rs#L847
[e17]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/apdu/dispatcher.rs#L393
[e18]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/loader/src/main.rs#L102
[e19]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_whole.py#L159
[e20]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SECURITY_POLICY_BALL.md#L75
[e21]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/secure_chip/vault_tests.rs#L306
[e22]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L116
[e23]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/cli/status.rs#L162
[e24]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/update.rs#L108
[e25]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/u5boot/src/outside.rs#L109
[e26]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L336
[e27]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_whole.py#L131
[e28]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/u5boot/src/image.rs#L152
[e29]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_whole.py#L257
[e30]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/loader/src/main.rs#L7
[e31]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/loader/src/main.rs#L105
[e32]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/run.rs#L852
[e33]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/STM32H7.md#L147
[e34]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/pqc/tests/acvp.rs#L75
[e35]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/evidence/acvp-cortex-m33.txt#L515
[e36]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/ecc_kat.rs#L1
[e37]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L84
[e38]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/asymmetric.rs#L940
[e39]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/rsa_keygen.rs#L1
[e40]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L99
[e41]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/storage/keystore_v2.rs#L893
[e42]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/secure_chip/vault.rs#L401
[e43]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SC_HSM_APDU_REFERENCE.md#L1036
[e44]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L6
[e45]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/security/kwp_blob.rs#L1
[e46]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/security/share_box.rs#L1
[e47]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L54
[e48]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L116
[e49]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L48
[e50]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/security/share_box.rs#L21
[e51]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/run.rs#L126
[e52]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/security/kwp_blob.rs#L38
[e53]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L111
[e54]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/secure_chip/vault.rs#L172
[e55]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/drbg.rs#L184
[e56]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/hw/src/rng.rs#L58
[e57]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_whole.py#L238
[e58]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/hw/src/start.rs#L6
[e59]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/hw/src/rng.rs#L67
[e60]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/drbg.rs#L116
[e61]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/drbg.rs#L223
[e62]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/drbg.rs#L13
[e63]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/rng.rs#L232
[e64]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/drbg.rs#L77
[e65]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/rng.rs#L188
[e66]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/export_key.rs#L7
[e67]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/key_domain.rs#L177
[e68]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SERIAL_CLI.md#L53
[e69]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/pin_pad.rs#L225
[e70]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/pin_pad_tests.rs#L363
[e71]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/pin_pad_tests.rs#L231
[e72]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L221
[e73]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L256
[e74]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/security/zeroize.rs#L1
[e75]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/zeroise.rs#L396
[e76]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/zeroise.rs#L310
[e77]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L424
[e78]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_outside.py#L451
[e79]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L61
[e80]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L316
[e81]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L484
[e82]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L335
[e83]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L267
[e84]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/selftest.rs#L353
[e85]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/u5boot/src/image.rs#L181
[e86]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/hw/src/saes.rs#L30
[e87]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/tests/test_whole.py#L248
[e88]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/crypto/asymmetric.rs#L210
[e89]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L130
[e90]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L146
[e91]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/rsa_pool.rs#L794
[e92]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/run_outside.rs#L240
[e93]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SECURITY_POLICY_BALL.md#L190
[e94]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SECURITY_POLICY_BALL.md#L165
[e95]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/stm32h7/app/src/main.rs#L1
[e96]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/STM32H7.md#L171
[e97]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/STM32H7.md#L109
[e98]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SERIAL_CLI.md#L87
[e99]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/APPROVED_MODE.md#L122
[e100]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/.github/workflows/build.yml#L309
[e101]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/NIST_POLICIES.md#L96
[e102]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/SECURITY_POLICY_BALL.md#L1
[e103]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/verify.rs#L29
[e104]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/sc_hsm/commands/initialize.rs#L140
[e105]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/piv/mod.rs#L49
[e106]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/protocol/piv/mod.rs#L58
[e107]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/NIST_POLICIES.md#L108
[e108]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/firmware/src/port/run_outside.rs#L135
[e109]: https://github.com/Ziggista/HSM-lol/blob/be79d53843fe18e84bb44f74b52e7516698b9d2e/docs/STM32H7.md#L202
