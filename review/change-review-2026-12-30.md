# Review of current and pending changes against the original

30 December 2026. Asked for by Ziggista: "review current and pending changes against original."

**Nothing here has run on real hardware. No board has been built or bought.**

## Verdict

The work is going in the right direction and most of my original findings are closed in code. It is not ready to trust yet. One bug is open in the release build, several new features burn fuses that can't be undone and have never run on a chip, and the certified secure chip on the board is not used by any firmware so far.

| Area | State |
| --- | --- |
| Firmware against upstream | Good quality, well tested on a PC. 9 commits on top of upstream, upstream history intact. One open bug, and five things that only a real board can prove |
| Board version 3 against the original board | Every change is deliberate and documented. Four checks are still open before ordering |
| Spec against your goals | Meets them. It has grown beyond them in three places, listed below |
| My 38 original findings | 24 closed, 5 partly, 9 open |

## What I compared, and how

| Thing | Original | Now | How I checked |
| --- | --- | --- | --- |
| Firmware | pico2hsm commit `fb5b5dd` | `firmware` branch at `b77f3cb` (GitHub) | Read the changes outside the copied ML-DSA library, about 9,000 lines. Ran the PC tests myself |
| Board | jenschr/RP2354A v1.1, commit `c6c1781` | `hsm-board-v3/` | Compared every part and every pad connection by script |
| Product | Your goal messages and my first review | `product/` and the pending items | Read against each other |

Tests I ran on the newest firmware commit:

| Test | Result |
| --- | --- |
| Firmware PC tests, default build | 625 passed, 0 failed, 2 skipped |
| Firmware PC tests, three-copy board with approved mode and rollback | 605 passed, 0 failed, 2 skipped |
| ML-DSA and share-split tests, including the NIST vectors | 8 passed, 0 failed |

I did not build the chip image, run the emulator, or rerun the 19 storage damage cases or the two-device backup test. The firmware thread says it hasn't rerun those on this code either.

## 1. Firmware against upstream

### What changed, and my read of it

| Change | Verdict | Notes |
| --- | --- | --- |
| ML-DSA-65 keys, stored as a 32-byte seed | Good | Hedged signing. Hash-only signing now needs a key made for it. New keys are test-signed |
| Random generator replaced with HMAC_DRBG | Good | Matches SP 800-90A and passes 30 NIST vectors. Failure resets the chip, with no fallback |
| Noise source health tests | Acceptable | See N6 |
| Start-up self-tests and error state | Good | Run before the key store opens. Any failure refuses every command |
| Firmware self-check with ML-DSA-65 | Good, with a limit | Finds damage. It can't keep out other firmware because its key is inside the image, and the code says so |
| APPROVE button | Good | Needs release then press, so a stuck button approves nothing. Covers all three applets, exports, split start and update mode |
| Update without opening the case | Reasonable | See N2 |
| ML-DSA backups with AES key wrap and HKDF | Good | Every byte of the file is protected; tests flip each one |
| Approved-mode build | Good | The document lists honestly what is still not approved |
| Three-copy storage | Good | The chip's own flash stays in charge. PIN counters and the anchor never go to the outside chips. This closes the rollback worry from my first review |
| Erase after a power cut | Good | Checked at every mount |
| Release that anyone can rebuild, signing for one board | Good | Refuses a key that isn't the board's. Test key marked TEST-ONLY |
| Retiring a leaked boot key | Careful, but risky by nature | See N1 |
| Rollback protection | Right idea | See N3 |

### New issues these changes introduce

