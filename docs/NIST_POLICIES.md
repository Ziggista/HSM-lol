# NIST policies for the ball board: dev, test and production

Version 0.1, 1 January 2027. For the family 6 ball box. These rules cover what the firmware can't settle by itself: real hardware, a lab, and later boards. **They are proposals. No board exists yet, so none has been used.**

What the box is and does: [security policy](SECURITY_POLICY_BALL.md). What NIST asks, row by row: `product/family-6-ball-nist.md` on `main`.

## 1. Three targets

| | Dev board | Test setup | Production board |
| --- | --- | --- | --- |
| What | The first ball boards, with debug rows, `BOOT`, `RESET`, DIP switch and debug lights | PC tests, the emulated chip and our model of the whole board | A later board without debug headers and development parts |
| Chip | Open. One is closed on purpose, to test closing | None | Closed |
| Firmware | `hsm-h7`, the bench build | All builds | `approved-release` only |
| Boot key | Test key, which anyone may have | Test key | The owner's own, never in this repository |
| Keys it may hold | Throwaway only | Throwaway only | Real ones |
| NIST claim | **None, ever** | **None** | Designed to FIPS 140-3 Level 1, and not validated until a lab says so |
| What its results prove | That the hardware and firmware work together | That the logic is right | That this very box was built and closed as described |

**A proof counts only for its target:**

1. A test on a PC or emulator never turns a row into "proven". NIST doesn't accept emulation for a module's operation.
2. A result from the dev board counts for the design. It carries over to production only if the circuit, parts and firmware source are the same, and what differs is tested again.
3. A dev board never becomes a production box. Its chip was open and its keys are known.

## 2. When the dev boards arrive

In this order. Stop at the first failure, and don't close a chip before step 9.

| # | Test | Passes when | Proof to keep |
| --- | --- | --- | --- |
| 1 | Power and the board's own self-test (`factory-test.md`) | Every light is steady | The report file |
| 2 | Loader without firmware | 1 red blink | Note |
| 3 | Loader with one changed byte | 7 red blinks | Note |
| 4 | **Random source:** settings and version read back | The box starts. Otherwise it restarts for ever with a dark screen, and leaves `0x57440003` | The registers, read with a probe |
| 5 | The chip's AES block against FIPS 197 | The key store opens | Status answer |
| 6 | NIST's ML-DSA and ML-KEM vectors on this processor | All pass | Log, as `evidence/acvp-cortex-m33.txt` |
| 7 | The emulator's tests, over real USB | All pass | Log |
| 8 | A signature of each kind (ML-DSA-87, P-384, P-521, RSA) checked by another program | OpenSSL accepts all | Files and log |
| 9 | One chip through every lock, with its password tried first | It starts, and the debug port is shut | Option bytes before and after |
| 10 | On the closed chip: case switch, half-closed chip, wipe with switch 8 off and on, power cuts while writing | As the model did | Log and photos |
| 11 | Memory, USB and clocks when cold, warm and at both supply limits | No errors | Log |

- **Each proof names** the board's serial number, chip revision, commit, build command, date and who did it. It goes to `docs/evidence/`.
- **Step 4 can stop the first board.** The check is strict, and no real chip has tried it. If a register reads back differently from ST's papers, the papers and the chip are compared first. The check isn't simply removed.
- **The bus** runs at 200 MHz, and ST's entropy certificate was tested at 300 MHz. Ask ST in writing, and keep the answer with the evidence.
- A test that fails is fixed at its cause, and its log is kept too.

## 3. Production boards

**The board**

| # | Rule | Checked by |
| --- | --- | --- |
| P1 | No debug rows for either processor, and no `LOADER` pads for the W72. Their wires end under the chips or aren't drawn | The factory files, and a meter on the first board |
| P2 | `BOOT` is tied so that the chip always starts its own flash. `BOOT`, `RESET` and lights 0 to 7 aren't fitted | The same |
| P3 | Switches for the keys become fixed links. **Wipe (5) and backup lock (8) stay** reachable, or get parts of their own | The same |
| P4 | No test points on the wires of the SE052F, the memories or the processor's reset | The same |
| P5 | The W72 isn't fitted unless the firmware uses it, tests it and can wipe it. `approved-release` doesn't use it; the other builds do | Parts list |
| P6 | Any other change from the dev board needs its tests of section 2 again | Change record |

Without debug rows, the first firmware goes in over `SERIAL USB`, through ST's loader in the open chip. **So P2 needs one hidden way to start ST's loader once in the factory:** a bare pad under the case is enough. After closing, it leads nowhere.

