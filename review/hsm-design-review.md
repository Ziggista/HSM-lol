# DIY post-quantum HSM: independent design review

As of 30 December 2026. I read the design report, the board plan and factory files, the firmware patch (everything except the bundled mldsa-native library), the certificate tool, and upstream pico2hsm at the commit the patch builds on. I ran nothing on hardware and did not re-run the tests. Items marked **(check)** are things I noticed but did not confirm.

## Verdict

**The design is sound for a lab device and the new code is careful. It is not ready for a 20 or 50 run, and the reasons are mostly process, not cryptography.**

- The firmware has never run on a real chip, and the board has never been built. Both must happen on a handful of units before any larger order.
- The biggest security question for boards given to friends is not in the files: **who holds the firmware signing key**. Whoever does can unlock every board they get their hands on.
- The three-copy storage plan protects against memory wear. It does not protect against losing the board, and done carelessly it weakens PIN protection. Details in section 3.
- A real certification is out of reach for a hobby project, but a credible self-assessment against FIPS 140-3 Level 1 is achievable. Section 5 lists what's missing.

## 1. What is good

| Area | Finding |
| --- | --- |
| ML-DSA signing | Uses a maintained library, fresh randomness for each signature, and checks every signature before releasing it. The private key is rebuilt from a 32-byte seed and wiped after use. |
| Key splitting | The share arithmetic is constant-time and correct as far as I can read it. Shares carry a set ID and a check value, so mixed-up or damaged shares are refused. |
| Split ceremony | The backup key only takes effect after the last share is handed out, and an existing backup key is never replaced. |
| Upstream base | pico2hsm is more mature than the report suggests: it has an October 2026 audit with tracked fixes, a provisioning tool tested on real boards, PIN attempts written to flash before comparison, and a random number generator that resets the chip rather than return weak output. |
| Process | "Test on a A$9 board before ordering custom boards" is the right order. |

## 2. Security findings

Ordered by how much they matter for boards handed to other people.

### High

**S1. The firmware signing key is a master key for every board.** Upstream's provisioning guide says it plainly: once debug is off, the signing key "is the whole security of the device". If you provision 20 boards with your key and give them away, you (or anyone who steals your key) can load firmware that reads any of those boards' keys, given the board in hand. Decide before the run:

| Option | Trade-off |
| --- | --- |
| You provision all boards with your key | Simple. Friends must trust you and your key storage. State this in writing. |
| Each friend provisions their own board | No shared master key. Each friend needs the build tools and can brick a board with one wrong fuse. |
| Give boards unprovisioned, bench firmware | No brick risk, but no protection if a board is stolen. Honest for a pure learning device. |

**S2. An unprovisioned board protects nothing against theft.** The bench images encrypt keys with a published key, and the non-bench images refuse to store keys until fuses are burned. There is no middle state. Every board that holds a key worth anything has to go through the irreversible provisioning steps, so the run needs a tested, scripted provisioning procedure and a per-board record sheet.

**S3. No rollback protection (upstream issue S-15, on hold).** Someone who can rewrite the flash can restore an old image and get the PIN attempts back. On the RP2354A the flash is inside the chip, which removes the easy "clip onto the flash chip" attack. That is a real advantage of this board over a Pico 2. **Adding external memory chips puts that attack back unless they are handled as in section 3.**

**S4. All key shares pass through one PC in one session.** The README says so. It means the 2-of-3 split protects the shares at rest but not the ceremony. For friends, a share encrypted on the device to each holder's password or public key would fix this. For a lab, an offline PC is acceptable.

### Medium

**S5. No "press to approve" button.** Upstream has none because on its boards the only button shares a pin with the flash. Malware on the PC can sign anything while the board is plugged in and the PIN is entered. The custom board is the chance to fix this: add a button on a spare GPIO and have the firmware require a press per signature. This needs both a board change and firmware work.

**S6. The device signs blind for long messages.** Above about 4,000 bytes the PC sends only a hash. A certificate with an ML-DSA-65 key is about 2.2 KB before extensions, so normal certificates fit, but a certificate with many names or a long CRL would be signed blind. The firmware does let a key be restricted to full-message signing only. Recommend making that the default for CA keys.