| # | Issue | Why it matters | What I'd do |
| --- | --- | --- | --- |
| N1 | The firmware can now burn boot fuses (command 67, retire a key). | Its guards are sound: SO-PIN, a press, secure boot on, and proof the firmware is running on the other key. But it has never run on a chip, a mistake makes a board that never starts again, and it only works if provisioning leaves those fuses writable by firmware. That same openness is what a firmware bug could misuse | Prove it on a board you are willing to lose. Confirm which fuse pages the final provisioning step locks. Keep it out of stage 1 builds, which have one key |
| N2 | Update mode is now reachable over USB with the SO-PIN and a press. | Before, it needed the physical boot button. The new path is no weaker than a button under a seal, but the code that wipes memory and jumps to the boot ROM is hand-written assembly that no emulator can prove | Run the wipe in the emulator first. On hardware, try it on an unlocked board before any locked one |
| N3 | Rollback protection uses fuse rows 0x0C0 and 0x0C4, not the chip's default rows. | Burned on first start of a release build, for good. I could not confirm from here that these rows are free and correctly protected | Firmware thread to say why not the defaults. Leave it out of the first build and burn it last, on the board chosen to risk |
| N4 | The flash layout is not signature-checked by the chip (a provisioning setting, kept on purpose). | The firmware checks the layout when it starts, which is good. But if update mode ever accepts a replacement layout, someone with the case open could expose the PIN counters and roll them back | One hardware test: on a locked board, try to load a different layout in update mode. It must be refused |
| N5 | An open bug: on the real release image in the emulator, the SO-PIN was refused after a restart. | If real, a board would lock its owner out of every officer function after a power cycle | Blocker. No release until explained |
| N6 | The health tests watch the noise source after the chip has already processed it, and the second noise source upstream mixed in (the ADC) is gone. | Weaker fault detection than the standard intends, and one source instead of two | Say so in the security policy. Consider mixing the ADC back in as extra input |
| N7 | "Check and repair storage" needs no PIN. | Any program on the PC can start flash writes | Require the user PIN |
| N8 | A failed early self-test restarts the board forever with no light. | The owner sees a dead board and can't tell why | Flash the red light before restarting |
| N9 | Waiting for the button holds a command for up to 30 seconds. | Some PC software gives up sooner. Untested on hardware | Test with OpenSC and the certificate tool on the first board |
| N10 | A copy of the block holding the SO-PIN check now sits on the outside chips, sealed. | If the inside copy is damaged and someone put old chip contents back, an old SO-PIN could return | Low risk. Record it in the security policy |
| N11 | A failed erase on an outside chip is counted but the delete still reports success. | "Deleted" could leave a sealed copy on one chip until the next repair pass | Show it to the caller, or document it |

### Needs a real board

Secure boot refusing unsigned firmware, the rollback fuses, the key-retire command, update mode, USB behaviour during a button wait and a storage check, and signing time on the chip.

## 2. Board version 3 against the original board

The original has 36 parts and version 3 has 72. No original part was removed.

| Change to the original circuit | Reason given | My view |
| --- | --- | --- |
| Crystal capacitors 10 pF to 15 pF | Matches Raspberry Pi's circuit for this crystal | Fine |
| USB resistors 33 Ω to 27 Ω | Matches Raspberry Pi's USB circuit | Fine |
| Addressable LED replaced by plain green and red LEDs | The original ran a 5 V LED from 3.3 V signals | Fixes my finding R4 |
| USB socket changed, fuse and surge protection added | Factory can fit it in the cheap service; protection for carried boards | Fixes R1 and R2 |
| Added: two storage chips, APPROVE button, SE052F, empty TPM position, mounting holes | Your storage goal and my review | Connections match the pin map and the firmware's pins |

Firmware and board agree on every pin the firmware uses today: both storage chips, both lights and the button.

Still open before ordering, unchanged: the inductor's pads, the SE052F centre pad, the SEALSQ chip's pins 29 and 30, and how the SE052F gets fitted (JLCPCB had none in stock).

## 3. Spec and pending items against your goals

| Your goal | Met? |
| --- | --- |
| A cheap, effective HSM for lab practice | Yes on paper. Estimated A$245 for 5 boards |
| Post-quantum | Yes: ML-DSA-65 keys, certificates, backups |
| Backups, exports and split keys | Yes: T-of-N split and wrapped backups. Shares still leave in plain form (pending) |
| Local RAID, error checking, long-term storage | Yes: three copies with checksums and repair, chips rated 100 years at 40 °C |
| A run of 20 or 50, to give to friends | Not yet. Needs the stage 2 key pipeline and hardware results |
| Pass an assessment on paper | Mostly. The approved-mode build and self-tests are in. The entropy assessment and plain shares remain |
| A usable product, best we can | The firmware is close to "M1 usable" but not finished |

Where the scope has grown beyond what you asked:

| Growth | Cost | My view |
| --- | --- | --- |
| **SE052F secure chip, fitted** | About US$4.70 a board, a sourcing problem, a possible X-ray charge | **No firmware uses it yet.** Fit it on the first five boards so that work can start. Decide for the big run only once firmware proves it adds something |
| Retiring a boot key from firmware | Fuse-burning code, risk N1 | Useful only with two keys per board, which is stage 2. Leave it out of stage 1 |
| Three applets (HSM, PIV, OpenPGP) in every build | More code to test and trust | Upstream has them. For friends, consider shipping the HSM applet only |
| Key cards, TPM position | None until built | Fine as options. The empty TPM position costs nothing |

