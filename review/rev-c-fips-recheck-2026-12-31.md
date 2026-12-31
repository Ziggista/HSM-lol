# "Large" rev C: criteria re-check and what else to add

As of 31 December 2026. I read the rev C README and factory test plan, its parts list and design script, the version 5 firmware summary, the earlier [design review](hsm-design-review.md), and NIST's live pages today. I changed no board files and ran nothing on hardware. Items marked **(check)** are from memory of a data sheet, not read today.

## Verdict

**The target still holds: a self-assessed FIPS 140-3 Level 1, with a few Level 2 features. The rules behind it are the same. The list of allowed algorithms is not.**

- **NIST brought its algorithm end dates forward on 23 December 2026.** P-256 and Ed25519 are deprecated today and can't be used for new signatures after 31 December 2027. Our loader checks firmware with P-256, so that is the one real change to make.
- **One old gap has closed.** The main chip's random source has a NIST entropy certificate, which the RP2350 never had.
- **Rev C needs no new chip.** The useful additions are wiring choices, footprints and labels. All of them together cost under A$1 a board.

## 1. What NIST's pages say today

### Unchanged

| Criterion | Status today | Source |
| --- | --- | --- |
| FIPS 140-3 is the standard | Yes. It still points to ISO/IEC 19790:2012. The 2025 edition of that ISO standard exists but NIST hasn't adopted it, and there is no FIPS 140-4 | [CMVP standards page](https://csrc.nist.gov/projects/cryptographic-module-validation-program/fips-140-3-standards) |
| FIPS 140-2 | All its certificates moved to the historical list after 21 September 2026 | [CMVP page](https://csrc.nist.gov/projects/cryptographic-module-validation-program) |
| Physical security by level | Level 1 production-grade parts. Level 2 an opaque cover that shows tampering. Level 3 a hard cover, tamper response and voltage and temperature protection | [NIST summary table](https://pages.nist.gov/ACMVPDocs/te-tables/te-table5.html) |
| Side channels (section 7.8) | Still not applicable. SP 800-140F still says "No additional requirements at this time" | [SP 800-140F](https://nvlpubs.nist.gov/nistpubs/SpecialPublications/NIST.SP.800-140F.pdf) |
| ML-DSA and ML-KEM | Approved, every parameter set, with no end date. NIST suggests ML-DSA-65 and ML-KEM-768 as defaults. Our ML-DSA-87 and ML-KEM-1024 are above that | [NIST timelines](https://csrc.nist.gov/projects/crypto-transitions/timelines) |
| AES, SHA-256 and up, HMAC_DRBG with SHA-256, PBKDF2 with SHA-256, AES key wrap | Acceptable, no end date | Same page |
| SE052F certificate 5139 | Active, Level 3, physical Level 4. It ends on 10 March 2029 | [Certificate 5139](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5139) |

### Changed since the 30 December review

| # | Change | What it means for us |
| --- | --- | --- |
| N1 | **New end dates for classical public-key algorithms.** NIST's [transitions page](https://csrc.nist.gov/projects/crypto-transitions), created 23 December 2026, says it replaces the dates in SP 800-131A and NIST IR 8547. P-256, P-224 and Ed25519: deprecated now, no new signatures or key agreement after 31 December 2027. RSA, P-384, P-521 and Ed448: acceptable to the end of 2028, deprecated from 2029, disallowed from 2033. Checking old signatures stays allowed | The earlier review offered P-256 for the firmware check and said Ed25519 and the NIST curves could stay in the approved build. Both are now out of date. See section 2 |
| N2 | **Wrapping keys with a cipher plus a separate MAC is now "deprecated"** for wrapping, and NIST's guidance strongly recommends against it. AES key wrap (KW, KWP) is acceptable | Confirms fix F5: move backups from AES-CBC with CMAC to AES-256 key wrap with padding, or AES-GCM |
| N3 | **Self-test rules for ML-DSA and ML-KEM are settled** in guidance item 10.3.A ([latest version 3 December 2026](https://csrc.nist.gov/Projects/cryptographic-module-validation-program/fips-140-3-ig-announcements)). Known-answer tests for key generation, signing and verifying on at least one parameter set. ML-KEM's decapsulation test must cover the rejection path. A sign-and-verify check on every new key pair. Since August 2026, a key rebuilt from its stored seed needs no new check | Our ML-DSA keys are rebuilt from a seed at each use, so the August change saves a check per signature. The start-up tests are still to be written |
| N4 | **The code integrity check's own algorithm must pass its self-test first** (items 10.2.A and 5.A, as summarised by a [third-party guide](https://www.nobreachsecurity.com/guides/fips-140-3/fips-140-3-approved-algorithms-and-self-tests); I didn't open the guidance PDF for this one) | The loader must run a known-answer test of its signature check before it checks the firmware |
| N5 | **New random generator rules, SP 800-90C.** Added to the approved lists on 22 June 2026. New submissions need not show compliance until 20 May 2028 | On paper, describe our generator in SP 800-90C terms. Nothing to build |
| N6 | **The main chip's noise source is certified.** NIST entropy certificate [E135](https://csrc.nist.gov/projects/cryptographic-module-validation-program/entropy-validations/certificate/135) covers the STM32U59x/5Ax random generator. It applies only with ST's register values (RNG_CR 0x00F11F00, HTCR 0x92F3, NSCR 0x1609, 48 MHz clock) from [AN4230](https://www.st.com/resource/en/application_note/an4230-introduction-to-random-number-generation-validation-using-the-nist-statistical-test-suite-for-stm32-mcus-and-mpus-stmicroelectronics.pdf) | Closes most of gap F3. The firmware must set exactly those values and read them back. I didn't check that it does |
| N7 | New guidance on environmental testing (7.4.A) and hybrid modules (1.B) | Level 3 and above, or software modules. Not ours |

One oddity: the overview page shows "Last Updated: December 30, 2027", which must be a typo for 2026. The timelines page shows 2026.

## 2. What that changes in our design

None of this needs a board change.

| # | Item | Today | Change |
| --- | --- | --- | --- |
| A1 | Loader's firmware check | ECDSA P-256 | **Move to ML-DSA-87**, with its own known-answer test first (N4). It also meets ASD's ask for post-quantum firmware checks. The loader is 37 KB of its 64 KB, and I haven't measured whether an ML-DSA verifier fits in the rest |
| A2 | Approved-mode build | Earlier advice kept Ed25519, RSA and the NIST curves | Approved: ML-DSA, ML-KEM, AES, SHA-2, HMAC. Allowed with a "deprecated" label: P-256 and Ed25519 until the end of 2027. RSA of 2048 bits or more, P-384 and P-521 are fine until the end of 2028 |
| A3 | CA key kept inside the SE052F | The chip does only classical algorithms | Use P-384 or RSA there, not P-256. **(check)** that its FIPS policy lists P-384. Its other jobs, the storage key, random numbers and counters, use AES and aren't affected by the new dates |
| A4 | Shares encrypted to each holder (fix F6) | Offered ML-KEM or P-256 | ML-KEM-1024 only |
| A5 | Backups (fix F5) | AES-CBC with CMAC | AES-256 key wrap with padding, or AES-GCM |
| A6 | Random generator | Not checked on this chip | ST's certified settings (N6), health tests, then HMAC_DRBG with SHA-256. Mixing in the SE052F's random numbers as well is fine |
| A7 | W72's built-in boot check | Off, because the locks stay off | Don't claim it. With the locks off, the paper claim for both chips is Level 1 physical only, which you've accepted |

**Level 2 physical is within reach** with your own printed case: opaque filament, and numbered seals over the screws or the seam. The board already has the case switch input on the chip's battery-backed tamper pin.

## 3. What else is worth adding to rev C

Ranked. Costs are for 5 boards at JLCPCB with GST and are my estimates, not quotes. A new kind of part adds JLCPCB's US$3.09 fee. I haven't checked that any of these fit on the 85 x 48 mm board.

| # | Addition | Why | Cost |
| --- | --- | --- | --- |
| 1 | **Wire the new APPROVE button straight to the main chip's own APPROVE pin (PC1),** beside the key row's `OK`. Keep it off the new expander chip and outside the DIP switch's cut | APPROVE is the one human check on every signature. The expander sits on the same two wires as the plug-in screen, so anything on those wires could fake a press | Nothing |
| 2 | **Use the 3 spare DIP switches for jobs that are solder bridges today:** `W72 POWER` and write-protect for both backup chips. Leave `W72 LOADER` as a solder bridge, see section 4 | The factory test plan has an open item, "`W72 POWER` bridged by the factory". A switch closes it, and first power-up needs no soldering iron. **(check)** the switch's current rating against the W72's draw, and that the M95P08's `W` pin protects what we want | Nothing |
| 3 | **An unfitted footprint for the W72's 32 MHz crystal** | The README lists "whether the W72's own security part runs without the crystal" as unchecked. If it doesn't, an empty footprint saves a whole new board | Nothing unfitted. About A$1 a board fitted |
| 4 | **Labels in the board's print:** name and revision, a blank box for a serial number, each DIP switch, each debug light | A security policy has to name the exact hardware version, and FIPS wants status lights explained. It also shows in the new pictures | Nothing |
| 5 | **Turn the SE052F's `SDA SCL GND` holes into a 5-hole row** with `3V3` and one spare expander pin | No post-quantum security chip can be bought today. When one can, it wires to this row without a new board. The four TPM candidates share one pad layout and the same two wires | Nothing |
| 6 | **A RESET button,** the same part as BOOT | FIPS wants self-tests on demand, and a restart does that. It saves unplugging during bring-up | About A$0.25 for 5, no new fee |
| 7 | **Let the expander read things too:** the DIP switch positions, and 2 or 3 pads that encode the board revision | The firmware can show the switch settings on the screen and refuse to run on the wrong board revision. These are convenience readings, not security | Nothing if the chosen expander has spare pins |
| 8 | **A 2-pin socket footprint at `CASE SWITCH`** in place of the two test pads | Makes the case switch a plug-in part for your printed case | Nothing unfitted |
| 9 | **Optional, for lab practice:** a 0 ohm link in the main chip's 3.3 V feed with two pads | Lets you measure power use during signing, which is how side-channel leaks are studied. No FIPS value at Level 1 | About A$0.05 for 5 |

**Two firmware rules that go with the debug lights:** they must never show anything derived from a key or PIN, and one light pattern should mean "error state, nothing leaves the box".

**Not worth adding now:** a second security chip, a tamper mesh, potting, or light and temperature sensors. Those are Level 3 parts. The main chip already watches its own voltage, temperature and clock on the battery side, and switching that on is firmware only.

## 4. Reaching Level 2

**Most of Level 2 is within reach without a board change.** This section is from my knowledge of the standard. The ISO text is paid, and I didn't re-read it today.

| Area | Level 2 asks for | Where we are | What to do |
| --- | --- | --- | --- |
| Login | Each role proves itself before any service | Done. Security officer and user PINs with counted attempts | Write down PIN length and the odds of a guess |
| Physical | Opaque cover that shows tampering | Bare board | Opaque printed case, with numbered seals over the screws or seam |
| Firmware check | A signature or keyed MAC, not just a checksum | Done, the loader checks a signature | Move it to ML-DSA-87 (A1) |
| Delivery | A way to tell a box was opened on its way to its owner | Nothing | Seal the bag, record the seal numbers, send them separately |

Self-tests, key handling, interfaces and documents are the same at both levels.

- **Set the main chip's undoable lock (ST's "level 1") once a board works.** Then the debug port can't read the keys even with the case open, and undoing the lock erases them.
- **Keep the W72 outside the Level 2 claim.** It has no undoable lock.
- **Extra, at no cost:** the case switch already feeds the main chip's battery-backed tamper pin. If the firmware wipes the storage key when the case opens, that is a Level 3 feature to list.

### What goes behind the seal

**Leave the DIP switch reachable through a window in the case, and seal everything else.** Level 2 protects against reading or changing keys unnoticed. A control that can only stop the box or wipe it doesn't need a seal.

| Control | Worst someone can do with it | Behind the seal? |
| --- | --- | --- |
| DIP 1 to 4, key board cut | Stop the keys working | No |
| DIP 5, ZEROISE ARM, with APPROVE | Wipe the box. FIPS lets the wipe service run without a login | No |
| APPROVE button | Nothing without a PIN | No |
| Spare DIP as `W72 POWER` or backup write-protect | Switch the W72 off, or let the firmware write backups | No |
| `W72 LOADER` | Start NXP's loader and replace the W72's firmware | **Yes. Keep it a solder bridge, not a DIP switch.** This corrects addition 2 in section 3 |
| BOOT, RESET, both debug rows | Read or reload the main chip while the locks are off | **Yes** |

Print the window only as large as the switch, so a tool can't reach past it to the board.

### Tests you can run yourselves

| Claim | Test | Needs |
| --- | --- | --- |
| Tamper evidence | Try to open a sealed case and close it again without a visible mark: heat, solvent, a blade along the seam. Photograph before and after | Case, seals, hair dryer, isopropyl alcohol |
| Opaque cover | Shine a strong torch through the case in a dark room, including through the USB, screen and DIP openings. Nothing should be readable | Case |
| Login | Try every command without a PIN, then with the wrong role. Count wrong tries to lock-out and work out the odds of a guess per minute | Emulator, today |
| Firmware check | Flip one bit in a signed image, load an older version, load one signed with another key. All must be refused, with the error light on | Emulator, partly done |
| Self-tests | Build firmware with one known answer wrong. The box must stop and refuse every command | Emulator |
| Undoable lock | On a spare board, set level 1, then try to read the flash through the debug holes and through BOOT. Undo the lock and confirm the keys are gone | Real board, debug probe |
| Case switch wipe | Make a key, open the case with USB unplugged, close it. The key must be unusable | Real board with its coin cell |
| ZEROISE | Arm DIP 5, press APPROVE, then try to use or restore a key from every copy on the board | Real board |
| Delivery | Post a sealed box to yourself and check the seal numbers against your record | One box |

Keep the photos, logs and seal records in one evidence folder. That is what an assessor asks to see.

## 5. Level 3

**Level 3 as a whole isn't reachable on this build, but six of its features are, in firmware.** It needs permanent locks and a hard, sealed-for-good covering, and you've chosen neither for a first build. From my knowledge of the standard, as in section 4.

| Level 3 asks for | Can we? | How |
| --- | --- | --- |
| Login per person, not per role | Yes, firmware | Named operators, each with their own PIN, and a log of who did what |
| PINs and key parts never cross an open wire | Mostly there | The built-in keys and screen already keep the PIN off the PC. Shares leave encrypted with ML-KEM-1024 (A4) |
| Wipe when a cover is opened | Yes, firmware | Case switch on the battery-backed tamper pin, already on the board |
| Protection from odd voltage and temperature | Partly, firmware | The main chip's own voltage, temperature and clock alarms. A lab would still test the whole box |
| Self-tests repeated while running | Yes, firmware | A timer, or every so many signatures |
| The box does its own wipe and shows that it did | Yes | The ZEROISE ARM switch with APPROVE, plus a light or screen message. This one is already asked for at Level 2 |
| Hard covering that can't be removed without damage | Not now | Potting in hard epoxy, about A$20 of resin. It ends debugging and repair, so only for a later, proven board |
| No way in through debug or loaders | Not now | Needs the permanent locks on both chips |
| Stricter build records and code-level tests | Paper | Automated build with every version tracked. Mostly done by using git |

The SE052F is itself certified at Level 3, so whatever stays inside it has that protection whatever the rest of the box claims.

### A production run with the development parts removed

**Yes on paper: nothing on rev C blocks a later Level 3 build, as long as every development part can be left off without breaking the circuit.** A real certificate would still need a test lab and its fees.

| Level 3 need | Production answer | Known now, or only on real boards? |
| --- | --- | --- |
| No debug or loader access | Burn the permanent locks on both chips. Leave BOOT, RESET, the debug lights and the DIP switch unfitted | Only on real boards. The W72's one-way lock and the main chip's level 2 have never been tried here |
| Hard covering | A metal case whose lid trips the case switch, or potting the main board. A printed case is not hard enough | Design choice, no risk to the board |
| Wipe on opening, even unplugged | Case switch and coin cell, both on rev C. The firmware must keep part of the storage key in the chip's battery-backed memory, which the tamper pin erases | Firmware, testable on the first boards |
| PIN entry | The key board on its own row of pins counts as a separate, dedicated port | Known now |
| Voltage and temperature | The main chip's alarms, then a lab's tests on the whole box | First boards for our own tests |
| Per-person login, repeated self-tests, encrypted shares | Firmware | Testable now on the emulator |

**One thing to build in now:** each DIP switch position needs a solder bridge or 0 ohm footprint beside it, so a production board without the switch still has its key board, W72 power and write-protect connected the right way.

**Open risks I can't close from here:** whether keys made in the W72 before its lock survive locking it, and how a potted or sealed box gets a new coin cell.

### Level 3 tests you can run yourselves

| Claim | Test | Needs |
| --- | --- | --- |
| Per-person login | One operator tries another's actions and PIN. The log names the right person each time | Emulator |
| PIN never on the wire | Record the USB traffic while signing and search it for the PIN and for any share | Real board, Wireshark with USB capture |
| Cover wipe | As in section 4, and repeat with USB plugged in and with a flat coin cell | Real board |
| Voltage | Feed 3.3 V from a bench supply and sweep it down and up. The box must work correctly or stop. It must never give a wrong signature | Real board with the 3.3 V link opened (addition 9), bench supply |
| Temperature | Run signing in a freezer bag in the freezer, then under a hair dryer with a thermometer. Same pass rule | Real board |
| Repeated self-tests | Corrupt a known answer in memory with the debug probe while running. The next self-test must stop the box | Real board, unlocked, debug probe |

## 6. What I didn't check

- The ISO/IEC 19790 text behind sections 4 and 5.
- The guidance PDF itself. I read NIST's change log for it and two third-party summaries of items 10.3.A and 10.2.A.
- ASD's pages today. The notes from this morning stand.
- Whether the firmware sets ST's certified random generator values, and whether an ML-DSA verifier fits in the loader.
- Board space, and any price above by quote.