**S7. No power-up self-tests.** Upstream's known-answer tests run on the PC at build time, not on the device at start-up, and the patch follows the same pattern for ML-DSA. There is also no consistency check after ML-DSA key generation. Cheap to add, and an assessor would ask for it. (An earlier version of this review said upstream already had device self-tests for its older algorithms. It doesn't.)

**S8. The shipped images are unsigned and were packaged by a home-made script.** Fine for the bench. For a run, build with the real `picotool`, sign, and publish checksums plus the exact source commit so a friend can rebuild and compare. The images folder also has only the development flash layout; the patch contains a production layout (`pt_2m_prod.json`) that isn't shipped.

**S9. The 2 MB layout has one firmware slot.** The 16 MB boards have two, so a failed update falls back. On this board a bad update on a locked device means recovery through the boot button only. Acceptable, but test the update path on a locked board before giving any away.

### Low

- **S10.** Share files are verified by a 4-byte check that only catches accidents. Nothing confirms that the three files written to disk actually recombine. Add a `verify` command that recombines on the offline PC and compares the check value before the ceremony is declared done.
- **S11.** The certificate tool can't issue an intermediate CA, a CRL, or a certificate with alternative names (it ignores extensions in the request). That limits it for PKI practice more than for security.
- **S12.** The USB ID is pid.codes' shared test ID. Apply for your own before handing boards out.
- **S13.** Side-channel leakage of ML-DSA on this chip is untested, as the report says. It stays a lab device for that reason alone.

## 3. Key backup and storage

**The distinction that matters: copies on the board are not a backup.** Each board encrypts its storage with a secret burned into that chip, and by design nobody has a copy. Three memory chips on one board all die together if the main chip dies, is lost, or takes a static shock. The backup is the wrapped key file plus the shares, kept off the board.

Findings for the three-copy redesign:

| # | Finding | Recommendation |
| --- | --- | --- |
| B1 | External memory chips can be read and rewritten with a clip. If the firmware "repairs" by majority vote, an attacker rewrites the two external chips with an old image and outvotes the internal copy. That rolls back PIN attempts or brings back deleted keys. | Keep the internal flash as the authority. Upstream already has this model for SD-card boards: an "anchor" record on internal flash that external storage must match. External copies should only ever repair a record whose authentication fails, and only with a copy that matches the anchor. |
| B2 | PIN attempt counters and the anchor must never be restored from an external copy. | Keep them on internal flash only. |
| B3 | Deleting a key must delete it from all three copies, or "delete" becomes "recoverable". | Delete in all copies before reporting success; treat a failed delete as an error. |
| B4 | Upstream removed its own unused mirroring code and flagged it as unsafe on read errors (audit items ST-6 and "Hybrid"). | Don't revive that code. Build on the current Storage V2 journal. |
| B5 | Long-term retention is a property of the part chosen. FRAM and MRAM hold data for decades and don't wear out in this use; ordinary flash is typically rated around 20 years. | Whatever is chosen, add a periodic "scrub" that re-reads and re-verifies every record, and a status command that reports the health of each copy. |
| B6 | The off-board backup has no error correction. One flipped bit in a share file makes it useless. | Store each share and the wrapped key in at least two media. Paper with a QR code and a printed hex copy is a good second medium. |
| B7 | More chips mean more pins. The firmware already uses GPIO18 for something else than the board's LED. | Fix the pin map for LED, button and memory chips in one pass, in both board and firmware. |

**Ceremony gaps.** There is no written procedure for the things that go wrong: a lost share, a dead board, a forgotten SO-PIN, a friend's board that needs re-keying. Write a one-page runbook and rehearse restore on a second board before trusting any key to it. With 2-of-3, also decide what happens when one share-holder is unreachable for good: re-split while two are still available.

## 4. Readiness for a run of 20 or 50

**Not ready. Three gates first.**