Pending items, in the order I'd do them: fix N5, finish M1, prove what the emulator can, bring up the five boards, then shares encrypted per holder, then the secure chip, then key cards.

## 4. My original findings: where each stands

| # | Finding | Now |
| --- | --- | --- |
| S1 | Signing key is a master key for every board | **Closed by decision.** Own keys per board in stage 2; tool exists. Stage 1 uses one test key and those boards must never be given away |
| S2 | Unprovisioned board protects nothing | Open by nature. Needs a tested provisioning routine on hardware |
| S3 | No rollback protection | **Partly.** Firmware rollback added, untested (N3). Storage rollback from outside chips closed by design |
| S4 | All shares pass through one PC | Open. Pending "encrypted shares" |
| S5 | No approve button | **Closed in code**, untested on hardware |
| S6 | Device signs blind for long messages | **Closed.** Hash-only signing needs a key made for it |
| S7 | No power-up self-tests | **Closed** |
| S8 | Unsigned images, home-made packaging | **Closed.** Repeatable release, production layout, per-board signing |
| S9 | One firmware slot | Open, accepted. Test a failed update on a locked board |
| S10 | Shares not verified after writing | **Closed.** The tool now checks shares and backups |
| S11 | No intermediate CA, CRL or alternative names | **Closed** |
| S12 | Shared test USB ID | Open. Still 0x1209 |
| S13 | Side-channel leakage untested | Open. Stays a lab device |
| B1, B2 | Outside chips could outvote or restore PIN counters | **Closed** |
| B3 | Delete must reach all copies | **Partly** (N11) |
| B4 | Don't revive upstream's old mirror code | **Closed.** New code on the current storage engine |
| B5 | Long retention and periodic checking | **Closed** |
| B6 | Off-board backup has no error correction | Open. It's a procedure; in the recovery runbook |
| B7 | Pin map conflicts | **Closed** |
| R1, R2, R4 | USB socket, surge protection, LED | **Closed** |
| R3, R6, R7 | USB shell, debug header, case | **Closed** |
| R5 | Inductor footprint | Open |
| R8 | Chip revision check | In the provisioning procedure; untested |
| F1, F2, F4, F8, F10 | Self-check, generator, self-tests, approved build, NIST vectors | **Closed** |
| F5 | Backup format | **Partly.** ML-DSA keys use the new format; other key types keep the old one so OpenSC can read them |
| F3 | Entropy assessment | **Partly.** Health tests in; no assessment (N6) |
| F7 | Erase old records | **Closed**, with N11 |
| F6 | Shares encrypted per holder | Open |
| F9 | PIN mixed into the storage key | Open, optional |

## 5. What I'd do next

1. Firmware thread: explain or fix N5, answer N3, and make N7 and N8 changes.
2. No ready-made boards will be bought (decided 30 December 2026). The first five custom boards are the first hardware test, in the bring-up order in the [product spec](../product/product-spec.md).
3. Build stage 1 without the key-retire command.
4. I update the security policy, provisioning procedure and recipient note to match the new firmware. They still describe several of these features as planned.

## Second look: firmware milestone 1 (`76b4993`, 30 December 2026, evening)

**Verdict: ready for the first five boards.** Nothing in it has run on a chip yet, and it is not yet ready for boards given away.

What I checked myself:

- **PC tests:** 795 passed, 0 failed with default features; 774 passed, 0 failed with the release feature set.
- **Fuse constants** against Raspberry Pi's SDK header `otp_data.h`: BOOT_FLAGS0 row 0x48, BOOT_FLAGS1 row 0x4B, rollback rows 0x4E and 0x51, boot keys at 0x80 and 0x90, SECURE_PARTITION_TABLE bit 9, ROLLBACK_REQUIRED bit 11, key valid bits from 0 and invalid from 8. All match the firmware and its desk check.
- **The changes since `b77f3cb`** (4 commits, 359 lines), read in full.

What I did not check: the 26 emulator cases, the update-mode memory wipe and the release image build. Those are the firmware thread's own results.

