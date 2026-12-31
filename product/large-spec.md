# "Large" HSM: specification

Version 0.1, 31 December 2026, for board version 5 rev C, code name "Large". **No box has been built, and no firmware has run on a real chip.**

This is what the finished box must do. The [product specification](product-spec.md) covers versions 3 and 4 and the rules shared by all boards, such as signing keys and gates before boards go to friends. Pins, prices and factory files stay in the [rev C README](../hsm-board-v5c/README.md).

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
| F5 | **PINs are typed on the box, never on the PC** | Asked | **Not built. [Details below](#pin-entry-on-the-box)** |
| F6 | Fast signing through PKCS#11 | Asked | Driver built. Speed not measured |
| F7 | Simple command line with two-letter commands over the serial port, also for issuing-CA certificate import and export | Asked | Not built |
| F8 | Keys kept on the 64 MB flash as well as the backups, split into blocks that can repair themselves | Asked | Not built |
| F9 | The most important CA key can live inside the SE052F | Asked | Not built. That chip does classical keys only |
| F10 | Signing with the W72 | Asked | Separate firmware exists. The main chip can't talk to it yet |
| F11 | Set and read the clock | Asked | Not built |
| F12 | Features can be chosen as modules in the web picker | Asked | Built for versions 3 and 5, not yet for "Large" |

## PIN entry on the box

**Why:** a PIN typed on the PC can be read by a hacked PC, or by [a bad device on the same USB hub](../usb-multi-signing/README.md#security). A PIN typed on the box never crosses USB.

The key board and its wiring are already right for this. Only firmware and PC software change.

### What the person sees

1. A program on the PC asks for a login. It doesn't show a PIN box.
2. The screen says which PIN is wanted and how many tries are left:

   ```text
   ENTER USER PIN
   ******
   3 tries left
   ENTER=ok BACK=del
   ```

3. The person types the PIN on the keys and presses `ENTER`.
4. The screen says `PIN OK` or `WRONG PIN`, and the PC is told only which it was.
5. Signing then asks for `APPROVE` as it does today. The PIN doesn't replace the press.

### Rules

All of these are proposed.

| # | Rule |
| --- | --- |
| P1 | The keys type `0` to `9` and `A` to `F`. `BACK` deletes one character, and on an empty line it cancels. `ENTER` finishes. `UP` and `DOWN` do nothing |
| P2 | A user PIN has 6 to 16 characters. The security officer's PIN is 16 characters, as today |
| P3 | The screen shows one star for each character. No character is ever shown, logged, sent to the PC or put on the debug lights |
| P4 | A character counts when its key goes down alone and all keys were up before it. Two or more keys together count as nothing |
| P5 | Entry ends without using up a try on cancel, after 60 seconds, if USB disconnects, or if the wipe switch is turned on |
| P6 | A try is used up before the PIN is checked, as today, so pulling the plug never gives a free guess |
| P7 | The typed PIN is erased from memory as soon as it has been checked |
| P8 | Setting or changing a PIN asks for the new one twice, on the box. This includes first set-up |
| P9 | It covers every login the firmware has: the HSM's user PIN and security officer's PIN, and the PIV and OpenPGP PINs when those modules are fitted |
| P10 | **Keypad-only is the default for a box with a key board.** A PIN sent over USB is refused and uses up no try |
| P11 | A box without a key board can be set to take PINs from the PC. That is chosen at first set-up. Changing it later needs the security officer's PIN and a press of `APPROVE`, and the screen says so |
| P12 | The `APPROVE` lights stay off while a PIN is being typed, and `APPROVE` does nothing |

**If DIP switches 1 to 3 are off, no PIN can be typed.** The box can't tell this apart from nobody typing, so the screen should say `Check DIP 1-3` when entry times out with no key pressed.

### What the PC needs

| Part | Change |
| --- | --- |
| USB reader description | Say that the box has its own PIN pad, and handle the standard "ask for the PIN on the reader" command. Today the firmware says it has none |
| Our PKCS#11 driver | Report that login happens on the device, and accept a login without a PIN |
| `mldsa-ca.py` | Stop asking for a PIN when the box has a keypad |
| OpenSC | Nothing expected. It [uses a PIN pad by default](https://man.archlinux.org/man/opensc.conf.5.en) when a reader has one, though its makers warn that [PIN pads tend to be buggy](https://www.github.com/OpenSC/OpenSC/wiki/Pinpad-Readers) |

**Known cost:** in keypad-only mode nothing can log in unattended, and programs that insist on their own PIN box won't work. Whether OpenBao, GnuPG and Windows' own smart-card sign-in cope has to be tested.

### Done when

- [ ] All 16 characters, `BACK` and `ENTER` work from emulated keys, scanned the way rev C is wired
- [ ] Two and three keys held together never type a character
- [ ] A recording of everything sent to the PC during login contains no PIN, in any form
- [ ] A PIN sent over USB is refused in keypad-only mode, and the number of tries doesn't change
- [ ] Wrong PINs lock the box after the set number of tries, also with the power cut during the check
- [ ] Cancel, time-out, unplugging and the wipe switch each end entry cleanly
- [ ] `mldsa-ca.py`, our driver with OpenSSL, and OpenSC each log in and sign, in the emulator
- [ ] On a real box: the same logins, and a USB recording made with Wireshark

## Several boxes on one PC

| # | Requirement | From | State |
| --- | --- | --- | --- |
| M1 | PC tools choose a box by serial number, and refuse to guess when more than one is plugged in | Proposed | Not built. `mldsa-ca.py` always takes the first one |
| M2 | The PKCS#11 driver asks the box for its serial number, so it is also right on Windows | Proposed | Not built. It reads the reader's name |
| M3 | The screen can show the box's serial number, to match it to a label | Proposed | Not built |

## Threshold signing, later

The aim is 2 of 3 first, with up to 5 boxes. It stays out of the normal build until the method has been reviewed. The work it needs is listed in the [USB hub study](../usb-multi-signing/README.md#what-would-have-to-change). **PIN entry on the box comes first.**

## Suggested order

1. PIN entry on the box (F5).
2. Choosing a box by serial number (M1 to M3).
3. Serial command line and certificate export (F7).
4. Keys on the 64 MB flash (F8), then the W72 (F10).
5. Threshold signing.

**Program space is limited.** About 180 KB is free today by adding up, before threshold signing's code. That code alone would leave about 9 KB, so PIN entry has to stay small.