| Gate | What | Why |
| --- | --- | --- |
| 1 | Firmware on 2 ready-made boards | Already the plan. Signing speed, real USB behaviour and the real random number generator have never been exercised. |
| 2 | 5 custom boards, built, provisioned, locked | The base design (v1.1) has no evidence of ever being built, and this version adds changes. Lock at least one board fully, update it, and restore a backup onto it. |
| 3 | Revised board, 5 more | The storage chips, a button and USB protection are a new board. It needs its own prototype round. |

Only then order 20 or 50.

**Board findings for a run**

| # | Finding | Recommendation |
| --- | --- | --- |
| R1 | Hand-soldering 20 to 50 USB-C sockets is the main yield risk and hours of work. | At this quantity the roughly US$40 fee for factory fitting is US$1 to US$2 a board. Have the factory fit it. |
| R2 | No surge protection on USB. Boards carried in pockets and given to friends will see static. | Add a USB protection diode array and a small fuse on the 5 V line. |
| R3 | The README says the USB shell isn't grounded; the schematic appears to show it tied to ground. **(check)** | Resolve which is true and document it. |
| R4 | The LED runs from 5 V but its data lines come from a 3.3 V chip. That is outside the LED's rated input level and works only by luck on some units. **(check)** | Power the LED from 3.3 V, or use a plain LED. |
| R5 | The inductor's footprint is named for a different size than the part. **(check)** Its direction matters and it has been out of stock. | Confirm the footprint against the part's drawing; buy the inductors for the whole run up front. |
| R6 | The debug header gives full access until the debug fuse is burned. | Leave it unfitted on boards given away, and burn the fuse. |
| R7 | No case, no mounting holes. A bare board invites damage and makes tampering invisible. | A printed shell at minimum. Clear epoxy or heat-shrink over the chip also gives basic tamper evidence. |
| R8 | Chip revision A4 is requested by a note to the factory. | Verify on every board with `picotool` before provisioning; reject earlier revisions. |

**Process for a run**

- A provisioning station: one script, one record per board (serial, chip revision, key fingerprints, firmware hash, date), and a test that signs and verifies before the board is bagged.
- Budget for losses: order 10% to 15% more than you need, and expect to brick one or two learning the fuse steps.
- A one-page honest note for recipients: what it protects against, what it doesn't, that it is unaudited, and who holds the signing key.
- Giving boards away is not selling them, but the report's note on Australian supply rules is worth a proper check before a 50 run.

## 5. Passing an assessment on paper

I've assumed "assessment" means the standard one for HSMs, **FIPS 140-3** (the same tests as ISO/IEC 19790). If you meant something else, such as Common Criteria or a CA audit, the gap list changes.

**Realistic target: a self-assessed Level 1, with some Level 2 and 3 features.** A real certificate needs an accredited lab, tested algorithm certificates and typically a six-figure budget, so "on paper" here means a document set an assessor would recognise, with honest gaps. Level 3 is what commercial HSMs hold (Thales, Entrust, and the Marvell LiquidSecurity cards behind cloud HSM services); this hardware can't reach it.

| # | Area | Today | Gap to close on paper |
| --- | --- | --- | --- |
| 1 | Module definition | Not written | Define the boundary (the whole board), an "approved mode", and which algorithms are in it. ML-DSA, AES, SHA-2 and the NIST curves qualify. secp256k1, X25519 and the split scheme go on the "not approved" list. |
| 2 | Interfaces | USB only; documented by command | Write the table of data, control and status paths. Level 3 needs shares and PINs to cross a protected channel, which they don't. |
| 3 | Roles and login | SO and user roles, counted attempts | Fine for Level 2 (role-based). Document PIN strength. Level 3 wants per-person identity. |
| 4 | Firmware integrity | Chip secure boot | **Gap.** The chip's secure boot uses secp256k1, which isn't on NIST's general-purpose list. Add a firmware self-check at start-up with an approved algorithm. |
| 5 | Operating environment | Fixed firmware | Nothing to do. |
| 6 | Physical | Bare board | Level 1 passes as is. Level 2 needs an opaque covering with tamper evidence. Level 3 needs hard potting and voltage and temperature protections. |
| 7 | Side channels | Untested | At Levels 1 and 2 this is documentation of what was and wasn't done. |
| 8 | Key management | Encrypted store, wipe on initialise | **Gaps.** The random number generator's conditioning isn't a NIST-approved design, and the chip's noise source has no published validation that I know of **(not checked)**. Old encrypted records aren't erased when replaced (upstream S-15), which fails "zeroisation". Shares leave in plain form. |
| 9 | Self-tests | Build-time tests only | Add start-up known-answer tests for every approved algorithm, a key-generation consistency check (S7), and an error state that blocks all output. |
| 10 | Life-cycle | Good tests, no formal documents | Write the security policy, a state diagram, the key table, the build and delivery procedure, and user guidance. This is most of the paper. |
| 11 | Other attacks | Sign-then-verify, glitch detector | Claim them and describe them. |