**The box**

| # | Rule |
| --- | --- |
| P7 | An opaque case with numbered seals. It isn't needed for Level 1, but it shows an opening |
| P8 | Only the `approved-release` build, from a commit with a tag, built twice with the same result |
| P9 | The loader holds the owner's two public keys and no test key |
| P10 | Order: test, load, **close the chip**, set up the SE052F, set PINs, make keys. Keys made before closing are lost |
| P11 | Closed with ST's "Closed" state, which its password can undo. No permanent fuse is burned |
| P12 | The chip's unlock password is tried on that chip before closing, and kept by the owner on paper, apart from the box |
| P13 | The box is refused at hand-over unless it reports: closed, self-tests passed, approved mode, a good firmware signature |

**P11 is a compromise:** whoever has the password can unlock the chip. By ST's papers that erases its flash and changes its hidden key, so stored keys stay shut. Section 2, step 9 has to prove it for this board. Before an owner unlocks a box, wipe it and release the SE052F first, or that chip is lost.

## 4. Each box: from set-up to the end

| When | Rule |
| --- | --- |
| Hand-over | One sheet per box: serial number, board and chip revision, firmware commit and checksum, seal numbers, date. No PIN, password or key on it |
| PINs | The owner types both on the box. At least 8 characters for the officer and 6 for the user. Nobody else sees them |
| Backup | The backup key is split at set-up, and a restore is tried before the first real key is used |
| Seal broken, or the box was out of sight | Treat its keys as known: wipe, replace certificates |
| Repair | Wipe before the box leaves its owner. An SE052F can't move to another board |
| End | Wipe until the screen says `ALL KEYS WIPED`, then destroy the SE052F and the three memories |

## 5. Firmware releases

1. **Every release passes:** PC tests for each build, emulator and model tests, one dev board, and the weakness check below.
2. **All builds use the same library versions.** On 1 January 2027 the PC tests ran one version of the elliptic curve library and the ball board another, and the board's P-521 signatures were wrong. So each signature kind is also checked by another program on the built firmware, not only on the PC.
3. A change to the loader, self-tests, random source, key store or login is read by a second person.
4. A weakness that exposes keys raises the lowest accepted version, so the old firmware can't come back.
5. Release notes say what changed for security, in plain words.

### Known weaknesses

NIST asks for a list of all known weaknesses in the parts, each with an answer. `cargo audit` reads every library list in CI, which is started by hand. **Run it before each release and once a month,** and look at ST's and NXP's notices at the same time. An entry with no answer stops the release.

| Found | Part | Weakness | Answer |
| --- | --- | --- | --- |
| 2027-01-01 | `rsa` 0.9.10 | RUSTSEC-2023-0071: timing can leak an RSA key | **Open.** Each operation has a random factor and a check, and needs a press. 0.10.0 fixes it, and needs changes in our code and a speed test on a board. Until then use ML-DSA or P-384 for important keys |
| 2027-01-01 | `p521` 0.14.0, `ecdsa` 0.17.0 | RUSTSEC-2026-0662: signing hashes of 66 bytes or more can expose a P-521 key | Updated to 0.14.1 and 0.17.1. Keys that signed SHA-512 hashes are safe, by the library's own notice |
| 2027-01-01 | `curve25519-dalek` 4.1.3, `snow` 0.10.0 | Newer versions are out | Updated. The approved release contains no code of either |
| 2027-01-01 | `heapless` 0.8.0 | Nine reports of unsafe code | Only the SD card library uses it, and the ball board has no card |
| 2027-01-01 | STM32H7S3 | ST's errata ES0596: freeze with block encryption of outside memory | That encryption stays off |

## 6. Going to a lab

Certificates cost money and months. **Nothing here needs one for a home lab.** The steps, if someone asks for it:

1. Production boards exist and section 2 is complete.
2. Ask one accredited lab three questions before paying for tests: HKDF for stored keys, updates that keep the keys, and the 200 MHz bus.
3. Algorithm certificates (CAVP) for everything in the security policy, on the real processor.
4. Compare our set-up of the SE052F with NXP's own security policy for certificate 5139.
5. Module testing (CMVP), with the board, source, security policy and evidence frozen at one commit.

**Words we may use until then:** "designed to follow FIPS 140-3 Level 1, self-assessed, not validated". Never "FIPS certified", "FIPS compliant" or "FIPS validated", also not because the SE052F has a certificate.

**Validity:** a changed part, board or firmware ends the claim for that box until its rows are checked again. Algorithm end dates are looked up on NIST's transitions page each January.
