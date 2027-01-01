# Family 6, ball version: specification

Version 0.4, 1 January 2027, for board family 6, ball version, rev A. **No box has been built or ordered, and its firmware is still being ported: it has run on an emulated chip only.**

This is what the finished box must do. It starts from the ["Large" specification](large-spec.md), which still holds wherever this page says nothing. How the board is drawn and priced is in its [README](../hsm-board-v6/ball/README.md).

## How to read the tables

| State | Means |
| --- | --- |
| **Built** | The code exists and passes on a PC or an emulator. **It was built for family 5a and still has to be ported,** unless the table says it was built for this board. Nothing has run on a real chip |
| **Designed** | Written down in detail, or drawn. Where a prototype passes on a PC, the table says so |
| **Proposed** | A recommendation that nobody has designed in detail |

**From** says where a requirement comes from: **Asked** is Ziggista, and a link is the review or design that recommended it.

## Summary

- **The ball version goes ahead,** with the backup memory and the backup lock on switch 8. I read "that toggle" as switch 8.
- **Two 4 MB backup chips each hold the keys and the firmware,** beside the 64 MB flash. Any two of the three can die and the box should still start with its keys.
- **The largest job is firmware:** a new loader, storage and chip drivers. Most of the everyday features exist for family 5a.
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
| T2 | The loader fits in 48 KB. It has about 10 KB for everything new below | [Architecture][arch] | Designed. **Not proven to fit** |
| T3 | It tries the 64 MB flash, then backup A, then backup B, and starts the first copy that is signed and not too old. **This takes two drivers:** one for the fast port with the flash, one for the backup chips on plain SPI | [Storage rules][store] | Designed |
| T4 | It copies the firmware into working memory and checks **that copy**, twice, with a random pause | [Architecture][arch] | Designed |
| T5 | It sends the working memory its reset command first, because that chip has no reset pin | [Ball README][ball] | Designed |
| T6 | Older firmware is refused by the loader, and a second time through a counter in the SE052F | [SE052F design][se] | Loader check built. The SE052F check is designed, and its prototype passes |
| T7 | An independent watchdog restarts a frozen box | [Freeze rules][freeze] | Proposed for this chip |
| T8 | ST's own start-up check is **not used in rev A.** It knows only P-256, and can be added later as an extra layer | [Ball README][ball] | Proposed |

**If the loader doesn't fit,** first shorten its self-test answers, then drop backup B as a place to start from. The box then survives any one dead memory and some pairs.

## Chip settings

Our tools must refuse the wrong ones. Two can destroy or lock a chip for good.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| E1 | The low-voltage speed option (HSLV) may be on **for memory port 1 only.** On port 2 or the general pins it can destroy the chip | [Ball README][ball] | Designed |
| E2 | Automatic pin tuning is switched off once the chip has started, and fixed values are written. Otherwise the fast port can fail when warm | [Ball README][ball] | Designed |
| E3 | The random number source runs with exactly ST's certified values, read back after writing: `RNG_CR` `0x08F01E00`, `HTCR` `0x6A92`, `NSCR` `0x2F83F`, at 48 MHz ([AN4230][an4230]). NIST's [certificate E255][e255] covers this chip with them, for chip revision B | This page | Proposed |
| E4 | No permanent fuse is ever burned. Real boxes use the "Closed" state, which a password can undo | Asked | Designed |
| E5 | The tools refuse to close a chip until its unlock password has been tried. **A Closed chip with a wrong or missing password is locked for good** | [Architecture][arch] | Designed |
| E6 | Order for a real box: test, close the main chip, set up the SE052F, then make or restore keys. Before unlocking: wipe, and let go of the SE052F | [SE052F design][se] | Designed |

## Outside memory and the freeze

ST's block encryption of outside memory freezes this chip, and ST had published no fix when its [forum thread][thread] was last read, on 31 December 2026.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| M1 | Block and fast block encryption are never switched on. The build fails if the code tries | [Freeze rules][freeze] | Designed |
| M2 | Program code uses stream encryption with a new random key at every start, and each place is written once | [Freeze rules][freeze] | Designed |
| M3 | If stream encryption fails too, the program runs without it. That loses little | [Freeze rules][freeze] | Designed |
| M4 | The firmware checks that the chip accepted the encryption key. If not, data passes through in clear without an error | [Freeze rules][freeze] | Designed |
| M5 | Keys, PINs and everyday signing data never go to outside memory. The link step fails if one would | [Architecture][arch] | Designed |
| M6 | Code that decides about PINs, approvals and keys runs inside the chip | [Architecture][arch] | Designed |
| M7 | If threshold-signing data ever has to go outside, it goes only in sealed 4 KB pages (AES-256-GCM), under a key made for that session | [Sealed pages][pages] | **Not needed for 3 of 5,** which fits inside the chip (C10). Kept as a design, with a prototype that passes on a PC |
| M8 | Program pieces in outside memory are checked again inside the chip before they run | [Freeze rules][freeze] | Proposed. It would close the gap under M2, at a cost in speed |

