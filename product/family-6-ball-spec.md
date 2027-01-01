# Family 6, ball version: specification

Version 0.7, 1 January 2027, for board family 6, ball version, rev A. **No box has been built or ordered. The firmware exists, and has run only on an emulated chip and on our own model of the board.** Its [guide][fw] has the details.

This is what the finished box must do. It starts from the ["Large" specification](large-spec.md), which still holds wherever this page says nothing. How the board is drawn and priced is in its [README](../hsm-board-v6/ball/README.md). What NIST asks, and how far the box meets it, is in the [NIST annexure](family-6-ball-nist.md).

## How to read the tables

| State | Means |
| --- | --- |
| **Built** | The code exists for this board and passes on a PC, an emulated chip or our model of the board. **Nothing has run on a real chip,** and USB and speed haven't been tried even on the model |
| **Designed** | Written down in detail, or drawn. Where a prototype passes on a PC, the table says so |
| **Proposed** | A recommendation that nobody has designed in detail |

**From** says where a requirement comes from: **Asked** is Ziggista, and a link is the review or design that recommended it.

## Summary

- **The ball version goes ahead,** with the backup memory and the backup lock on switch 8. I read "that toggle" as switch 8.
- **Two 4 MB backup chips each hold the keys and the firmware,** beside the 64 MB flash. Any two of the three can die and the box should still start with its keys.
- **The loader, the storage and the chip drivers are built.** The largest gaps are a real chip to try them on, [what the firmware does differently](#what-the-firmware-does-differently), and the W72 link.
- **Writing this page turned up five points that older pages miss or get wrong for this board.** They are [listed below](#where-this-page-differs-from-older-ones).
- **Potting is undecided.** Nothing here depends on it.

## The board

| # | Requirement | From | State |
| --- | --- | --- | --- |
| H1 | Main chip STM32H7S3L8H6H, 225 balls, 600 MHz. **The final "H" is part of the order code.** Without it the chip has no 16-line memory port | Asked | Designed |
| H2 | 32 MB of outside working memory, 16 lines, 1.8 V, on the first fast port | [Ball README][ball] | Designed |
| H3 | 64 MB flash on the second fast port, 4 lines, 3.3 V | [Ball README][ball] | Designed |
| H4 | Two backup chips, M95P32-IXMNT/E, 4 MB each, each on its own wires | Asked | Designed |
| H5 | DIP switch 8 locks both backup chips | Asked | Designed |
| H6 | Everything else as on "Large": one W72, the SE052F, screen, 20 keys and `OK`, `APPROVE` with its lights, two USB-C ports, clock and coin cell, 8-way DIP switch, debug lights. Rev C's key board fits | Asked | Designed |
| H7 | The memory wires have balanced lengths and the makers' recommended widths and spacing | Asked | Drawn, not simulated or built. The data wires match within 1.4 and 1.9 mm in their two halves. Under the two chips the clock has less room than ST asks for ([lengths and layers](../hsm-board-v6/ball/README.md#the-memory-wiring)) |
| H8 | The `APPROVE` lights hang on the main chip, so a bad screen module can't light them | [Architecture][arch] | Designed |
| H9 | The case has vent holes, or the firmware slows the chip when it is hot | [Architecture][arch] | Proposed |
| H10 | Development parts (DIP switch, BOOT, RESET, debug lights) can be left off a later production board | Asked | Designed, as on [rev C](../hsm-board-v5c/README.md#leaving-the-development-parts-off) |

## Start-up

| # | Requirement | From | State |
| --- | --- | --- | --- |
| T1 | Our loader checks the firmware's ML-DSA-87 signature before it starts, after testing its own checking code | [FIPS re-check][fips] | Built |
| T2 | The loader fits in 48 KB | [Architecture][arch] | Built: 41 KB |
| T3 | It tries the 64 MB flash, then backup A, then backup B, and starts the first copy that is signed and not too old. **This takes two drivers:** one for the fast port with the flash, one for the backup chips on plain SPI | [Storage rules][store] | Built |
| T4 | It copies the firmware into working memory, and its core into the chip, and checks **those copies**, twice, with a random pause | [Architecture][arch] | Built |
| T5 | It sends the working memory its reset command first, because that chip has no reset pin | [Ball README][ball] | Built |
| T6 | Older firmware is refused by the loader, and a second time through a counter in the SE052F | [SE052F design][se] | The loader's check is built. The one in the SE052F is designed, and its prototype passes |
| T7 | An independent watchdog restarts a frozen box | [Freeze rules][freeze] | Built |
| T8 | ST's own start-up check is **not used in rev A.** It knows only P-256, and can be added later as an extra layer | [Ball README][ball] | Proposed |

## Chip settings

Our tools must refuse the wrong ones. Two can destroy or lock a chip for good.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| E1 | The low-voltage speed option (HSLV) may be on **for memory port 1 only.** On port 2 or the general pins it can destroy the chip | [Ball README][ball] | Designed. Not needed yet, because the firmware runs both memories at 50 MHz |
| E2 | Automatic pin tuning is switched off once the chip has started, and fixed values are written. Otherwise the fast port can fail when warm | [Ball README][ball] | Designed. Not needed yet, as for E1 |
| E3 | The random number source runs with exactly ST's certified values, read back after writing: `RNG_CR` `0x08F01E00`, `HTCR` `0x6A92`, `NSCR` `0x2F83F`, at 48 MHz ([AN4230][an4230]). NIST's [certificate E255][e255] covers this chip with them, for chip revision B | This page | Built. Reading them back is in [PR 56][pr56]: if the chip reads back something else, it gives no random numbers and the box won't start |
| E4 | No permanent fuse is ever burned. Real boxes use the "Closed" state, which a password can undo | Asked | Designed |
| E5 | The tools refuse to close a chip until its unlock password has been tried. **A Closed chip with a wrong or missing password is locked for good** | [Architecture][arch] | Designed. Closing has never been tried |
| E6 | Order for a real box: test, close the main chip, set up the SE052F, then make or restore keys. Before unlocking: wipe, and let go of the SE052F | [SE052F design][se] | Designed |

## Outside memory and the freeze

ST's block encryption of outside memory freezes this chip, and ST had published no fix when its [forum thread][thread] was last read, on 31 December 2026.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| M1 | Block and fast block encryption are never switched on. The build fails if the code tries | [Freeze rules][freeze] | The code doesn't use it. A build that fails on it isn't made yet |
| M2 | Program code uses stream encryption with a new random key at every start, and each place is written once | [Freeze rules][freeze] | **Not built, and no longer recommended.** It would hide public code and stop no change ([paper check][inside]) |
| M3 | The program can run without encryption of the outside memory. That loses little | [Freeze rules][freeze] | This is how it runs today |
| M4 | The firmware checks that the chip accepted the encryption key. If not, data passes through in clear without an error | [Freeze rules][freeze] | Only needed with M2 |
| M5 | Keys, PINs and everyday signing data never go to outside memory. The link step fails if one would | [Architecture][arch] | Built: variables and the stack are inside the chip |
| M6 | The crypto, and the code that decides about PINs, approvals and keys, run inside the chip, in 192 KB of code memory or more | Asked | Built, and it went further than asked: **all** code runs inside, from checked pieces ([guide][fw]). No part has full rights over another yet, see [compromises](#compromises) |
| M7 | If threshold-signing data ever has to go outside, it goes only in sealed 4 KB pages (AES-256-GCM), under a key made for that session | [Sealed pages][pages] | **Not needed for 3 of 5,** which fits inside the chip (C10). Kept as a design, with a prototype that passes on a PC |
| M8 | Crypto that doesn't fit at once is copied inside one piece at a time, and checked there before it runs | [Paper check][inside] | Built, for the whole program in pieces of about 4 KB |

## Keys, firmware and the backup memory

Full rules: [storage and recovery][store]. "Three copies" means the 64 MB flash, backup A and backup B.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| K1 | The key store is kept three times, and damage in one copy is repaired from the others | Asked | Built |
| K2 | The installed firmware is kept three times, signed | [Storage review][sreview] | Built. A new firmware goes to backup A, backup B, then the flash |
| K3 | **The SE052F says which key store is the newest,** by a number and a hash. An old copy put back is refused | [SE052F design][se] | Built |
| K4 | A change is written to all three copies first, then counted in the SE052F, and only then reported as done | [Storage rules][store] | Built |
| K5 | With one good memory left, the box signs, deletes and makes outside backups, but takes no new keys | [Storage rules][store] | Built. New keys need two good memories |
| K6 | The pairing with the SE052F survives the loss of any memory | [Storage review][sreview] | Built differently: the link's keys are worked out from the chip's hidden key, so nothing is stored |
| K7 | All copies are read through after each start, and then once a day while the box has power | [Storage review][sreview] | Built |
| K8 | Lights 2, 3 and 4 show trouble with backup A, backup B and the 64 MB flash | [Storage rules][store] | Built |
| K9 | An update writes backup A, backup B, then the flash. Only then does it raise the lowest accepted version | [Storage rules][store] | Built. The version goes up once the new firmware has started from the flash |
| K10 | Data that lives only on the 64 MB flash, such as W72 keys, gets the self-repairing block scheme (any 4 of 16 blocks rebuild the data) | Asked | Designed on paper only. It doesn't help if the whole chip dies |
| K14 | The box records wear, faults and erase times of every sector on all three memories, with a map and its history. Each memory holds the records about all three. A PC tool warns and plans from them, following an open specification for SSDs | Asked | Built in [PR 55][pr55]. It only advises: nothing in the firmware decides by these records, and a wipe takes them too |

**What the backup chips can't do:** if the main chip or the SE052F dies, that box's keys are gone. Only an outside backup restored on a second box brings them back.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| K11 | Before any real key, two boxes share a backup key and one restore has been practised | [Storage review][sreview] | Backup and restore built. Not practised on hardware |
| K12 | The box says when a new key can't be backed up: W72 keys, "no export" keys and keys with a use limit | [Storage review][sreview] | Proposed |
| K13 | PIV and OpenPGP keys get a backup command, or the box says they have none | [Storage review][sreview] | Proposed |

## Backup lock, switch 8

| # | Requirement | From | State |
| --- | --- | --- | --- |
| L1 | Switch 8 on: nothing can be written to or erased from either backup chip, until it is off again | Asked | Built |
| L2 | **The firmware has to set the protection first.** The switch alone only freezes whatever setting the chip has ([data sheet][m95]). The screen therefore says `Locked` only after reading both chips back | This page | Setting it is built |
| L3 | While it is on, changes reach the 64 MB flash only, and the screen says `Backups behind`. Turning it off brings both chips up to date | [Storage rules][store] | Built |
| L4 | Firmware updates are refused while it is on | [Storage rules][store] | Built |
| L5 | If the flash is dead while the lock is on, the box reads from the backups and takes no changes at all | This page | Not built as such. New keys are refused, because two good memories are needed |
| L6 | **A wipe works with the lock on,** with the same two steps (P7). It destroys the store key in the SE052F, checks that it is gone, and erases the 64 MB flash. The locked copies can't be decrypted any more. Once switch 8 is off, both backup chips are erased without another press | This page, decided 1 January 2027 | Built in [PR 52][pr52] |

**The price of the lock:** no new keys while it is on. Other changes, such as a new PIN, exist in one place. If the flash dies then, they are lost, and the box refuses the older backups until `ACCEPT STORE`.

**After a wipe with the lock on, turn switch 8 off** so that the copies are erased. Until then the chips still show the firmware, how often the store changed, the PIN tries left, and the number and kinds of keys, but no key, certificate or PIN. If the SE052F doesn't answer, the screen says `WIPE NOT DONE`.

**When to use it:** on for storage, transport and everyday signing. Off while making keys, changing settings or updating.

## PINs, the SE052F and wiping

| # | Requirement | From | State |
| --- | --- | --- | --- |
| P1 | PINs are typed on the box and never cross USB. Rules P1 to P14 of the ["Large" specification](large-spec.md#rules) hold, except as [listed below](#where-this-page-differs-from-older-ones) | Asked | Built |
| P2 | **The SE052F is required.** Without it the box refuses set-up | [Architecture][arch] | Built. Without it, nothing opens |
| P3 | The SE052F counts tries for all six PINs, including PIV's and OpenPGP's. There is no second count | [SE052F design][se] | Built for the two HSM PINs. PIV's and OpenPGP's counts are in the key store, whose newest state the SE052F vouches for |
| P4 | The box shows how much room the SE052F has left. About 870 PIN changes fit in its life | [SE052F design][se] | Built in `status` on the PC |
| P5 | `OPEN DEGRADED`, `ACCEPT STORE`, `FORMAT STORE` and resetting PIV or OpenPGP each need a press of `APPROVE` | [SE052F design][se] | Built for `ACCEPT STORE` and `FORMAT STORE`, and for `OD` on the serial port. `OPEN DEGRADED` from a PC takes no press. Resetting PIV or OpenPGP wasn't checked for this page |
| P6 | `FORMAT STORE` is offered only after all three memories have been looked at | [Storage rules][store] | Designed |
| P7 | Wiping takes two physical steps, so that bumping a button can't do it: turn on switch 5 (ZEROISE ARM), then hold `APPROVE` for 10 seconds | Asked | Built |
| P8 | A wipe destroys the store key in the SE052F first, then erases the memories | [Storage rules][store] | Built |
| P9 | A wipe also covers the W72: its stored keys, its pairing and its power | ["Large" specification](large-spec.md#keys-in-the-w72) | Proposed |
| P10 | Opening the case wipes the storage key, also when unplugged | [FIPS re-check][fips] | Proposed. Today an open case erases a small memory and restarts a closed chip; the keys stay |

## Signing and certificates

| # | Requirement | From | State |
| --- | --- | --- | --- |
| C1 | ML-DSA-87 and ML-KEM-1024 as defaults. RSA stays. P-256 and the other curves NIST is retiring stay off | Asked | Built |
| C2 | Every use of a private key needs a press, unless the security officer turns that off for that key | Existing rule | Built |
| C3 | Fast signing through PKCS#11 | Asked | Driver built. Speed on this chip unknown |
| C4 | The screen shows the names and dates in a certificate before it is signed | [Command audit][audit] | Built for the serial commands ([PR 41][pr41]): the first 16 characters of the name, the CA's key, the last day and the start of the new key's code. Signing from a PC still shows only the operation, key number and algorithm |
| C5 | The most important CA key can live in the SE052F, as P-384 or RSA. It can't do ML-DSA | Asked, and [FIPS re-check][fips] | Designed on paper only |
| C6 | Signing with the W72, under rules W1 to W6 of the ["Large" specification](large-spec.md#keys-in-the-w72). Never a root key | Asked | Separate W72 firmware built, for ML-DSA-65. The link to the main chip is not |
| C7 | Self-tests at every start, and an error state that refuses everything | [FIPS re-check][fips] | Built. [PR 56][pr56] adds tests of the hardware AES, and a check of the loader itself |
| C8 | Self-tests are repeated while the box runs | [FIPS re-check][fips] | Proposed |
| C9 | Backups use AES-256 key wrap. Shares leave the box encrypted for each holder with ML-KEM-1024 | [FIPS re-check][fips] | Built |
| C10 | Threshold signing (M of N): several boxes hold one ML-DSA-87 key, and for example any 3 of 5 sign together | Asked, for the ball board only | Built for this board in [PR 46][pr46], and run on five emulated boxes. 2 to 5 boxes, and room for parts of 8 keys in each |

**C10 is for throwaway keys only, for now.** The method is new and nobody independent has reviewed it, and pending patents on a related one may cover it. Also:

- **A box's part of the key has no backup, but a lost box can be replaced.** At 3 of 5, any 3 of the others give a new box the missing part, with `APPROVE` on all 4. With fewer than 3 left, the key is gone. A key that needs all its boxes can't replace any.
- **Compare the code on the new box's own screen before you press.** Otherwise a hacked computer could slip in its own box and get a real part of the key.
- **Replacing a box doesn't cancel the old one.** If it was stolen, and not only broken, make a new key.
- **Nobody has proved this way of replacing a box.** It departs from the published method ([why](https://github.com/Ziggista/HSM-lol/pull/46)).
- **It fits, but tightly.** It needs no outside memory for its data, and signing uses 101 KB of the 128 KB stack. With it the program takes about 915 KB of its 1 MB, and about 7 KB of memory for variables is left for later features.
- A signature should take 7 seconds or more at the firmware's 400 MHz. That is worked out from an emulator's count, not measured.

## Commands on the serial port

**The commands are built, in [PR 41][pr41].** They pass on a PC and on the emulated board, except where the table says otherwise. The ball board's firmware has them on `SERIAL USB`; family 5a's doesn't yet. The [guide][cli] lists them all.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| S1 | The 25 commands of the audit, which cover the whole CA process | Asked, and [audit][audit] | Built |
| S2 | No wipe and no firmware update over this port. `WZ` and `FU` only say where to do them: the ZEROISE switch, and USB | [Audit][audit] | Built |
| S3 | The clock can be set and read (`CK`). Every certificate needs the date | Asked | Built, with the battery clock. Tried on our model of the board |
| S4 | ML-DSA-87 certificates of about 7,500 bytes can be stored | [Audit][audit] | Built, for 6 certificates, in parts in the key store. **It doesn't need the 64 MB flash.** The register of issued certificates holds 144 |
| S5 | A log of what the box did, never with a PIN or a share in it | [Audit][audit] | Built. It keeps the newest 240 to 360 entries and isn't signed |
| S6 | **Storage and recovery commands, which the audit doesn't have.** See below | This page | Built |
| S7 | The box's serial number is shown by `ST`, and PC tools choose a box by it | Asked | Built in `ST` and `mldsa-ca.py`. Not yet in the PKCS#11 driver |
| S8 | The box records how its three memory chips wear, with history on each of them, and the PC tool says when to replace one | Asked | Built, see [storage tracking](storage-tracking.md). Never on a real chip |

The commands of S6:

| Command | Does | Needs |
| --- | --- | --- |
| `HL` | Shows the state of the key store's copies and the SE052F | Nothing |
| `RP` | Checks every copy and mends what differs | Either PIN |
| `OD` | Opens a refused store, to read only | Officer's PIN and a press |
| `AS` | Accepts an older store, after showing how many changes are lost | Officer's PIN and a press |
| `FS` | Starts an empty store | Officer's PIN if one is set, and a press |

`HL` also shows the 64 MB flash, and whether switch 8 is on.

## Where this page differs from older ones

**For the ball board, this page counts.**

| Older page says | For this board |
| --- | --- |
| [Architecture][arch]: never turn on HSLV | On for memory port 1 only (E1) |
| [FIPS re-check][fips]: certificate E135 and its register values | Those are for family 5a's chip. Here it is E255 with other values (E3) |
| ["Large" specification](large-spec.md): the box keeps its own count of PIN tries, and checks PIV and OpenPGP PINs itself | Only the SE052F counts, for all PINs (P3) |
| ["Large" guide](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32U5.md#zeroise): no wipe while switch 8 is on | It works with the switch on, and needs the same two steps (L6) |
| [Command audit][audit]: 25 commands | 5 more for storage and recovery (S6) |

## What the firmware does differently

Except where a row says it is accepted, these are open: either the firmware changes or this page does.

| This page asks for | The firmware today |
| --- | --- |
| The SE052F counts the tries of all six PINs (P3) | It counts two. The others are in the key store |
| 600 MHz main chip and fast memories | 400 MHz, and 50 MHz for both memories, to be safe until a real chip has been measured |

## Compromises

- **Someone with probes on a running box can still read its program,** and see which piece of it is fetched when. It sits unencrypted in the outside memory, whose wires are on the outer layers. Changing it only stops the box: a piece runs only from a copy inside the chip that fits its signed hash. On 1 January 2027 Ziggista had accepted the larger risk, that it could also be changed. Keys in use stay inside the chip. Family 5a has no such wires.
- **All of the program has full rights inside the chip.** The paper check wanted the crypto apart from the rest. Against probes that isn't needed any more, because changed code can't run. It would still help against a mistake in our own code, such as in USB.
- **Two more chip settings on every board:** 192 KB of code memory, and the main memory's own error correction off, or 72 KB would be missing. The [first-load tool][fw] sets them. A flipped bit in that memory isn't put right.
- **The pieces cost time, and memory is nearly full.** About 7 KB is left for variables. The time has been counted in an emulator only, in pieces fetched, not measured.
- **On an open chip, stored keys aren't secret** from someone holding the box. Use throwaway keys until the chip is closed.
- **No hand repair of the main chip.** It needs hot air, and X-ray to check.
- **The first boards may need a redesign,** because the memory and its speed have never run on our board.
- **The assessment claim stays at FIPS 140-3 Level 1, self-assessed.** An opaque, sealed case would bring most of Level 2.

### Potting: to be decided

Ziggista put this off on 1 January 2027, to decide later or by interest. The other way out is going back to the "contained" version, which I read as family 5a, where the program stays inside the chip.

Potting would cover the memory wires. It would also end repairs and debugging, trap the coin cell, and hold in heat. If it is chosen, the DIP switch, both buttons, the screen, the USB ports and the coin cell have to stay reachable, and it should wait for a proven board.

## Before anyone orders

- [x] The memory wire lengths are matched, and that layout passes KiCad's checks
- [ ] Both factories confirm the finest tracks and gaps, and [the layers](../hsm-board-v6/ball/README.md#layers-to-order)
- [ ] The placement preview shows `U1`, `U10`, `U13` and `U14` the right way round
- [x] The loader, with both drivers and three sources, is built and measured under 48 KB
- [ ] Recommended: the memory runs at speed on ST's [test board](../hsm-board-v6/ball/README.md#recommendation). Ziggista chose on 31 December 2026 to draw first without one
- [ ] Ziggista says to order

**Estimated price for 5,** with GST, without case or keycaps: about A$174 a box at JLCPCB and A$203 at PCBWay. [Details](../hsm-board-v6/ball/README.md#price). For 10 boxes JLCPCB has to pre-order the backup chips.

## Done when

On a PC or emulator first, then on a real board:

- [ ] The box starts from backup A alone and from backup B alone
- [ ] Any one and any two memories can be missing, and no confirmed key is lost
- [ ] Power cuts at every write leave the old or the new state
- [ ] An old copy of any memory is refused
- [ ] With switch 8 on, no command and no update changes either backup chip
- [ ] A wipe leaves no readable key, with switch 8 on and off
- [ ] Family 5a's storage, PIN and wipe tests pass on the new code

On a real board only:

- [ ] The program runs for 24 hours while signing, also when warm, fetching its pieces from the outside memory
- [ ] How long a signature, a login and a start take is measured, and how long a piece takes to fetch and check
- [ ] One spare chip goes to Closed and back to Open twice with its password
- [ ] One backup is restored on a second box

## Suggested order

1. On the first real board: load its firmware with `first_load.py` ([PR 53][pr53]), then the bench list in the firmware's [guide][fw].
2. The W72 link.
3. Threshold signing on real boxes, with its time and stack measured.

## Sources

Read on 1 January 2027: the project pages linked above, the board file in [PR 36][pr36] for the flash and switch 8 wiring, and these.

- ST: [AN4230][an4230], random number settings, and [M95P32 data sheet][m95], DS12964 rev 6, sections 3.6 and 4.12.2. Both as excerpts
- NIST: [entropy certificate E255][e255]

[ball]: ../hsm-board-v6/ball/README.md
[arch]: ../hsm-board-v6/architecture.md
[store]: ../hsm-board-v6/storage.md
[se]: ../hsm-board-v6/se052f-state.md
[freeze]: ../hsm-board-v6/memory-encryption-freeze.md
[pages]: ../hsm-board-v6/sealed-pages.md
[sreview]: ../review/storage-redundancy-2027-01-01.md
[fips]: ../review/rev-c-fips-recheck-2026-12-31.md
[audit]: large-commands.md
[fw]: https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32H7.md
[cli]: https://github.com/Ziggista/HSM-lol/blob/firmware/docs/SERIAL_CLI.md
[inside]: ../hsm-board-v6/ball/crypto-inside-chip.md
[pr53]: https://github.com/ziggista/hsm-lol/pull/53
[pr55]: https://github.com/ziggista/hsm-lol/pull/55
[pr56]: https://github.com/ziggista/hsm-lol/pull/56
[pr52]: https://github.com/ziggista/hsm-lol/pull/52
[pr46]: https://github.com/ziggista/hsm-lol/pull/46
[pr41]: https://github.com/ziggista/hsm-lol/pull/41
[pr36]: https://github.com/ziggista/hsm-lol/pull/36
[an4230]: https://www.st.com/resource/en/application_note/an4230-stm32-microcontroller-random-number-generation-validation-using-the-nist-statistical-test-suite-stmicroelectronics.pdf
[e255]: https://csrc.nist.gov/projects/cryptographic-module-validation-program/entropy-validations/certificate/255
[m95]: https://www.st.com/resource/en/datasheet/m95p32-i.pdf
[thread]: https://community.st.com/stm32-mcus-products-25/stm32h7s-h7rs-xspi-deadlock-during-noekeon-block-encrypted-psram-access-164163
