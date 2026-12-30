# Firmware for board version 5 (STM32U5A5)

**The firmware is ported and builds for the board, but it has never run on a real STM32.** The whole firmware runs on an emulated processor of the same kind, where it makes keys, signs, survives power cuts and updates itself. USB and everything else that is specific to ST's chip is written and compiled only.

Code: branch [`claude/project-thread-2ddy5e`](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-2ddy5e), with the technical guide in `docs/STM32U5.md`. It starts from the version 3 firmware. The W72 and Bitcoin multisig code is not in it. The older study of the STM32N6 is in [stm32n6-findings.md](stm32n6-findings.md).

## Answers

| Question | Answer |
| --- | --- |
| How does secure boot work? | The chip checks no signatures itself. It can be told to always start at one fixed address, so our own small loader sits there and checks the firmware's signature (ECDSA P-256) |
| Where must that check live? | In the first 64 KB of the chip's internal flash. Those pages are write-protected, and hidden once the loader has finished |
| How is old firmware kept out? | The loader keeps the highest security version it has started, in two pages that the firmware can't reach, and refuses anything lower |
| What does internal flash protect? | Once the chip is locked, the debug port is closed, so by design nothing outside can read or change it. That assumes no costly lab attack. It holds copy C of the keys, the PIN counters and the version log |
| What does the hidden key protect? | It makes the storage key, and no code can read it. **Until the chip is locked it is the same in every STM32U5**, so a release build refuses to store keys on an unlocked chip |
| Rust and USB? | Both supported. `embassy-stm32` 0.6.0 knows this exact chip and its high-speed USB. Its TrustZone option doesn't compile for this chip, so I wrote the flash driver |
| Does threshold signing fit? | In memory, yes for 2 of 3, and for 3 of 5 in its smaller mode. [Its code fits too, with about 27 KB left](#threshold-signing) |

## What carried over

The applets, the cryptography, the store with three copies and the secure chip driver are unchanged. **The earlier estimate missed one thing:** the RP2350 version splits its work between two processor cores, and this chip has one. Start-up, the command loop, USB hand-over and the watchdog were therefore rewritten, not just the pins.

New for this chip: the loader, its signing tool, firmware updates over USB (security officer PIN plus a press of APPROVE), a store layer for flash that takes 16 bytes at a time, and the drivers.

| Size | Used | Room |
| --- | --- | --- |
| Loader | 37 KB | 64 KB |
| Firmware | 644 KB | 824 KB |
| Memory, fixed | 136 KB | 2,496 KB |
| Memory, deepest stack seen in the emulator | 87 KB | |

## Threshold signing

**Corrected on 31 December 2026: its code fits without dropping anything.** An earlier version of this page said it didn't, from adding up two separate programs. Linked together as one signed image, they take 815,920 of the slot's 843,776 bytes.

I ran the threshold work's signer on the emulated processor, built small as it has to be here, with only the 2,348 KB that this firmware leaves free. Every answer matched the PC's.

| Setting | Peak memory | Heaviest step at 160 MHz | Fits? |
| --- | --- | --- | --- |
| 2 of 3 | 823 KB | At least 15 s | Yes |
| 3 of 5, `--small` | 1,265 KB | At least 30 s | Yes |
| 3 of 5, limited to 15 attempts | 1,007 KB | At least 16 s | Yes. The library offers it, our tool doesn't yet |
| 3 of 5, full | 2,703 KB on the threshold branch | | **No**, it ran out |

- **What is left is tight:** about 27 KB, and the commands, share storage and approval prompts for threshold signing still have to go in there.
- **Repeat it:** `stm32u5/threshold/run.sh` on the branch does both measurements.

## What was tested

| Tested | How | Result |
| --- | --- | --- |
| Firmware library, for this board and for version 3 | On a PC | All pass |
| Loader's decisions, with the power cut at every write of an install | On a PC | All pass |
| ML-DSA, P-256, P-384, secp256k1 and RSA keys: make, sign, restart, sign again | Emulated | Pass |
| Power cut at every write while making a key | Emulated | No other key lost |
| Power cut while a wrong PIN is counted | Emulated | An answered try never comes back |
| Any one of the three copies lost, then another | Emulated | Nothing lost |
| Key moved to a second board with 2 of 3 shares | Emulated | Pass |
| Updates: good, foreign, older, damaged, cut short | Emulated | Only the good ones run |

**Not tested at all:** USB on this chip, its flash controller, hidden key, noise source, tamper alarms, both memory-chip buses, the secure chip's wiring, the option bytes, and the loader hiding itself. The emulator has none of ST's hardware, so I made up stand-ins from the data sheets. The secure chip counts as absent there.

## Before a board is locked

Locking closes the debug port for good. Do it only after the bench list in `docs/STM32U5.md` has passed on spare chips.

- **There is no way back to the previous firmware.** A signed release that doesn't work makes a locked board useless, so each one has to run on an open board first.
- **Lock first, then set the PINs.** Locking changes the storage key, so anything stored before is lost.
- **Each owner's board needs its own signing key** in its loader. The test key is shared.
- **No tool locks a board yet**, on purpose.

## Still open

- The optional screen and the NEXT button have no driver for this board.
- USB works at high speed only. A 12 Mbit/s port or hub won't do.
- `mldsa-ca.py` has no update command yet. `stm32u5/image.py split` prints the raw commands.
- I couldn't open ST's data sheet (DS13543), so the leg numbers rest on the board work. The pin functions I checked against ST's pin data in the Rust driver.

## Sources

Read on 30 December 2026: ST's reference manual [RM0456](https://www.st.com/resource/en/reference_manual/rm0456-stm32u5-series-armbased-32bit-mcus-stmicroelectronics.pdf) rev 7, secure boot guide UM3387 rev 3, [AN5347](https://www.st.com/resource/en/application_note/dm00625692-stm32l5-series-trustzone-features-stmicroelectronics.pdf) on TrustZone, and fault list [ES0553](https://www.st.com/resource/en/errata_sheet/es0553-stm32u59xxx-and-stm32u5axxx-device-errata-stmicroelectronics.pdf) rev 6 (excerpts only).