**Order I'd do it in**

1. Write the security policy (areas 1, 2, 3, 10). It forces every open decision, including S1.
2. Close the cheap code gaps: self-tests (S7), firmware self-check (area 4), a standard random generator construction (area 8).
3. Close the storage gaps with the redesign: erase-on-replace and the anchor rule (B1 to B3).
4. Add the button and covering to the next board (S5, R7).
5. Keep a test-evidence folder: the 175 NIST test cases already run are exactly the kind of evidence an assessor asks for.

## 6. Approved fixes for each gap

"Approved" here means on NIST's list of approved security functions for FIPS 140-3 ([SP 800-140C](https://csrc.nist.gov/projects/cryptographic-module-validation-program/sp-800-140-series-supplemental-information/sp800-140c)). Using an approved algorithm is necessary but not sufficient: a real validation also needs each implementation tested by an accredited lab. None of the open-source code here has that, so these fixes get you to "approved design, self-tested", which is the honest paper claim.

### Software fixes (no board change)

| # | Gap | Approved fix | Already in the code base? | Effort |
| --- | --- | --- | --- | --- |
| F1 | Firmware check uses secp256k1 | Keep the chip's secure boot as an extra layer, but don't claim it. Add a start-up check in the firmware that verifies a signature over its own image with **ML-DSA-65** (FIPS 204) or **ECDSA P-256** (FIPS 186-5). A signature meets the wording for every level. | Yes: both verifiers are already linked in | Small |
| F2 | Random generator is ChaCha20-based | Replace it with **HMAC_DRBG with SHA-256** ([SP 800-90A](https://csrc.nist.gov/projects/cryptographic-module-validation-program/sp-800-140-series-supplemental-information/sp800-140c)). Keep the reset-on-failure behaviour. | The `hmac` and `sha2` libraries are already used | Small |
| F3 | Noise source has no validation | I found no SP 800-90B certificate for the RP2350's generator. On paper: add the two health tests SP 800-90B requires (repetition count and adaptive proportion) on the raw output, collect a million raw samples from a real board, and run NIST's free entropy assessment tool on them. Keep the report as evidence. | No | Medium, needs a real board |
| F4 | No start-up self-tests | Add a known-answer test for each approved algorithm before its first use: ML-DSA-65 key generation, sign and verify (the NIST vectors are already in the patch), SHA-256, HMAC, AES-GCM, ECDSA, RSA and the new random generator. Add a sign-and-verify check after every ML-DSA key generation. On any failure, enter an error state that refuses all commands. | Test vectors yes, device-side tests no | Small to medium |
| F5 | Backup files use AES-CBC plus CMAC with keys made by a plain hash | This pairing is currently allowed, but NIST opened a review of such pairings in [May 2026](https://csrc.nist.gov/news/2026/techniques-for-key-wrapping). ML-DSA backups already need this project's own tool, so nothing is lost by changing: wrap with **AES-256 key wrap with padding** (SP 800-38F) or **AES-256-GCM**, and derive the wrapping keys with **HKDF** (SP 800-56C). | AES-GCM and HKDF yes; key wrap is one small library | Small |
| F6 | Shares leave the board in plain form | Secret sharing is not on the approved list, but "split knowledge" is a recognised procedure. Make it pass by encrypting each share on the board before it leaves. Two approved ways: a per-holder password through **PBKDF2** (SP 800-132) into AES key wrap, or a per-holder public key using **ML-KEM-768** (FIPS 203) or **P-256 key agreement** (SP 800-56A). The public-key route also fixes finding S4, since the ceremony PC never sees a usable share. | PBKDF2 and P-256 yes; ML-KEM no | Medium |
| F7 | Old records not erased | Overwrite or erase a record's old version as part of every replace and delete, in every copy. With FRAM or MRAM this is a plain overwrite, which is an argument for those parts in the storage redesign. | No (upstream S-15) | Part of the storage redesign |
| F8 | Non-approved algorithms are reachable | Build an "approved mode" image that leaves them out. Most are already build options: drop the Curve25519 OpenPGP feature (X25519), the PIV applet's triple-DES management key, and the device-to-device exchange that uses ChaCha20. Refuse secp256k1 user keys and SHA-1 signatures. Ed25519, RSA, the NIST curves and ML-DSA stay. | Mostly build flags | Small |
| F9 | PIN only gates access | PBKDF2 with a 16-byte salt is already approved. Optional strengthening: mix a PIN-derived key into the storage key, so the PIN is needed to decrypt and not only to pass a check. | PBKDF2 yes | Medium |
| F10 | No evidence of algorithm testing | Run the complete official NIST test-vector sets on the device build and keep the logs. mldsa-native [ships a client for this](https://github.com/pq-code-package/mldsa-native) and is tested against all of them upstream. It has no NIST algorithm certificate of its own that I could find. | Partly: 175 cases run so far | Small |

F1, F2, F4, F5, F8 and F10 are all small and use code that is already there. I'd do those first.

### Hardware fix: add a certified secure element

The one approved component that would change the picture is the **NXP EdgeLock SE052F**, a small chip that sits beside the main chip.

| | |
| --- | --- |
| Certification | [FIPS 140-3 Level 3, certificate 5139](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5139), validated January 2026, with Level 4 physical security claimed by [NXP](https://www.nxp.com/products/SE052F) |
| What it does | AES including key wrap, ECDSA on NIST curves, RSA, HMAC, HKDF, PBKDF, a validated random generator |
| What it doesn't do | **No ML-DSA or any post-quantum algorithm** |
| Fit | 4 × 4 mm, 20 pins, two-wire connection. Listed at [DigiKey](https://azcus.digikey.com/en/products/detail/nxp-usa-inc/SE052F2HN2-Z019HJ/24374710). I did not get a price or check JLCPCB stock. |

What it would fix:

- **F2 and F3 together.** Seed the board's random generator from a validated source. FIPS guidance explicitly allows a module to take entropy from a validated embedded module.
- **The storage key.** Today the storage secret sits in the main chip's fuses, which a laser attack has read. Held in the secure element, it gets real tamper resistance.
- **Rollback (S3).** PIN attempt counters kept inside the secure element can't be rolled back by rewriting memory chips. **(check)** I haven't confirmed the exact counter features in its documentation.

What it wouldn't fix: the ML-DSA seed still has to be unwrapped into the main chip to sign, so the main chip remains the weak point during use. It is also real firmware work, using NXP's own library, and a board change.

**My recommendation:** do the small software fixes now, since they are cheap and independent of every other decision. Put the secure element on the revised board only if the paper assessment or theft resistance matters enough to justify a second firmware project. It belongs in the same board revision as the memory chips and the button.

### What no fix reaches

- **Algorithm and module certificates.** These need an accredited lab and a budget. A commercial validated library (wolfCrypt holds FIPS 140-3 certificates, and wolfSSL reports [NIST testing of its ML-DSA](https://www.wolfssl.com/?p=47960)) is the buy option, at commercial licence cost.
- **Level 3 as a whole.** Identity-based login, a protected channel for PINs, and environmental protections are beyond this hardware.

## 7. Who already has an approved implementation, and can we use their chips?

**Short answer: the certified post-quantum HSMs are all data-centre machines on parts you can't buy. The chips you can buy and are certified don't do ML-DSA yet. One chip that does both is close but sold through sales contact only.**

### Certified HSMs that include ML-DSA

One December 2026 survey of NIST's list counted [six hardware modules with ML-DSA](https://unmitigatedrisk.com/2026/12/when-can-regulated-systems-move-to-post-quantum-cryptography/), all at Level 3, the first dated May 2026. I took the table from that survey and opened only the Marvell certificate page's search listing myself, so treat the other numbers as second-hand.

| Vendor | Module | Certificate | Validated |
| --- | --- | --- | --- |
| Kryptus | ASI-HSM AHX5 kNET | 5282 | May 2026 |
| Thales | Luna T7 | 5450 | July 2026 |
| Crypto4A | QASM | [5497](https://quantakrypto.com/news/2026-08-28/crypto4a-hsm-fips-140-3-level-3-validation) | August 2026 |
| Sansec | Sansec HSM | 5503 | August 2026 |
| Beijing JN TASS | TASS Crypto Engine | 5567 | November 2026 |
| **Marvell** | LiquidSecurity 2 (LS2) | [5588](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5588) | November 2026 |

If "any Marvell implementation" meant this one: it is a server card built on Marvell's own data-centre processor, sold to cloud providers. Neither the card nor the processor is a hobby part. **What it does give you for free is its [security policy](https://csrc.nist.gov/CSRC/media/projects/cryptographic-module-validation-program/documents/security-policies/140sp5588.pdf)**, a public document that shows exactly how a validated module describes ML-DSA keys, roles, self-tests and zeroisation. It is the best template for step 1 of section 5.

### Certified chips and tokens you could put on a board or buy

| Part | Certification | ML-DSA | Can you design it in? |
| --- | --- | --- | --- |
| NXP SE052F | [Level 3, cert 5139](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5139) | No | Yes. Distributor part, two-wire connection. See section 6. |
| Microchip TA101 | [Level 2 overall, Level 3 physical, cert 5371](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5371), July 2026 | No | Likely yes; Microchip parts are usually sold openly. Not checked for stock or price. Aimed at automotive, and includes Ed25519, which the SE052F's listing does not. |
| YubiHSM 2 FIPS | [Level 3, cert 5302](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5302), June 2026 | No | No. A finished product; the chip isn't named on the certificate. |
| YubiKey 5 FIPS | [Level 2 overall, Level 3 physical, cert 5291](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5291), May 2026 | No | No. Its secure chip family is sold under agreement only, as far as I know. |

### Post-quantum chips, not yet certified

| Part | Status | Can you get it? |
| --- | --- | --- |
| SEALSQ QS7001 | ML-DSA and ML-KEM on the chip. [Finished its Common Criteria EAL5+ lab evaluation in October 2026](https://www.globenewswire.com/news-release/2026/10/27/3388991/0/en/index.html); certificate targeted for 2027. Its noise source has a NIST entropy certificate (E333). No FIPS 140-3 plan stated for this part. | Through sales contact. No public price. |
| SEALSQ QVault TPM 185 | ML-DSA-87 and ML-KEM-1024. [FIPS 140-3 submission was targeted for September 2026](https://www.sealsq.com/investors/news-releases/sealsq-announces-comprehensive-2026-certification-roadmap-for-qs7001-secure-element-and-qvault-tpm-product-lines). I didn't confirm it happened. | Samples were targeted for late 2026. |

### What this means for the design

1. **No one sells a certified, buyable chip that signs with ML-DSA today.** So "use the same chip as a certified product" isn't available for the post-quantum part. Every certified ML-DSA module does it on large proprietary hardware.
2. **The closest honest architecture is the one in section 6:** a certified secure element (SE052F or TA101) for randomness, the storage key and PIN counters, with ML-DSA in the main chip using approved algorithms and self-tests. You can then say the classical root of trust is a validated module and the post-quantum part is approved-by-design but unvalidated.
3. **The QS7001 is the part to watch.** It would put the ML-DSA key inside a tamper-resistant chip, which nothing else here does. It's worth one email to SEALSQ to ask about samples for a small open-hardware run.
4. **Copy the paperwork, not the silicon.** The Marvell and Crypto4A security policies are public and are the fastest way to see what "passing" looks like for ML-DSA.

## What I did not review

The bundled mldsa-native library line by line, the KiCad board layout itself, JLCPCB's stock and pricing, and anything about the storage redesign beyond the description I was given, since it isn't in the files yet.