| Earlier point | Now |
| --- | --- |
| N5: SO-PIN refused after restart | Closed by the firmware thread's account: its test wiped the emulated flash first. No firmware change, and I did not rerun it |
| N1: command that burns a fuse to retire a key | Closed for stage 1. It is a build option, left out of the release, and the command answers "not supported" |
| N3: rollback used rows 0x0C0 and 0x0C4 | Closed. It uses the chip's own rows, and the release leaves rollback out |
| Repair command needed no PIN | Closed, with a test |
| No sign of a failed early self-test | Closed. Ten red blinks before the restart |
| Bench build with a boot log | Done. It refuses to build without the test key store, so it can't become a real release |
| N2: update-mode restart | Emulated only. Needs a board |
| N4: BOOTSEL refusing a replaced flash layout | Open. Needs a board |

New point:

- **N12: the rollback build is one-way for a board.** When a rollback build first starts under secure boot, the chip sets a permanent flag, and from then on it refuses any image without a rollback version. The normal release has none. So the board used for step 14 can never go back to the normal release. `RELEASES_PER_BOARD.md` still says each image carries a rollback version, which is no longer true of the default release. Asked the firmware thread to correct it.

Still open by design: encrypted shares, the SE052F backend, and my own security policy, provisioning procedure and recipient note, which lag the firmware.

## Third look: secure chip and sealed shares (`674b413`, 30 December 2026, late)

**Verdict: sound design, accepted for bench testing on the first five boards.** I found nothing that silently weakens a board that has been set up and checked. It has only ever run against a software model of the SE052F, so the first real chip decides.

What I checked myself:

- **PC tests:** 823 passed, 0 failed with the version 3 board features; 799 passed, 0 failed with the release feature set.
- **Read in full:** `secure_chip/vault.rs`, the changes to INITIALIZE and VERIFY, the seal and open code of the SE052F driver, and `security/share_box.rs`.

What I did not check: the emulator cases, the rest of the driver and its model, the link layer line by line, and the PC tool.

What holds up:

- A copy of the flash and fuses gives nothing to test a PIN guess against. Flash holds a check value of the storage secret, not a PIN hash.
- The secret in the chip can be read only after the chip accepts the PIN key. Someone with the link keys can delete it or use up the attempts, but not read it. The attempt counter can't be reset by deleting the PIN object, because that object can't be deleted.
- The secret leaves memory after any command that ends with no PIN verified.
- A board set up with the chip never drops back to working without it, including through INITIALIZE.
- A power cut during INITIALIZE leaves an SO-PIN that a second INITIALIZE accepts. There are tests for a cut at every step.
- Sealed shares need both P-256 and ML-KEM-768 broken, and the key is tied to the recipient's key and the whole message.

Points raised with the firmware thread:

| # | Point | Weight |
| --- | --- | --- |
| N13 | INITIALIZE replaces NXP's published link keys, which can't be undone, before it rejects a request that carries a PUK. A refused command should change nothing. Reorder the two checks | Fix |
| N14 | If the chip doesn't answer on a board that was never set up, INITIALIZE quietly sets the board up without it. Only the `status` check in the procedure catches this. For boards that leave your hands, a build option that refuses INITIALIZE without the chip would make it impossible to miss | Recommended before stage 2 |
| N15 | If the secure chip dies on a board that uses it, the board refuses INITIALIZE for good, so it can't be reused even empty. That follows from the design, but the guide doesn't say it | Document |
| N16 | Each PIN change or INITIALIZE leaves an object in the chip that can never be deleted. When the chip's memory is full, PIN changes and INITIALIZE stop working for good. The number is unknown until measured on a real chip. Report the count in `status` | Measure, then document |
| N17 | The chip's attempt limit for the user PIN is never below 3, and the firmware's own count goes back to 3 after a correct PIN whatever limit was set. The stricter of the two applies, so it is safe, but a limit above 3 doesn't behave as set | Minor |

**Follow-up, firmware `cc15b8c`:** N13 to N17 are fixed. I read the changes to INITIALIZE and `vault.rs` and reran the PC tests for the version 3 board features: 828 passed, 0 failed. The PUK refusal now comes before anything changes. A new build option, `require-secure-chip`, refuses INITIALIZE without the chip, for boards that go to other people. `status` shows PINs set so far and the chip's free memory. The configured attempt limit now holds exactly. The same commit closes an upstream fault found by the Bitcoin thread: the symmetric cipher command accepted any 32-byte key, so an EC key or ML-DSA seed could be used as an AES key. Only AES keys work there now. Later commits add PC software for use as an issuing CA, which I haven't reviewed.
