# "Large" HSM: specification

Version 0.5, 31 December 2026, for board version 5 rev C, code name "Large". **No box has been built, and no firmware has run on a real chip.**

This is what the finished box must do. The [product specification](product-spec.md) covers versions 3 and 4 and the rules shared by all boards, such as signing keys and gates before boards go to friends. Pins, prices and factory files stay in the [rev C README](../hsm-board-v5c/README.md).

**Board family 6, ball version, has its own [specification](family-6-ball-spec.md),** which builds on this one.

**How to read the tables**

- **Asked:** Ziggista asked for it. **Proposed:** added while writing this page, open to change.
- **Built** means it passes on a PC or an emulator. Nothing is proven on hardware.

## The box

| # | Requirement | From | State |
| --- | --- | --- | --- |
| B1 | One STM32U5A5 main chip, one SE052F secure chip and one W72 soldered on the main board | Asked | Drawn |
| B2 | A separate key board with 20 keys (`0` to `9`, `A` to `F`, `UP`, `DOWN`, `ENTER`, `BACK`) and an `OK` key that does the same as `APPROVE` | Asked | Drawn |
| B3 | A small screen on which 0 and O look clearly different | Asked | Drawn. Four lines of 16 characters |
| B4 | A USB-C port for the smart card, at 480 Mbit/s, and a second USB-C port for serial | Asked | Drawn |
| B5 | 64 MB of storage, plus two backup chips | Asked | Drawn |
| B6 | A clock with a coin cell | Asked | Drawn |
| B7 | A light beside both approve buttons, on only while a press would count | Asked | Drawn |
| B8 | An 8-way DIP switch that can cut the key board off, arm the wipe, power the W72 and lock the backups | Asked | Drawn |
| B9 | Permanent chip locks stay unset on the first build | Asked | Accepted compromise: someone holding the box could load other firmware |

## Firmware

