# Family 6, ball version: annexure N, mapping to NIST

Version 0.1, 1 January 2027. Annexure to the [ball version specification](family-6-ball-spec.md). It maps what NIST asks of a cryptographic module to what this box does, with evidence for each claim.

**This is a self-assessment against FIPS 140-3 Level 1. It is not a certificate, and no lab has seen the box.** No board has been built, so every result here comes from a PC, an emulated chip or our own model of the board. NIST [doesn't accept emulation][t4] for testing a module's operation, so all of it would have to be repeated on a real box.

The firmware described is the `firmware` branch at commit [`fc2ef62`][fwc]. All code links go to that commit.

## Result

| Status | Rows |
| --- | --- |
| Met | 25 |
| Partly | 27 |
| Not met | 7 |
| Hardware | 4 |
| Not applicable | 2 |
| **All** | **65** |

**The design fits Level 1. The firmware isn't there yet.** Most gaps are small changes in our own code. Three can't be closed by us alone: algorithm certificates and module testing need an accredited lab, and everything needs a real board.

The gaps that matter most, all [listed with their fix](#what-has-to-change):

1. **The PC chooses the nonce for AES-GCM encryption,** even in the approved-mode build. A repeated nonce breaks GCM. NIST wants the box to make it (G1).
2. **The normal ball build isn't the approved one.** It has development keys, M-of-N signing and shares in clear switched on (G2).
3. **PINs are stretched with a fixed salt** instead of a random one (G3).
4. **Two self-tests are missing or late:** the chip's hardware AES is never tested, and the firmware checks its own signature before it has tested the signature code (G4, G5).
5. **The random source's settings are written but not read back,** although our specification asks for it (G6).

## How to read the tables

| Status | Means |
| --- | --- |
| **Met** | The code or document exists and its test passes on a PC, an emulator or our model. **Still to be repeated on a real box** |
| **Partly** | Some of it is there. The row says what is missing |
| **Not met** | It is missing, or works against the requirement |
| **Hardware** | Can't be judged without a real board or a lab |
| **Not applicable** | The requirement doesn't reach this box at Level 1 |

- **"Approved build"** is the ball firmware built with `approved-mode`, without `dev` and `threshold`. It isn't released. I built it for this page: it compiles, and its PC tests pass.
- **Where the requirements come from:** FIPS 140-3 takes its text from ISO/IEC 19790:2012 and 24759:2017, which cost money and which I haven't read. The wording here is mine, from NIST's free [summary of that standard][t5], its [implementation guidance][ig] (IG, 3 December 2026) and the publications linked in each row. A lab works from the full text, which has 340 test items for a Level 1 hardware module, [by NIST's count][t6].
- **G numbers** are gaps, with the fix further down.

## 1. What the module is (FIPS 140-3 area 2)

**Boundary:** the whole box: both circuit boards and everything on them, inside the case. The USB cables, the PC and the terminal are outside. Type: hardware module, several chips, standalone.

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 1.1 | A defined boundary, and a list of all hardware and firmware parts | [Table 5][t5] | Partly | The boundary is above, and the parts are in the [ball README](../hsm-board-v6/ball/README.md). Missing: one parts list with the version of each part, for this box (G13) |
| 1.2 | Only approved algorithms in the approved mode, or others with no security claimed | [IG 2.4.A][ig] | **Not met** | The approved build leaves out [the retired curves][e3], [RSA decryption][e4] and [shares in clear][e5]. But [GCM encryption with the PC's nonce][e6] stays (G1) |
| 1.3 | M-of-N signing, which NIST has no standard for, isn't in the approved mode | [IG 2.4.A][ig] | Partly | It is a [separate module][e7], and the approved build I made has none of its code. But nothing stops a build with both (G2) |
| 1.4 | Each approved service shows that it is approved | [IG 2.4.C][ig] | Partly | The box reports one [approved-mode flag for the whole build][e8]. NIST accepts a single indicator only when the module offers nothing but approved services, so this waits on G1 |
| 1.5 | The SE052F is used as its certificate requires | [IG 1.A][ig], [certificate 5139][c5139] | Hardware | The certificate is active until 10 March 2029, for Level 3, "when installed, initialized and configured as specified". The [driver][e1] has only met a software model. I haven't compared our set-up with NXP's security policy |

## 2. Interfaces (area 3)

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 2.1 | Every port, and what goes in and out of it, is specified | [Table 5][t5] | Met | USB commands: [reference][e9]. Serial commands: [guide][e10]. Screen, lights, switches and buttons: [ball guide][e11] and the [board README](../hsm-board-v6/ball/README.md) |
| 2.2 | Nothing comes out while the box tests itself or has failed a test | [Table 5][t5] | Met | Commands start [only after the tests][e12]. In the error state [every command is refused][e13], and only the status can be read |
| 2.3 | The debug port gives nothing away | [Table 5][t5] | Hardware | A closed chip shuts it, and the loader [refuses a half-closed chip][e14] ([test on the model][e15]). No chip has ever been closed |

## 3. Roles, services and login (area 4)

**Roles:** the officer (SO-PIN) sets up, resets, changes settings and updates. The user (user PIN) makes and uses keys. PIV and OpenPGP have PINs of their own.

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 3.1 | An officer role, and documented roles and services | [Table 5][t5] | Partly | The [serial commands][e16] and [USB commands][e9] say which login each needs. Missing: one table with the keys each service touches (G13) |
| 3.2 | Level 1 needs no login. If there is one, it "should" meet Level 2 | [SP 800-140E][e140] | Partly | Login is built, with the SE052F [counting wrong PINs][e17], also [through power cuts][e18]. The PIN's length falls short: row 11.2 |
| 3.3 | Services to show the version and the status, run the self-tests, and wipe | [Table 5][t5], [IG 9.7.B][ig] | Met | Version and status: `ST` ([code][e19]). Self-tests: unplug and plug in. Wipe: row 8.9 |
| 3.4 | New firmware is checked before it runs | [IG 10.3.F][ig] | Met | ML-DSA-87 signature, checked [on arrival][e20] and [again by the loader][e21]. A [foreign image][e22] and an [older one][e23] are refused |
| 3.5 | If an update replaces the whole image, all keys are wiped first | [IG 10.3.F][ig] | Partly | Our updates keep the keys. NIST allows that when only the load test is claimed, and the loader and the SE052F stay as they are. A lab has to agree with that reading |

## 4. Firmware integrity and start-up (areas 5 and 6)

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 4.1 | All firmware is checked at start-up. A checksum is enough at Level 1, a signature from Level 2 | [Table 5][t5], [IG 10.2.A][ig] | Partly | The loader checks the firmware's signature [in the working memory][e24], where it runs. **Nothing checks the loader itself.** It is write-protected on a closed chip, but NIST counts only memory that can never be rewritten as exempt ([IG 5.A][ig]) (G7) |
| 4.2 | The checking algorithm passes its own test first | [IG 10.2.A][ig] | Partly | The loader does it [in the right order][e25]. The firmware, which checks its own signature again, [does it the wrong way round][e26] (G5) |
| 4.3 | The firmware can't be changed by other programs | [Table 5][t5] | Met | Only signed firmware starts, and there is no way to load a program beside it. **Compromise:** the code [runs unencrypted from a memory outside the main chip][e27]. That is inside the box, so Level 1 allows it. Someone with probes in an open box could still change it |

## 5. Physical security and side channels (areas 7 and 8)

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 5.1 | Parts of normal production quality | [Table 5][t5] | Hardware | Standard catalogue parts, in the [board files](../hsm-board-v6/ball/README.md). No box exists |
| 5.2 | Tests against side channels | [SP 800-140F][f140], [NIST's tables][t1] | Not applicable | NIST's page says this area isn't enforced yet. Nothing was measured. What the code does is in row 10.1 |

## 6. Algorithms

"Until" is from NIST's [transitions page][trans], last changed on 30 December 2026. It replaces the dates in SP 800-131A and IR 8547.

**Every row lacks the same thing: a NIST algorithm certificate (CAVP).** An accredited lab has to run those tests, so no row is more than "partly" (G14).

| # | Algorithm here | Standard | Until | Status | Evidence |
| --- | --- | --- | --- | --- | --- |
| 6.1 | ML-DSA-87 and -65 signatures | FIPS 204 | No end date | Partly | NIST's 350 vectors for these two sets [pass on a PC][e28] (run today) and on an [emulated Cortex-M33][e29]. Not yet on this board's Cortex-M7 |
| 6.2 | ML-KEM-1024 and -768 | FIPS 203, SP 800-227 | No end date | Partly | The same, with 160 vectors, including the checks of a received key |
| 6.3 | ECDSA and ECDH, P-384 and P-521 | FIPS 186-5, SP 800-56A | Acceptable through 2028, deprecated from 2029, gone from 2033 | Partly | [Fixed known answers][e30]. A received point is [checked][e31] before use. The box returns the bare shared secret, so NIST would certify that step only |
| 6.4 | RSA 2048 to 4096 signatures | FIPS 186-5 | As 6.3 | Partly | [Own key generator][e32] with tests. The PC does the hashing, and may pad PSS itself, so the box [can't see which hash was used][e33] |
| 6.5 | AES-256-GCM for stored keys | SP 800-38D | No end date | Partly | The box makes each 96-bit nonce with its own random generator ([key store][e34], [second layer][e35]), which is NIST's scenario 2 in [IG C.H][ig] |
| 6.6 | AES-GCM encryption as a service for the PC | SP 800-38D, [IG C.H][ig] | Not allowed like this | **Not met** | The [nonce comes from the PC][e36], and the approved build [still passes the test that uses it][e37] (G1). Decrypting is fine |
| 6.7 | AES-CBC, CTR and CMAC for the PC | SP 800-38A, 38B | No end date | Partly | [Code and tests][e38] |
| 6.8 | AES-256 key wrap (KWP) for backups and shares | SP 800-38F | No end date | Partly | [Backups][e39] and [shares][e40]. It replaced AES-CBC with a separate MAC, which NIST now calls deprecated for wrapping. [Old backups][e41] in that format can still be restored |
| 6.9 | SHA-256, -384, -512 and HMAC | FIPS 180-4, 198-1 | No end date | Partly | [Known answers][e42] at each start. NIST marks HMAC keys under 128 bits for retirement, and the box [refuses them][e43] |
| 6.10 | HKDF on the joint secret of ECDH and ML-KEM, for sharing a backup key | SP 800-56C, [IG D.S][ig] | No end date | Partly | [Share box, version 2][e44]: P-384 with ML-KEM-1024, one fixed pair, hashed together as NIST allows |
| 6.11 | HKDF on a stored key, for backup and storage keys | SP 800-108, 800-133 | See G9 | Partly | [Storage key][e45] and [backup key][e46]. NIST approves HKDF by name only after a key agreement. A lab would have to accept it here, or the box uses an SP 800-108 function |
| 6.12 | PBKDF2 for PINs | SP 800-132, [IG D.N][ig] | No end date | **Not met** | 10,000 rounds of HMAC-SHA-256, as NIST suggests. But the [salt is fixed][e47], and NIST asks for 128 random bits (G3) |
| 6.13 | HMAC_DRBG with SHA-256 | SP 800-90A | No end date | Partly | [30 NIST vectors][e48] pass |

## 7. Random numbers

The main chip's random source has its own NIST certificate, [E255][e255], for chip revision B. **The certificate covers ST's source only when it is set up exactly as ST tested it.**

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 7.1 | The certified settings | [E255][e255] and its [public use document][e255doc] | Partly | Written as `0x08F01E00`, `0x6A92` and `0x2F83F` at 48 MHz ([code][e49]), and [checked by our model][e50]. **The box itself never reads them back,** and doesn't check that the source's version register says `0x42` (G6) |
| 7.2 | The certified conditions: 25 °C, 3.3 V, a 300 MHz bus | [E255][e255doc] | Partly | Our [bus runs at 200 MHz][e51]. The 48 MHz clock that drives the source is the same. Ask ST or a lab whether that matters (G6) |
| 7.3 | Errors stop the output | [E255][e255doc], SP 800-90B | Met | Every word is [dropped if an error shows][e52], with one restart. After that the box restarts and [makes no keys][e53] |
| 7.4 | Health tests at the start and all the time | SP 800-90B, [IG 10.3.A][ig] | Met | In the certified source, and [our own on top][e54] ([test][e55]) |
| 7.5 | At least 112 bits of entropy behind each key | [IG 9.3.A][ig] | Met | The seed is [96 bytes][e56] straight from the source. The SE052F's extra bytes [count for nothing][e57] |
| 7.6 | The generator built as SP 800-90C says, with a new seed after 2¹⁷ bits | [IG D.U][ig] | Partly | It reseeds after [1,000 requests][e58], however large they are (G8). NIST asks for this only from 20 May 2028 |

## 8. Keys and other secrets (area 9)

| Secret | Where it is kept | Protected by | Goes when |
| --- | --- | --- | --- |
| Private keys of the HSM part | Three memories | AES-256-GCM twice: store key, then the secret in the SE052F behind the PIN | Deleted, set up again, or wiped |
| PIV and OpenPGP keys | Three memories | AES-256-GCM once, under the store key | Reset of that card, or wiped |
| Store key | Half worked out from the main chip's hidden key, half in the SE052F | Both chips needed | Wiped in the SE052F first |
| Secret behind the PINs | SE052F | PIN and a count of tries | Wiped |
| Backup key | Three memories, and as shares with people | As an HSM key. Shares: ML-KEM-1024 with P-384 | Set up again, or wiped |
| PINs | Nowhere. The SE052F holds a key made from each HSM PIN. PIV and OpenPGP keep a PBKDF2 hash | PBKDF2 | Changed or wiped |
| Generator state, keys in use | Main chip's own memory | Inside the chip | Overwritten after use, lost at power-off |
| Main chip's hidden key | Main chip | Only its AES block can use it | Can't be wiped. It opens nothing once the SE052F is wiped |

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 8.1 | Keys come from the approved generator | SP 800-133, [IG D.H][ig] | Met | All key generation draws from [one generator][e59] |
| 8.2 | Keys leave only encrypted, when a computer carries them | [IG 9.5.A, D.G][ig] | Met | Export is [always wrapped][e60], and the approved build [gives no share in clear][e5] |
| 8.3 | Keys enter only encrypted, when a computer carries them | [IG 9.5.A, D.G][ig] | **Not met** | A share of a SmartCard-HSM type backup key still enters [as 32 bare bytes over USB][e61], in the approved build too. So does a [new PIV management key][e62] (G10) |
| 8.4 | Two separate steps before any secret comes out in clear | [IG 9.5.A][ig] | Met | Only the normal build can show a share: [officer's PIN][e63], then `APPROVE`. The approved build can't |
| 8.5 | PINs are typed without showing them, and a new one twice | [IG 10.3.C][ig] | Met | [Stars on the screen][e64], and [two different entries are refused][e65]. [PINs over USB are refused][e66] |
| 8.6 | Stored secrets are protected by an approved method, or counted as clear | [IG 9.6.A][ig] | Partly | AES-256-GCM, as in the table above. The keys for it come from HKDF (G9) and from a hardware AES block that is never tested (G4) |
| 8.7 | Old copies and swapped memories give nothing | Our own, beyond Level 1 | Met | [Old copies][e67] and [another box's memories][e68] are refused |
| 8.8 | Secrets in working memory are overwritten after use | [IG 9.7.B][ig] | Met | [Writes the compiler can't leave out][e69]. The [audit][e2] checked where they are used |
| 8.9 | A way to wipe all keys, and to see that it is done | [IG 9.7.B][ig] | Partly | Switch 5, then `APPROVE` for 10 seconds. The [SE052F goes first][e70], every copy is read back, and only then does the screen say [ALL KEYS WIPED][e71] ([test][e72]). Missing: it is refused while switch 8 is on, and the W72 isn't wiped (G11) |

## 9. Self-tests (area 10)

NIST's list of what to test is [IG 10.3.A][ig]. Any failure leads to the [error state][e73].

| # | What | When | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 9.1 | SHA-2, HMAC, HKDF, PBKDF2, AES-GCM, CBC, CMAC, KWP, DRBG | Before the key store opens | Met | [Code][e74], [test][e75] |
| 9.2 | ECDSA and ECDH with P-384 | Before the first command | Met | [Code][e76]. One curve of each kind is enough |
| 9.3 | ML-DSA: making a key, signing, checking | Before the first command | Met | Both sets, and [a bad signature][e77]. NIST also recommends, without requiring it, cases that exercise every retry path in signing. Not done |
| 9.4 | ML-KEM: making a key, sealing, opening, and the refusal path | Before the first command | Met | Both sets, [same place][e76] |
| 9.5 | RSA signature | Before its first use | Met | [Code][e78]. The box has no command that checks an RSA signature |
| 9.6 | The loader's own copy of SHA-384 and ML-DSA | Before the loader uses it | Met | [Code][e79]. NIST asks for each separate copy to be tested |
| 9.7 | **The chip's hardware AES,** which makes the storage key | Before its first use | **Not met** | It is [run twice and compared][e80], which finds a glitch but not a wrong result (G4) |
| 9.8 | Each new key pair works | When it is made | Met | [ECDSA][e81], [ML-DSA][e82], [ML-KEM][e83], [RSA][e84] |
| 9.9 | New firmware | When it is loaded | Met | Row 3.4 |
| 9.10 | The error state refuses everything until a restart passes | After any failure | Met | Answer `6F5F` ([code][e13]) |
| 9.11 | Tests repeated while the box runs, and a log of errors | Level 3 only | Not applicable | [IG 10.3.D and 10.3.E][ig]. Once a day the box does [read all three memories][e85]. Repeating the self-tests is proposed in row C8 of the specification |

## 10. Life cycle and other attacks (areas 11 and 12)

| # | NIST asks | Source | Status | Evidence, and what is missing |
| --- | --- | --- | --- | --- |
| 10.1 | A list of the other attacks the box is built against | [IG 12.A][ig] | Partly | Built: [blinded and checked RSA][e86], [the case switch][e87], [repeated checks against glitches][e88], and a button press for each use of a key. Missing: one list for this box that says what each does and doesn't stop (G13) |
| 10.2 | Everything under version control | [Table 5][t5] | Met | This repository, for hardware, firmware and documents |
| 10.3 | A finite state model | [Table 5][t5] | **Not met** | I found none for any of our boxes (G13) |
| 10.4 | Source code with comments, and drawings | [Table 5][t5] | Met | [Firmware][e89], [schematic](../hsm-board-v6/ball/schematic.pdf) |
| 10.5 | Tests of every function that matters for security | [Table 5][t5], [Table 4][t4] | Hardware | [Run today](#test-runs-behind-this-page), but on PCs, emulators and our model only. [USB has run nowhere][e90] |
| 10.6 | Set-up steps, and guidance for officer and user | [Table 5][t5] | Partly | [Set-up][e91] and [first certificates][e92]. Missing: [a tool for the first image][e93], tried steps for closing the chip, and how to choose the approved build (G2) |
| 10.7 | Known weaknesses (CVEs) tracked for every part | [IG 11.A][ig] | **Not met** | There is a [library check][e94], but it runs by hand and [misses the ball board's own list][e95]. I ran it: [one finding](#known-weaknesses-in-libraries) (G12) |
| 10.8 | A security policy in NIST's layout | SP 800-140B | Partly | [A draft exists](security-policy.md), for board version 3 with another main chip. It doesn't describe this box (G13) |

## 11. What Level 2 would add

Level 2 isn't claimed. These rows aren't in the count.

| # | NIST asks | Source | Today |
| --- | --- | --- | --- |
| 11.1 | Seals or a case that shows opening, and that hides what is inside | [Table 5][t5] | Not there. An opaque case with seals would do. Potting is undecided |
| 11.2 | A PIN that meets SP 800-63B | [SP 800-140E][e140], [SP 800-63B-4][b63] | [6 characters][e96] for the user, [8][e97] for the officer. As the only factor, NIST now wants 15. A PIN that only unlocks a device needs 4, with at most 10 tries, and that is how ours works. A lab decides which one applies |
| 11.3 | No well-known default PINs | SP 800-63B-4 | PIV starts with [`123456`][e98], as the PIV tools expect, and with the [well-known management key][e99] |
| 11.4 | Integrity by signature, and status after a wipe | [Table 5][t5] | Built |
| 11.5 | Secure delivery | [Table 5][t5] | [Notes for recipients](recipient-note.md) exist, for the older board |

## What has to change

In the order I would do them. **G1, G2, G4, G5 and G6 are small changes in our own code.**

| # | The firmware or documents shall | Closes | Cost or compromise |
| --- | --- | --- | --- |
| G1 | make the nonce itself when the PC asks for GCM encryption, or refuse that command in the approved build | 1.2, 1.4, 6.6 | PC programs that choose their own nonce stop working, and our own Python tools have to change |
| G2 | have one named approved build for the ball board, and refuse to compile with `approved-mode` beside `threshold` or `dev` | 1.3, 10.6 | M-of-N and the approved mode can't be in one box at once |
| G3 | keep a random 16-byte salt for each PIN | 6.12 | The salt has to change together with the PIN in the SE052F, which is why it is fixed today. A device secret is mixed in already, so this is about the rule more than an open door |
| G4 | test the hardware AES with a known key and answer before using the hidden key | 8.6, 9.7 | None that I know of |
| G5 | run the ML-DSA self-test before the firmware's own signature check | 4.2 | Two lines change places |
| G6 | read the three random source settings back, and check its version, at each start. Ask ST about the 200 MHz bus | 7.1, 7.2 | A chip of another revision would refuse to start |
| G7 | check the loader at start-up, at least with a checksum | 4.1 | The loader has 41 of its 48 KB in use |
| G8 | count the bits handed out and reseed after 2¹⁷ | 7.6 | Slightly slower for large requests. Not due before 2028 |
| G9 | use an SP 800-108 function for storage and backup keys, or have a lab accept HKDF there | 6.11, 8.6 | Stored keys and old backups need a second format. Cheap now, before real boxes hold keys |
| G10 | refuse a share and a PIV management key in clear over USB in the approved build | 8.3 | Backup keys from a real SmartCard-HSM can't be joined that way, and PIV tools can't change that key |
| G11 | wipe with switch 8 on, and wipe the W72 | 8.9 | The first is decided already (L6 in the specification). The W72 isn't connected to the firmware yet and holds no keys |
| G12 | run the library check on the ball board's list too, with a written answer for each finding | 10.7 | A little work for each release |
| G13 | add a security policy for this box, with its parts, roles and services, other attacks, and state model | 1.1, 3.1, 10.1, 10.3, 10.8 | Writing only |
| G14 | get algorithm certificates, and then module testing, from an accredited lab | Section 6, and every "met" | Money and months. Only worth it if someone needs the certificate |

Then repeat every test on a real box. That is the only way from "met" here to evidence a lab could use.

## Where our own pages were wrong

Found while checking, not fixed here:

- **Specification, row E3** says that the random source's settings are read back after writing, and the version 0.5 update in pull request 50 marks that as built. They are written and not read back (row 7.1).
- **Specification, row T6** says the second check for old firmware, in the SE052F, is only designed. [It is built.][e100]
- **[The random generator's comment][e101] and [the approved-mode page][e102]** say that no assessment of the random source exists. That holds for the RP2350 boards, not for this one.
- **[The crash handler's comment][e103]** says it never logs the message, because it can hold secrets. [It does log it][e104] to the debug port. Only a closed chip shuts that port.

## Test runs behind this page

Run on 1 January 2027 at commit `fc2ef62`, in the cloud, not on cisco-v100.

| What | Result |
| --- | --- |
| Firmware tests on a PC, everything switched on | 708 passed, 3 skipped by design |
| Firmware tests on a PC, approved build | 702 passed, 3 skipped by design |
| Loader logic on a PC | 15 passed |
| NIST's ML-DSA and ML-KEM vectors on a PC | 4 sets passed |
| Finished loader and firmware on our model of the board (`test_whole.py`) | 16 passed |
| Firmware on an emulated Cortex-M7 (`test_outside.py`) | 31 passed |
| Approved build for the real chip | Compiles: 657 KB, without code for P-256, secp256k1 or M-of-N |

The approved build was tested on a PC only, not on the emulated chip or the model. To repeat the rest: [the steps in the ball guide][e105].

### Known weaknesses in libraries

`cargo audit` with the RustSec list of 1 January 2027, on the ball board's own list of libraries:

- **`rsa` 0.9.10, [RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071):** timing can leak an RSA key. Our code blinds each operation, but the arithmetic still isn't constant-time. Version 0.10 fixes it, by the advisory.
- **`heapless` 0.8.0:** nine reports of unsafe code. Only the SD card library uses this version, and the ball board has no SD card.
- **Other boards, same repository:** their list also names `p521` 0.14.0, with [RUSTSEC-2026-0662](https://rustsec.org/advisories/RUSTSEC-2026-0662), which can expose a P-521 key. The ball board has the fixed 0.14.1. I didn't check whether our code on the other boards is affected, and the update is small.

## Sources

Read on 1 January 2027:

- [FIPS 140-3 implementation guidance][ig], 3 December 2026. I read the sections named on this page, not all of it
- NIST's module testing tables: [what may be emulated][t4], [requirements by area][t5], [number of test items][t6], [what isn't enforced][t1]
- [Algorithm end dates][trans], 30 December 2026
- [Entropy certificate E255][e255] and its [public use document][e255doc]
- [SE052F certificate 5139][c5139]
- [SP 800-140E][e140] and [SP 800-140F][f140]
- [SP 800-63B-4][b63], as excerpts

**Not read:** ISO/IEC 19790 and 24759 (paid), NXP's security policy for the SE052F, and the SP 800-38, 56, 90, 108, 132 and 133 papers themselves. What this page says of those comes from the implementation guidance.

Earlier review: [FIPS re-check for rev C](../review/rev-c-fips-recheck-2026-12-31.md).

[fwc]: https://github.com/Ziggista/HSM-lol/tree/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e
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
[e1]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/secure_chip/se05x/mod.rs
[e2]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/AUDIT_2026-10.md
[e3]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/APPROVED_MODE.md#L33
[e4]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/decrypt.rs#L126
[e5]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L52
[e6]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L224
[e7]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/modules.toml#L76
[e8]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L74
[e9]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/SC_HSM_APDU_REFERENCE.md#L1
[e10]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/SERIAL_CLI.md#L1
[e11]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L1
[e12]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/run.rs#L831
[e13]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/apdu/dispatcher.rs#L393
[e14]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/loader/src/main.rs#L97
[e15]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_whole.py#L156
[e16]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/SERIAL_CLI.md#L28
[e17]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/secure_chip/vault_tests.rs#L267
[e18]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_outside.py#L116
[e19]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/cli/status.rs#L162
[e20]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/update.rs#L108
[e21]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/u5boot/src/outside.rs#L105
[e22]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_outside.py#L336
[e23]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_whole.py#L128
[e24]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/loader/src/main.rs#L7
[e25]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/loader/src/main.rs#L100
[e26]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/run.rs#L834
[e27]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L108
[e28]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/pqc/tests/acvp.rs#L75
[e29]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/evidence/acvp-cortex-m33.txt#L515
[e30]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/ecc_kat.rs#L1
[e31]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/asymmetric.rs#L926
[e32]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/rsa_keygen.rs#L1
[e33]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/APPROVED_MODE.md#L99
[e34]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/storage/keystore_v2.rs#L893
[e35]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/secure_chip/vault.rs#L379
[e36]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L198
[e37]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L477
[e38]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/cipher_sym.rs#L6
[e39]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/security/kwp_blob.rs#L1
[e40]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/security/share_box.rs#L1
[e41]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/APPROVED_MODE.md#L54
[e42]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L116
[e43]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/APPROVED_MODE.md#L48
[e44]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/security/share_box.rs#L21
[e45]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/run.rs#L126
[e46]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/security/kwp_blob.rs#L38
[e47]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/secure_chip/vault.rs#L187
[e48]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/drbg.rs#L158
[e49]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/hw/src/rng.rs#L9
[e50]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/whole.py#L553
[e51]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/hw/src/start.rs#L6
[e52]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/hw/src/rng.rs#L48
[e53]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_whole.py#L212
[e54]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/drbg.rs#L90
[e55]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/drbg.rs#L183
[e56]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/drbg.rs#L13
[e57]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/rng.rs#L226
[e58]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/rng.rs#L24
[e59]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/rng.rs#L188
[e60]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/export_key.rs#L7
[e61]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/key_domain.rs#L49
[e62]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/piv/commands/set_management_key.rs#L17
[e63]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/SERIAL_CLI.md#L53
[e64]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/pin_pad.rs#L225
[e65]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/pin_pad_tests.rs#L363
[e66]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/pin_pad_tests.rs#L231
[e67]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_outside.py#L221
[e68]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_outside.py#L256
[e69]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/security/zeroize.rs#L1
[e70]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/zeroise.rs#L356
[e71]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/zeroise.rs#L287
[e72]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/tests/test_outside.py#L424
[e73]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L61
[e74]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L316
[e75]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L484
[e76]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L335
[e77]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L267
[e78]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/selftest.rs#L353
[e79]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/u5boot/src/image.rs#L162
[e80]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/hw/src/saes.rs#L65
[e81]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/asymmetric.rs#L210
[e82]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L130
[e83]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/pqc.rs#L146
[e84]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/rsa_pool.rs#L794
[e85]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/run_outside.rs#L214
[e86]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/asymmetric.rs#L1016
[e87]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/hw/src/tamp.rs#L60
[e88]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/u5boot/src/outside.rs#L124
[e89]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/app/src/main.rs#L1
[e90]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L132
[e91]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L89
[e92]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/SERIAL_CLI.md#L87
[e93]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L92
[e94]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/.github/workflows/build.yml#L294
[e95]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/.github/workflows/build.yml#L299
[e96]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/verify.rs#L29
[e97]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/sc_hsm/commands/initialize.rs#L151
[e98]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/piv/mod.rs#L49
[e99]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/protocol/piv/mod.rs#L58
[e100]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/port/run_outside.rs#L132
[e101]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/firmware/src/crypto/rng.rs#L7
[e102]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/APPROVED_MODE.md#L100
[e103]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/app/src/main.rs#L91
[e104]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/stm32h7/app/src/main.rs#L106
[e105]: https://github.com/Ziggista/HSM-lol/blob/fc2ef6252160e3f6f6c217cdc4882cea0cfa691e/docs/STM32H7.md#L158