## Keys, firmware and the backup memory

Full rules: [storage and recovery][store]. "Three copies" means the 64 MB flash, backup A and backup B.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| K1 | The key store is kept three times, and damage in one copy is repaired from the others | Asked | Built for 5a, where one copy is inside the main chip. Designed for family 6 |
| K2 | The installed firmware is kept three times, signed | [Storage review][sreview] | Designed |
| K3 | **The SE052F says which key store is the newest,** by a number and a hash. An old copy put back is refused | [SE052F design][se] | Designed. Prototype passes |
| K4 | A change is written to all three copies first, then counted in the SE052F, and only then reported as done | [Storage rules][store] | Designed. The order passes in a model |
| K5 | With one good memory left, the box signs, deletes and makes outside backups, but takes no new keys | [Storage rules][store] | Designed |
| K6 | The pairing with the SE052F has sealed copies on all three memories | [Storage review][sreview] | Designed |
| K7 | All copies are read through once a day while the box has power. Family 5a would gain from this too | [Storage review][sreview] | Designed |
| K8 | Lights 2, 3 and 4 show trouble with backup A, backup B and the 64 MB flash | [Storage rules][store] | Lights 2 and 3 built. Light 4 designed |
| K9 | An update writes backup A, backup B, then the flash. Only then does it raise the lowest accepted version | [Storage rules][store] | Designed. The order passes in a model |
| K10 | Data that lives only on the 64 MB flash, such as W72 keys, gets the self-repairing block scheme (any 4 of 16 blocks rebuild the data) | Asked | Designed on paper only. It doesn't help if the whole chip dies |

**What the backup chips can't do:** if the main chip or the SE052F dies, that box's keys are gone. Only an outside backup restored on a second box brings them back.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| K11 | Before any real key, two boxes share a backup key and one restore has been practised | [Storage review][sreview] | Backup and restore built. Not practised on hardware |
| K12 | The box says when a new key can't be backed up: W72 keys, "no export" keys and keys with a use limit | [Storage review][sreview] | Proposed |
| K13 | PIV and OpenPGP keys get a backup command, or the box says they have none | [Storage review][sreview] | Proposed |

## Backup lock, switch 8

| # | Requirement | From | State |
| --- | --- | --- | --- |
| L1 | Switch 8 on: nothing can be written to or erased from either backup chip, until it is off again | Asked | Built for 5a |
| L2 | **The firmware has to set the protection first.** The switch alone only freezes whatever setting the chip has ([data sheet][m95]). The screen therefore says `Locked` only after reading both chips back | This page | Setting it is built. The message is proposed |
| L3 | While it is on, changes reach the 64 MB flash only, and the screen says `Backups behind`. Turning it off brings both chips up to date | [Storage rules][store] | Built for 5a, with the main chip in place of the flash |
| L4 | Firmware updates are refused while it is on | [Storage rules][store] | Designed |
| L5 | If the flash is dead while the lock is on, the box reads from the backups and takes no changes at all | This page | Proposed |
| L6 | **A wipe works with the lock on.** Today the lock blocks it. In family 6, destroying the store key in the SE052F makes every copy unreadable at once, so that should go ahead. The box then asks for switch 8 off, to erase the backup chips | This page | Proposed |

**The price of the lock:** a key made while it is on exists in one place. If the flash dies then, that key is lost, and the box refuses the older backups until `ACCEPT STORE`.

**When to use it:** on for storage, transport and everyday signing. Off while making keys, changing settings or updating.

## PINs, the SE052F and wiping