| # | Requirement | From | State |
| --- | --- | --- | --- |
| F1 | ML-DSA-87 and ML-KEM-1024 as the defaults. Algorithms NIST lists as deprecated are off | Asked | Built |
| F2 | Every use of a private key needs a press of `APPROVE` or `OK`, unless the security officer turns that off for one key | Existing rule | Built |
| F3 | The screen names what is waiting for a press | Existing rule | Built: operation, key number and algorithm. It doesn't show what is inside the data being signed |
| F4 | Wiping keys takes a switch and a 10 second hold | Asked | Built, except for the W72 |
| F5 | **PINs are typed on the box, never on the PC** | Asked | **Built** ([PR 22](https://github.com/ziggista/hsm-lol/pull/22)), tested on a PC and an emulator only. [Details below](#pin-entry-on-the-box) |
| F6 | Fast signing through PKCS#11 | Asked | Driver built. Speed not measured |
| F7 | Simple command line with two-letter commands over the serial port, also for issuing-CA certificate import and export | Asked | Not built. [Which commands are missing](large-commands.md) |
| F8 | Keys kept on the 64 MB flash as well as the backups, split into blocks that can repair themselves | Asked | Not built |
| F9 | The most important CA key can live inside the SE052F | Asked | Not built. That chip does classical keys only |
| F10 | Signing with the W72 | Asked | Separate firmware exists, for ML-DSA-65 only. The main chip can't talk to it yet. [How it keeps keys](#keys-in-the-w72) |
| F11 | Set and read the clock | Asked | Not built |
| F12 | Features can be chosen as modules in the web picker | Asked | Built for versions 3 and 5, not yet for "Large" |

## PIN entry on the box

**Why:** a PIN typed on the PC can be read by a hacked PC, or by [a bad device on the same USB hub](../usb-multi-signing/README.md#security). A PIN typed on the box never crosses USB.

The key board and its wiring were already right for this. The firmware and PC software are in [PR 22](https://github.com/ziggista/hsm-lol/pull/22). **It has not run on a real box, and the emulator doesn't include USB itself.**

### What the person sees

1. A program on the PC asks for a login. It doesn't show a PIN box.
2. The screen says which PIN is wanted and how many tries are left:

   ```text
   ENTER USER PIN
   ******
   3 tries left
   ENT=ok BACK=del
   ```

3. The person types the PIN on the keys and presses `ENTER`.
4. The screen says `PIN OK` or `WRONG PIN`, and the PC is told only which it was.
5. Signing then asks for `APPROVE` as it does today. The PIN doesn't replace the press.

### Rules

All of these were proposed here, and are what was built.

| # | Rule |
| --- | --- |
| P1 | The keys type `0` to `9` and `A` to `F`. `BACK` deletes one character, and on an empty line it cancels. `ENTER` finishes. `UP` and `DOWN` do nothing |
| P2 | A user PIN has 6 to 16 characters and is checked as typed. The security officer's PIN is exactly 16 characters, which the box turns into 8 bytes. Both match today's stored form, so a PIN set from the PC still works if it uses only these keys |
| P3 | The screen shows one star for each character. No character is ever shown, logged, sent to the PC or put on the debug lights |
| P4 | A character counts when its key goes down alone and all keys were up before it. Two or more keys together count as nothing |
| P5 | Entry ends without using up a try on cancel, after 60 seconds without a key, if USB disconnects, or if the wipe switch is turned on |
| P6 | A try is used up before the PIN is checked, as today, so pulling the plug never gives a free guess |
| P7 | The typed PIN is erased from memory as soon as it has been checked |
| P8 | Setting or changing a PIN asks for the new one twice, on the box. This includes first set-up. If the two don't match, nothing goes to the secure chip, because each stored PIN uses up some of its memory for good |
| P9 | It covers every login the firmware has: the HSM's user PIN and security officer's PIN, and the PIV and OpenPGP PINs when those modules are fitted |
| P10 | **Keypad-only is the default for a box with a key board.** A PIN sent over USB is refused and uses up no try. That covers login, PIN change, first set-up and PIN reset. The one-time session PIN, which the firmware can hand to the PC, is off too |
| P11 | A box can be set to take PINs from the PC instead, for one without a key board or one that serves OpenBao. That is chosen at first set-up. Changing it later needs the security officer's PIN and a press of `APPROVE`, and the screen says so |
| P12 | The `APPROVE` lights stay off while a PIN is being typed, and `APPROVE` does nothing |
| P13 | If the secure chip doesn't answer, the screen says `CHIP NO ANSWER`, never `WRONG PIN`. The box's own count of tries stays as it was |
| P14 | The HSM's own PINs have no PUK (PIV has its own). A forgotten or blocked user PIN is replaced on the box, after the security officer's PIN |

**If DIP switches 1 to 3 are off, no PIN can be typed.** The box can't tell this apart from nobody typing, so the screen says `Check DIP 1-3` when entry times out with no key pressed.

### Commands

The full description is in the firmware's `docs/SC_HSM_APDU_REFERENCE.md`.

| Command | What it does |
| --- | --- |
| `80 5C 00 00` | Runs a PIN command, with its PINs typed on the box |
| `80 5C 01 00` | Says where PINs may come from |
| `80 5C 02 nn` | Changes that: `00` for the keys only, `01` for the PC too. It needs a press, and the security officer's PIN once there is one |
| `80 54 6C 00` | Gives the box's USB serial number, without a PIN |

| Answer | Meaning |
| --- | --- |
| `6400` | The secure chip didn't answer |
| `6401` | Cancelled on the box |
| `6402` | The two new PINs differ. Nothing was changed |
| `6408` | No key for 60 seconds |
| `6985` | A PIN came over USB while only the keys are allowed, or the wipe switch was turned on |

**After changing where PINs come from, unplug the box once.** The PC sees the change only then.

### On the PC

| Part | State |
| --- | --- |
| USB reader description | Built. It says the box has its own PIN pad, and handles the standard "ask for the PIN on the reader" command |
| Our PKCS#11 driver | Built. It logs in without a PIN, and doesn't send one to a box that takes PINs from its keys only |
| `mldsa-ca.py` | Built. It has `set-up`, `new-user-pin`, `change-pin` and `pins-from` |
| OpenSC | Works unchanged: login, signing and changing the PIN |

All four were tested with the emulated box, through a stand-in for USB.

**Known cost:** in keypad-only mode nothing can log in unattended, and programs that insist on their own PIN box won't work.

- **OpenBao stores the PIN and logs in by itself,** so [the way we set it up](../diagrams/7-pkcs11.md) needs a box that takes PINs from the PC (P11), set with `mldsa-ca.py pins-from pc`. Programs on that PC can then read the PIN. `sc-hsm-tool` sends PINs over USB at first set-up, so it won't work in keypad-only mode either. Use `mldsa-ca.py set-up`.
- Whether GnuPG and Windows' own smart-card sign-in cope has to be tested.

### How this fits the secure chip and a TPM

The keypad changes only where the PIN is typed. What happens to it next stays as [built for the SE052F](https://github.com/ziggista/hsm-lol/blob/firmware/docs/SECURE_CHIP.md).

| Part | Its job with PINs |
| --- | --- |
| Main chip | Reads the keys, which are wired straight to it. Turns the PIN into a 16-byte key and forgets the PIN. Keeps its own count of tries |
| **SE052F** | **Compares that key, counts the tries, and gives out the storage secret only for the right one.** The key reaches it over an encrypted link |
| Screen | Shows stars and messages. It is on other wires than the SE052F, and never gets a character of the PIN |
| W72 | Nothing. It has no part in checking PINs, so the main chip must not use its keys before a login |
| PIV and OpenPGP modules | They have their own PINs, checked by the main chip. **The SE052F doesn't guard these** |
| TPM | **None on "Large", and none needed for PINs.** The SE052F does that job |

- **Checking the flash isn't a TPM's job either.** A TPM only records what another chip tells it. Our own loader checks the firmware's ML-DSA-87 signature at each start.
- **If a post-quantum TPM is wired to the spare I2C row later,** it would hold signing keys. The SE052F stays the only chip that judges PINs, so there is never a second count of tries to get out of step.
- **A box for real keys must refuse set-up if the SE052F doesn't answer.** Use the firmware option `require-secure-chip`. Without it, a badly soldered chip leaves the PIN resting on the main chip alone, and only `status` shows it.

**Two older pages differ from this one, and this page counts:**

- The [rev C FIPS re-check](../review/rev-c-fips-recheck-2026-12-31.md) says the keys and screen already keep the PIN off the PC. That is true only with the firmware from [PR 22](https://github.com/ziggista/hsm-lol/pull/22).
- The [rev A requirements review](../hsm-board-v5a/requirements-review.md) lists a wipe command, `WZ`. Rev C's switch and 10 second hold replace it. The review's other two-letter commands are the starting point for F7, and ask for PINs on the box only.

### Done when

Ticked means it passed on a PC or the emulator, as [PR 22](https://github.com/ziggista/hsm-lol/pull/22) reports.

- [x] All 16 characters, `BACK` and `ENTER` work from emulated keys, scanned the way rev C is wired
- [x] Two and three keys held together never type a character
- [x] A recording of everything sent to the PC during login contains no PIN, in any form
- [x] A PIN sent over USB is refused in keypad-only mode, and the number of tries doesn't change
- [x] Wrong PINs lock the box after the set number of tries, also with the power cut during the check
- [x] A silent secure chip shows its own message and costs no try on the main chip
- [x] Typing two different new PINs stores nothing in the secure chip
- [x] A security officer's PIN set from the PC works from the keypad, and the other way round
- [x] Cancel, time-out, unplugging and the wipe switch each end entry cleanly
- [x] `mldsa-ca.py`, our driver with OpenSSL, and OpenSC each log in and sign, in the emulator
- [ ] On a real box: the same logins, and a USB recording made with Wireshark

## Keys in the W72

**The W72 has no permanent room for keys.** It makes and uses them inside its secure part, then hands each one back encrypted for the main chip to store. Only that same W72 can open it again.

So the number of keys you can keep depends on the board's flash. The number that can be loaded at one time depends on the W72's memory. **None of this has been tried on a real W72.**

| Fact | Figure | Source |
| --- | --- | --- |
| Permanent key storage in the W72 | None. Keys "must be stored in the host non-volatile memory" | [Manual][w72srm], 10.3.1 |
| Memory for loaded keys | 15,836 bytes, and at most 128 keys. It is lost at power-off | Manual, 10.1 and 10.3.1 |
| Size of an encrypted key | Key size + 24 bytes | Manual, 10.3.1 |
| Which chip can open it | Only the one that made it | Manual, 10.3.1 |
| Size of one ML-DSA-87 key pair | 7,488 bytes: 4,896 private and 2,592 public | [NXP's example][elepqc] |
| Effect of locking | Keys derived inside the chip "often" differ after a life-cycle change, and differ when the debug port is open | Manual, 2.2 |
| Moving a key to a second W72 | The manual describes it in general. We found no NXP example or statement that covers ML-DSA | Manual, 10.3 and 10.4 |

**Loaded at one time, by our own sums:**

| Key | How many fit |
| --- | --- |
| ML-DSA-87, as a pair, the way NXP's example does it | **2** |
| ML-DSA-87, private half only, if the chip accepts that | 3 |
| P-384, as a pair | About 100 |

The link key that pairs the W72 with the main chip also takes a little of this memory.

**Kept on the board:** an encrypted ML-DSA-87 pair takes 7,512 bytes, so the 64 MB flash has room for thousands. That needs F8, which isn't built. The version 4 firmware keeps 4 at most.

### Rules

All of these are proposed.

| # | Rule |
| --- | --- |
| W1 | The main chip stores the encrypted keys, loads one when it is needed, and unloads it afterwards. A full W72 must never stop a stored key from being used |
| W2 | **W72 keys count as not backed up.** The box says so when it makes one. If that W72 dies, its keys are gone, even though the encrypted copies are still there |
| W3 | A root CA key is never made in the W72. An issuing CA key may be, because the root can replace it |
| W4 | Making a W72 key on an unlocked chip shows a warning that locking the chip later can lose the key. A box for real keys locks the W72 first, then pairs it, then makes keys |
| W5 | Each encrypted key is also locked with the SE052F's secret, as in the [version 4 firmware](../w72-firmware/README.md#what-protects-a-w72-key), so it is no use without the right PIN |
| W6 | Wiping the box also erases every stored W72 key and the pairing, and cuts the W72's power. A copy of an encrypted key taken before the wipe could still open in that W72, which W5 is there to prevent |

**This matters on the first build,** where the locks stay unset (B9). Treat every W72 key made on it as a test key.

**To check on a real W72 before relying on it:**

- [ ] An encrypted ML-DSA-87 key opens again after a power cut
- [ ] How many ML-DSA-87 keys load at once, as pairs and as private halves
- [ ] Whether keys survive locking, tried on a spare chip because locking can't be undone
- [ ] What ML-DSA-87 signing leaves in the W72's ordinary memory. NXP's example has to lend the secure part a buffer there, because its own memory is too small. ML-DSA-65 doesn't need this

**Sources**

- NXP, *MCX W72 Security Reference Manual*, document MCXW72SRM, Rev. 3, 2 December 2025: [PDF][w72srm]. The numbers after "Manual" are its sections.
- NXP, `ele_pqc.c`, the post-quantum example for this chip's secure part, read 31 December 2026: [source code][elepqc].

[w72srm]: https://www.nxp.com.cn/docs/en/reference-manual/MCXW72SRM.pdf
[elepqc]: https://github.com/nxp-mcuxpresso/mcuxsdk-examples/blob/main/secure-subsystem_examples/ele_pqc/ele_pqc.c

## Several boxes on one PC

| # | Requirement | From | State |
| --- | --- | --- | --- |
| M1 | PC tools choose a box by serial number, and refuse to guess when more than one is plugged in | Proposed | **Built for the certificate tool, `mldsa-ca.py`** ([PR 17](https://github.com/ziggista/hsm-lol/pull/17)), and tested with simulated readers only. `--serial` picks a box, and with several plugged in it stops until told which. With [PR 22](https://github.com/ziggista/hsm-lol/pull/22) the tool asks the box for its number, so it should also work on Windows, where it hasn't been tried. `hsm-tool.py` is unchanged |
| M2 | The PKCS#11 driver asks the box for its serial number, so it is also right on Windows | Proposed | Not built. The driver still reads the reader's name. The command it needs is in [PR 22](https://github.com/ziggista/hsm-lol/pull/22) |
| M3 | The screen can show the box's serial number, to match it to a label | Proposed | Not built |

## Threshold signing, later

The aim is 2 of 3 first, with up to 5 boxes. It stays out of the normal build until the method has been reviewed. The work it needs is listed in the [USB hub study](../usb-multi-signing/README.md#what-would-have-to-change). **PIN entry on the box comes first.**

## Suggested order

1. PIN entry on the box (F5): built, waiting for a real box.
2. The rest of choosing a box by serial number: the PKCS#11 driver asks the box (M2), and the screen shows it (M3).
3. Serial command line and certificate export (F7).
4. Keys on the 64 MB flash (F8), then the W72 (F10).
5. Threshold signing.

### Program space

**Threshold signing now fits, with RSA kept.** [PR 24](https://github.com/ziggista/hsm-lol/pull/24) takes the old curves and the second copy of SHA-2 out of the program. Measured on the release build with every module, after the firmware's own signatures:

| | Before | With PR 24 |
| --- | --- | --- |
| The program | 643,276 bytes | 551,116 bytes |
| Free | 192,244 bytes | **284,404 bytes** |
| Free with one threshold signer's code added | about 10 KB, by subtraction | **102,320 bytes, about 100 KB** |

- **What saved it:** the P-256 and secp256k1 code 51,976 bytes, one SHA-2 version in place of two 29,208, and its compact form 10,976.
- **Still to come out of the 100 KB:** the commands, screens and share storage for threshold signing. None of them is written.
- The threshold code was built into the program to measure it, not run on a chip.
