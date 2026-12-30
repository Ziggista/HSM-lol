# DIY post-quantum HSM: product specification

Version 0.1, 30 December 2026. This is the target the board, firmware and paperwork are built to. It follows the [design review](../review/hsm-design-review.md). Nothing here has been built or bought yet.

## The product in one paragraph

A USB-C key that holds post-quantum (ML-DSA-65) and classical certificate keys, asks for a PIN and a button press before signing, keeps three copies of its key store, and backs up to a 2-of-3 split. It is built from parts anyone can buy, runs open firmware, and comes with the documents a FIPS 140-3 Level 1 self-assessment needs. It is unaudited and unvalidated, and says so.

## Architecture decision

**Fit a certified NXP SE052F secure element now. Leave an empty standard TPM position beside it, which can take a certified ST TPM today or SEALSQ's post-quantum TPM when it ships. The firmware talks to whichever is fitted through one small interface.**

| Option | Verdict | Why |
| --- | --- | --- |
| **NXP SE052F** | **Fitted** | FIPS 140-3 Level 3 (certificate 5139). In stock at distributors for about US$4.50 at 50. Public datasheet and an open (Apache 2.0) host library. |
| **Standard TPM position (QFN32)** | **On the board, unfitted** | Costs only board space. TPMs from different makers share this package and command set, so one position covers the next two rows. |
| ST ST33KTPM2X TPM 2.0 | Can be fitted in that position now | [FIPS 140-3 Level 1 overall, Level 3 physical, certificate 5570](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5570), November 2026. Classical algorithms only. [Sold through ST's own store](https://www.st.com/en/secure-mcus/st33ktpm2xi2c.html); I found no price. |
| SEALSQ QVault TPM 185 | **The upgrade to aim for** | A TPM with ML-DSA-44, 65 and 87 inside, using standard TPM commands, in the same package. Its [datasheet](https://www.sealsq.com/hubfs/Data%20Sheets/QVaultTPM_185_Datasheet.pdf?hsLang=en) is preliminary, part numbers are "TBD", and its certifications are "targeted". Not buyable yet. |
| SEALSQ QS7001 | Dropped as a target | It's a blank secure microcontroller: we'd write its firmware under an NDA. The QVault TPM 185 is the same silicon family with the firmware already done. |

### What a TPM would and wouldn't add

| Job | TPM 2.0 | SE052F | Verdict |
| --- | --- | --- | --- |
| Verify the firmware | **No.** A TPM only records what it is told. On a PC the processor's fixed start-up code does the measuring; this chip's start-up code doesn't. A swapped firmware could report the "right" measurements. | No | The main chip's secure boot, plus the start-up signature check, does this job |
| Tie the storage key to a firmware version | Yes, weakly, for the reason above | No | Small gain |
| Counters that can't be rolled back | Yes | Yes | Equal |
| PIN lockout | Yes, a standard, well-documented feature | Yes, to be confirmed in its FIPS configuration | TPM is the safer bet |
| Validated randomness | Yes | Yes | Equal |
| Snooping on the wires between chips | Encrypted sessions, if the firmware checks the TPM's identity | Encrypted link with per-board keys | Equal, both need care |
| Buy in small numbers | ST: maker's store, price unknown. Infineon: no FIPS 140-3 TPM found | Distributors, price known | SE052F today |
| ML-DSA key held inside the chip | **Yes, with the QVault TPM 185, once it ships** | No | The reason to keep the TPM position |

**Does a TPM change the architecture?** Partly. It doesn't replace secure boot, and it doesn't beat the SE052F on anything you can buy today. But it is the only route here to an ML-DSA key that never leaves a tamper-resistant chip, so the empty position is now a standard TPM position, and the firmware keeps the secure chip behind one interface so the SE052F can be swapped for a TPM without rework.

### What each chip does

| Job | Chip | Validated? |
| --- | --- | --- |
| USB, commands, ML-DSA signing, key store | RP2354A (main chip) | No |
| Random seed | SE052F, mixed with the main chip's generator | SE052F: yes. Main chip: no |
| PIN attempt limit | SE052F | Yes |
| Half of the storage key, released only after a correct PIN | SE052F | Yes |
| Three copies of the encrypted key store | Main chip's flash, plus two M95P08 | Not applicable |
| Classical P-256 and P-384 keys that never leave certified hardware (later, optional) | SE052F | Yes |

### What this buys

- **A stolen board can't be brute-forced offline.** Today the key store is protected by a secret in the main chip's fuses, and a laser attack has read those fuses. With the SE052F, an attacker also needs the PIN, and the secure element counts the attempts.
- **Rollback stops mattering for PINs.** The attempt counter lives in the secure element, not in memory an attacker can rewrite.
- **Validated randomness** for key generation.

### What stays unvalidated, stated plainly

- ML-DSA runs in the main chip. The seed is in the main chip's memory while signing. No certified chip you can buy does this yet.
- The firmware as a whole, the main chip, and the link between the two chips have no certificate.
- Side-channel resistance of ML-DSA on the main chip is untested.

## Hardware (board version 3)

Version 2 plus:

| Item | Requirement |
| --- | --- |
| Secure element | SE052F2HN2/Z019HJ, fitted, on its own two-wire bus with its reset line to the main chip |
| TPM position | Unfitted QFN32 position with the standard TPM pinout, on a second two-wire bus, with reset and interrupt lines |
| Fallback | The board must work with neither secure chip fitted |
| Everything else | As version 2: three buttons, two lights, two storage chips, USB protection, screw holes |
| Case | Sealed or tamper-evident, leaving the USB socket and APPROVE button reachable |

## Firmware milestones

| Milestone | Contents | Needs |
| --- | --- | --- |
| **M1: usable** | Runs on real boards. ML-DSA-65 keys and certificates. 2-of-3 backup. Three-copy storage with scrub and status. APPROVE press required per signature (can be turned off per key by the SO). The six approved fixes from the review. Production lock procedure for the 2 MB chip. | Real Pico 2 boards, then version 3 boards |
| **M2: hardened** | Secure chip in use, behind one interface (SE052F first, TPM second): random seed, PIN attempt limit, PIN-gated storage key. Encrypted link between the chips. Shares encrypted to each holder before they leave the board. | Version 3 boards |
| **M3: optional** | Classical CA keys held inside the SE052F. ML-DSA keys held inside a QVault TPM 185. | SEALSQ's answers and parts |

M1 is what "usable" means. A board can be handed to a friend at M1, and updated to M2 later, because the secure element is already on it.

## Firmware signing key

**Decided by Ziggista on 30 December 2026, in two stages: one shared test key for now, then a pipeline that gives each board its own keys, handed to its owner, with the provisioner's copy deleted.**

| Stage | Signing keys | Boards | May go to friends? |
| --- | --- | --- | --- |
| **1. Test** | One shared test key pair (working and spare) that you keep | Pico 2 boards and the first custom boards | **No** |
| **2. Pipeline** | Two keys made per board, as in the table below | Every board in a 20 or 50 run | Yes |

**A test board stays a test board.** Locking burns the key fingerprints into fuses and closes the remaining slots, so a board locked with the test key can never move to its own key. Whoever holds the test key can open every test board. So:

- Mark each test board, on the board and on its record sheet, as "TEST KEY".
- Keep test boards yourself. Use them for development, practice restores and as spares for your own lab keys if you accept that risk.
- Lock only as many boards with the test key as testing needs. Leave the rest of the first five unlocked until the pipeline exists, so they can still get their own keys.
- Keep the test key as carefully as a real one while any test board holds a key you care about.

The rest of this section describes stage 2.

| Point | How it works |
| --- | --- |
| Keys per board | Two key pairs, made for that board at provisioning: a working key and a spare. Both fingerprints go into the board's fuses. No other key can ever be added |
| Who holds them | The board's owner, on two media, kept apart from the board. For your own boards, that's you |
| Releases | Published as source, an unsigned image and checksums. Nobody publishes a signed image, because no key covers more than one board |
| Updating | The owner signs the published image and flash layout with their working key (one command), then loads it through the update command |
| Release authenticity | The firmware's start-up self-check uses a separate project release key. It proves the image is the published one. It cannot make a board run anything, so it is not a master key |
| Working key lost | Sign with the spare. Make no further changes; there is no way to add a replacement |
| Both keys lost | The board keeps working on its current firmware for good, but can never be updated. Back up its keys and plan to replace the board when an update matters |
| A key leaked | Sign an update with the spare and revoke the leaked key's slot, as upstream's guide describes. If both leaked, retire the board |

What it means: no single key opens every board. The owner trusts the provisioner on provisioning day only, because that is when the keys are made.

## Considered: signing key on a break-off tab

Ziggista's idea, 30 December 2026: a snap-off piece of each board that holds that board's signing key and is stored apart from it. **Assessed. Recommended form: a separate small "key card" with a secure chip, not a tab joined to the main board. Proposed for stage 2; no change to board version 3.**

| Version of the idea | Verdict | Why |
| --- | --- | --- |
| Plain memory chip or printed key | No | Anyone holding it can copy the key, the same as a USB stick or paper. No gain |
| Snap-off tab with a secure chip | Works, but awkward | JLCPCB counts a separable piece as a second design, so the fees are the same as a separate board. The wires across the break need a solid bridge, and snapping it can leave torn power and ground copper touching |
| **Separate key card with a secure chip** | **Recommended** | Same security, no change to the main board, no torn copper, and more cards can be made at any time |

How the key card works:

- **Chip.** NXP SE050E2. Its application note lists secp256k1, the curve the main chip's secure boot requires. About US$3 each at 25 from distributors. (The SE052F also has the curve, as a non-approved but allowed function, so it could be used if one chip type is preferred.)
- **Making the key.** The card sits in a reader, and its chip makes the key. The key never comes out. The provisioning script takes only the public half, to burn its fingerprint into the board. The provisioner never sees a private key, so the owner no longer has to trust them on provisioning day.
- **The reader.** A ready-made Pico board with a short program, about A$9, shared by any number of cards.
- **Signing an update.** Card in reader, PIN, and the signing tool sends the firmware's hash to the card.
- **Working and spare.** Two cards per board is the clean answer: one working, one spare, kept apart. One card plus an ordinary offline key file is cheaper, but that file is a key the provisioner has seen.
- **If a card is lost or dies,** use the other. If both are gone the board can never be updated, as today.
- **Sealed case and pipeline.** No conflict. Cards are separate from the board, and each board's keys are made by its own cards.

What it costs (board thread's estimates, A$ per HSM board, parts at distributor prices):

| | 5 boards | 20 boards | 50 boards |
| --- | --- | --- | --- |
| One card each | 17 | 8 | 6 |
| Two cards each | 23 | 13 | 11 |

Plus one reader at about A$9, and new software: a signing tool that builds the signature from the card's answer, since `picotool` only signs from a key file. That tool can't be tested until the update path works on real boards.

**Recommendation:** nothing changes for stage 1, which uses one test key. For stage 2, design the key card and its signing tool once the first five boards update correctly, and prove it with a secure chip on a breadboard first. Until then, per-board keys are files handed to the owner.

## Paper set

| Document | Status |
| --- | --- |
| [Security policy](security-policy.md) | Draft |
| [Provisioning procedure](provisioning-procedure.md) | Draft |
| [Recovery runbook](recovery-runbook.md) | Draft |
| [Note for recipients](recipient-note.md) | Draft |
| [Enquiry to SEALSQ](sealsq-enquiry.md) | Draft for you to send |
| Test evidence folder | Not started; needs real boards |

## Gates before boards go to friends

1. Firmware M1 passes on two ready-made boards.
2. Five version 3 boards built. At least two fully locked, updated once, and restored from backup.
3. The provisioning procedure has been run start to finish by following the document, with no improvising.
4. Then 20 or 50.

## Review of board version 3 and the case (30 December 2026)

I checked the board file's connections for the secure element, the TPM position and the APPROVE button against the pin map in the [version 3 README](../hsm-board-v3/README.md). They match. Nothing has been built or printed.

**Must be closed before ordering**

| # | Gate | Why |
| --- | --- | --- |
| G1 | Compare the inductor's pads (L1) with the maker's drawing | Carried over from versions 1 and 2; the board thread can't read the drawing |
| G2 | Compare the SE052F's centre pad with NXP's package drawing | Assumed 2.1 mm and grounded. A pad smaller than the chip's is low risk, but confirm it's ground |
| G3 | Before fitting a QVault TPM 185, check pins 29 and 30 against its drawing | The drawing was unreadable; the wiring rests on "standard TPM pinout" |
| G4 | Settle how the SE052F gets fitted | JLCPCB had none in stock, and may refuse chips sent in because of export-control terms. Pre-order through JLCPCB is the likely route |

**Design finding: sealing the case blocks firmware updates.** The boot button can't be reached once the case is closed, and a production firmware build only enters update mode through that button. So today an update means breaking the seals. Fix: a firmware command that restarts into update mode after the SO-PIN and a press of APPROVE. Secure boot still decides what will run. Sent to the firmware thread as an M1 requirement.

**Cost.** With the secure element the estimate is A$245 for 5, A$634 for 20 and A$1,423 for 50, before shipping, GST and cases. That is about A$13 a board more than version 2 at 50.

## Open items

- Price and JLCPCB supply of the SE052F: JLCPCB showed none in stock, so it may need to be ordered in or fitted by hand.
- Whether the SE052F's FIPS configuration allows a PIN-style login with an attempt limit exactly as planned. If not, the same result is reached with a key-based login derived from the PIN.
- SEALSQ's answers on the QVault TPM 185.
- The ST and SEALSQ TPMs do share one position on the two-wire bus, per the board thread's comparison, subject to gate G3.
- A TPM host library. wolfTPM supports the QVault TPM but is GPL or commercial; a small in-house command layer may suit open MIT firmware better.