| # | Requirement | From | State |
| --- | --- | --- | --- |
| P1 | PINs are typed on the box and never cross USB. Rules P1 to P14 of the ["Large" specification](large-spec.md#rules) hold, except as [listed below](#where-this-page-differs-from-older-ones) | Asked | Built |
| P2 | **The SE052F is required.** Without it the box refuses set-up | [Architecture][arch] | Built as the option `require-secure-chip`. Here it is always on |
| P3 | The SE052F counts tries for all six PINs, including PIV's and OpenPGP's. There is no second count | [SE052F design][se] | Built for the two HSM PINs. Prototype passes for all six |
| P4 | The box shows how much room the SE052F has left. About 870 PIN changes fit in its life | [SE052F design][se] | Built in `status` on the PC |
| P5 | `OPEN DEGRADED`, `ACCEPT STORE`, `FORMAT STORE` and resetting PIV or OpenPGP each need a press of `APPROVE` | [SE052F design][se] | The actions are built. The press is designed |
| P6 | `FORMAT STORE` is offered only after all three memories have been looked at | [Storage rules][store] | Designed |
| P7 | Wiping takes switch 5 and a 10 second hold | Asked | Built |
| P8 | A wipe destroys the store key in the SE052F first, then erases the memories | [Storage rules][store] | Designed |
| P9 | A wipe also covers the W72: its stored keys, its pairing and its power | ["Large" specification](large-spec.md#keys-in-the-w72) | Proposed |
| P10 | Opening the case wipes the storage key, also when unplugged | [FIPS re-check][fips] | Proposed. On 5a an open case erases a small memory and restarts a locked chip; the keys stay |

## Signing and certificates

| # | Requirement | From | State |
| --- | --- | --- | --- |
| C1 | ML-DSA-87 and ML-KEM-1024 as defaults. RSA stays. P-256 and the other curves NIST is retiring stay off | Asked | Built |
| C2 | Every use of a private key needs a press, unless the security officer turns that off for that key | Existing rule | Built |
| C3 | Fast signing through PKCS#11 | Asked | Driver built. Speed on this chip unknown |
| C4 | The screen shows the names and dates in a certificate before it is signed | [Command audit][audit] | Built for the serial commands ([PR 41][pr41]): the first 16 characters of the name, the CA's key, the last day and the start of the new key's code. Signing from a PC still shows only the operation, key number and algorithm |
| C5 | The most important CA key can live in the SE052F, as P-384 or RSA. It can't do ML-DSA | Asked, and [FIPS re-check][fips] | Designed on paper only |
| C6 | Signing with the W72, under rules W1 to W6 of the ["Large" specification](large-spec.md#keys-in-the-w72). Never a root key | Asked | Separate W72 firmware built, for ML-DSA-65. The link to the main chip is not |
| C7 | Self-tests at every start, and an error state that refuses everything | [FIPS re-check][fips] | Built |
| C8 | Self-tests are repeated while the box runs | [FIPS re-check][fips] | Proposed |
| C9 | Backups use AES-256 key wrap. Shares leave the box encrypted for each holder with ML-KEM-1024 | [FIPS re-check][fips] | Built |
| C10 | Threshold signing (M of N): several boxes hold one ML-DSA-87 key, and for example any 3 of 5 sign together | Asked, for the ball board only | Built for this board in [PR 46][pr46], and run on five emulated boxes. 2 to 5 boxes, and room for parts of 8 keys in each |

**C10 is for throwaway keys only, for now.** The method is new and nobody independent has reviewed it, and pending patents on a related one may cover it. Also:

- **A box's part of the key has no backup, but a lost box can be replaced.** At 3 of 5, any 3 of the others give a new box the missing part, with `APPROVE` on all 4. With fewer than 3 left, the key is gone. A key that needs all its boxes can't replace any.
- **Compare the code on the new box's own screen before you press.** Otherwise a hacked computer could slip in its own box and get a real part of the key.
- **Replacing a box doesn't cancel the old one.** If it was stolen, and not only broken, make a new key.
- **Nobody has proved this way of replacing a box.** It departs from the published method ([why](https://github.com/Ziggista/HSM-lol/pull/46)).
- **It fits, but tightly.** It needs no outside memory for its data, and signing uses 101 KB of the 160 KB stack. With it the program takes 841 KB of its 1 MB, and about 17 KB of memory for variables is left for later features.
- A signature should take 7 seconds or more at the firmware's 400 MHz. That is worked out from an emulator's count, not measured.

## Commands on the serial port

**The commands are built, in [PR 41][pr41].** They pass on a PC and on the emulated board, except where the table says otherwise. No board's firmware, family 5a's included, connects them to its serial port yet. The [guide][cli] lists them all.

| # | Requirement | From | State |
| --- | --- | --- | --- |
| S1 | The 25 commands of the audit, which cover the whole CA process | Asked, and [audit][audit] | Built |
| S2 | No wipe and no firmware update over this port. `WZ` and `FU` only say where to do them: the ZEROISE switch, and USB | [Audit][audit] | Built |
| S3 | The clock can be set and read (`CK`). Every certificate needs the date | Asked | Command built. **Keeping the time without power is not:** that waits for the ball board's firmware. Until then, set the clock after each start |
| S4 | ML-DSA-87 certificates of about 7,500 bytes can be stored | [Audit][audit] | Built, for 6 certificates, in parts in the key store. **It doesn't need the 64 MB flash.** The register of issued certificates holds 144 |
| S5 | A log of what the box did, never with a PIN or a share in it | [Audit][audit] | Built. It keeps the newest 240 to 360 entries and isn't signed |
| S6 | **Storage and recovery commands, which the audit doesn't have.** See below | This page | Built for family 5a's storage. `OD` and `AS` have run on a PC only |
| S7 | The box's serial number is shown by `ST`, and PC tools choose a box by it | Asked | Built in `ST` and `mldsa-ca.py`. Not yet in the PKCS#11 driver |

The commands of S6:

| Command | Does | Needs |
| --- | --- | --- |
| `HL` | Shows the state of the key store's copies and the SE052F | Nothing |
| `RP` | Checks every copy and mends what differs | Either PIN |
| `OD` | Opens a refused store, to read only | Officer's PIN and a press |
| `AS` | Accepts an older store, after showing how many changes are lost | Officer's PIN and a press |
| `FS` | Starts an empty store | Officer's PIN if one is set, and a press |

**Still to do for this board:** `HL` has to cover the 64 MB flash as the third copy, and say whether switch 8 is on. Today it only hints at the lock.

## Where this page differs from older ones

**For the ball board, this page counts.**

| Older page says | For this board |
| --- | --- |
| [Architecture][arch]: never turn on HSLV | On for memory port 1 only (E1) |
| [FIPS re-check][fips]: certificate E135 and its register values | Those are for family 5a's chip. Here it is E255 with other values (E3) |
| ["Large" specification](large-spec.md): the box keeps its own count of PIN tries, and checks PIV and OpenPGP PINs itself | Only the SE052F counts, for all PINs (P3) |
| ["Large" guide](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32U5.md#zeroise): no wipe while switch 8 is on | Proposed change (L6) |
| [Command audit][audit]: 25 commands | 5 more for storage and recovery (S6) |

## Compromises

- **Someone with probes on a running box could change its program.** The memory wires are on the outer layers, the firmware is public, and stream encryption doesn't stop changes. M6 limits the harm. Family 5a has no such wires.
- **On an open chip, stored keys aren't secret** from someone holding the box. Use throwaway keys until the chip is closed.
- **No hand repair of the main chip.** It needs hot air, and X-ray to check.
- **The first boards may need a redesign,** because the memory, its speed and the encryption have never run on our board.
- **The assessment claim stays at FIPS 140-3 Level 1, self-assessed.** An opaque, sealed case would bring most of Level 2.

### Potting: to be decided

Ziggista put this off on 1 January 2027, to decide later or by interest. The other way out is going back to the "contained" version, which I read as family 5a, where the program stays inside the chip.

Potting would cover the memory wires. It would also end repairs and debugging, trap the coin cell, and hold in heat. If it is chosen, the DIP switch, both buttons, the screen, the USB ports and the coin cell have to stay reachable, and it should wait for a proven board.

## Before anyone orders

- [x] The memory wire lengths are matched, and that layout passes KiCad's checks
- [ ] Both factories confirm the finest tracks and gaps, and [the layers](../hsm-board-v6/ball/README.md#layers-to-order)
- [ ] The placement preview shows `U1`, `U10`, `U13` and `U14` the right way round
- [ ] The loader, with both drivers and three sources, is built and measured under 48 KB
- [ ] Recommended: the memory runs at speed with stream encryption on ST's [test board](../hsm-board-v6/ball/README.md#recommendation). Ziggista chose on 31 December 2026 to draw first without one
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

- [ ] The program runs from stream-encrypted memory for 24 hours while signing, also when warm
- [ ] One spare chip goes to Closed and back to Open twice with its password
- [ ] One backup is restored on a second box

## Suggested order

1. Loader size with both drivers, because everything else depends on it.
2. The three-copy key store on the SE052F's number and hash.
3. Backup lock and wipe, with L5 and L6 decided.
4. The command line on the serial port, with the battery clock.
5. The W72 link.
6. Threshold signing on real boxes, with its time and stack measured.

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
[cli]: https://github.com/Ziggista/HSM-lol/blob/firmware/docs/SERIAL_CLI.md
[pr46]: https://github.com/ziggista/hsm-lol/pull/46
[pr41]: https://github.com/ziggista/hsm-lol/pull/41
[pr36]: https://github.com/ziggista/hsm-lol/pull/36
[an4230]: https://www.st.com/resource/en/application_note/an4230-stm32-microcontroller-random-number-generation-validation-using-the-nist-statistical-test-suite-stmicroelectronics.pdf
[e255]: https://csrc.nist.gov/projects/cryptographic-module-validation-program/entropy-validations/certificate/255
[m95]: https://www.st.com/resource/en/datasheet/m95p32-i.pdf
[thread]: https://community.st.com/stm32-mcus-products-25/stm32h7s-h7rs-xspi-deadlock-during-noekeon-block-encrypted-psram-access-164163
