# RP2354A HSM board, version 3: factory files

**Unbuilt and not ready to order.** KiCad reports no design-rule or electrical errors, nothing unconnected, and a schematic that matches the board. That doesn't prove it works. The firmware should run on ready-made boards first: see the [build plan](../hsm-board-build-plan.md).

Based on [jenschr/RP2354A v1.1](https://github.com/jenschr/RP2354A), commit c6c1781, © 2026 Jens Chr Brynildsen, MIT licence (see `LICENSE`).

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: 2 layers, 63.8 × 34 mm, 1.6 mm thick, with a notch at the USB socket |
| `bom-jlcpcb.csv` | Parts list with JLCPCB part numbers (56 parts, 23 lines) |
| `cpl-jlcpcb.csv` | Part positions |
| `schematic.pdf`, `board-top.png` | For reading and checking |
| `kicad/` | Editable KiCad 9 project |

## What changed from version 2

| Change | Why |
| --- | --- |
| NXP SE052F secure element (U6), fitted | A certified chip (FIPS 140-3 Level 3, certificate 5139) for PIN limits, random numbers and part of the storage key |
| Empty TPM 2.0 position (U7) | Takes a certified ST TPM today, or SEALSQ's post-quantum TPM when it goes on sale |
| Board is 10.8 mm deeper | Room for both chips |
| Notch beside the USB socket | The socket now stands 0.7 mm past the board. On version 2 it sat 0.15 mm behind the edge, which could stop some plugs going fully in |

The storage chips, lights, buttons and their pins are the same as version 2. No circuit on the board depends on either security chip, so the main chip should start with both missing.

## Pin map

This is the only pin map. Firmware should follow it.

| GPIO | Use | Notes |
| --- | --- | --- |
| 0 to 3 | Free | On header J3 |
| 4, 5, 6, 7 | Copy B (U4), SPI0: MISO, CS, SCK, MOSI | 10 kΩ pull-ups on CS, W and HOLD. Don't use quad mode |
| 8 to 11 | Free | On header J3 |
| 12, 13, 14, 15 | Copy A (U3), SPI1: MISO, CS, SCK, MOSI | As copy B |
| 16 | APPROVE button | Connects to ground, so use the internal pull-up |
| 17, 18 | Green light, red light | On when high |
| 19 | Free | On header J4 |
| 20, 21 | SE052F (U6), I2C0: SDA, SCL | 4.7 kΩ pull-ups fitted. Nothing else is on this bus |
| 22 | SE052F reset, active low | 10 kΩ pull-up to the chip's own supply. Pull low for at least 40 µs, otherwise leave as an input. **Never drive it high** |
| 23 to 25 | Free | On header J4 |
| 26, 27 | TPM (U7), I2C1: SDA, SCL | 4.7 kΩ pull-ups, unfitted |
| 28 | TPM reset, active low | 10 kΩ pull-up, unfitted |
| 29 | TPM interrupt, active low | 10 kΩ pull-up, unfitted |

GPIO26 to 29 are free while the TPM position is empty. Every GPIO on a header hole that is listed above as used should be left unconnected there.

## The TPM position takes both chips

I compared ST's [ST33KTPM2X data brief](https://www.st.com/resource/en/data_brief/st33ktpm2x.pdf) (DB5174 Rev 3) with SEALSQ's preliminary [QVault TPM 185 datasheet](https://www.sealsq.com/hubfs/Data%20Sheets/QVaultTPM_185_Datasheet.pdf) (TPR1026A). One position suits both. Every pin that differs:

| Pin | ST33KTPM2X | QVault TPM 185 | On this board |
| --- | --- | --- | --- |
| 3, 4 | Not connected inside | GPIO A, GPIO B | Left open |
| 6 | Selects I2C, needs a pull-down | Not connected inside | 2.2 kΩ to ground (R69) |
| 7 | Physical presence input | GPIO C | Left open |
| 8, 14 | Not connected inside | Power | 3.3 V |
| 9, 23, 32 | Not connected inside | Ground | Ground |
| 27, 28 | Not connected inside | GPIO D | Left open |

Used pins that match: 1 and 22 power, 2 and 16 ground, 17 reset, 18 interrupt, 29 SDA, 30 SCL. The SPI pins (19, 20, 21, 24) also match, and are left open here. Both chips use I2C address 0x2E by default.

To use it, fit U7, C47 (1 µF), C48 and C49 (100 nF), R66 and R67 (4.7 kΩ), R68 and R70 (10 kΩ), and R69 (2.2 kΩ, needed only for the ST chip).

Two cautions:

- SEALSQ's pinout drawing reached me as text with its labels out of order. Pins 29 and 30 follow its statement that it uses the standard TPM pinout. Check the drawing before fitting one.
- The centre pad on the board is 3.1 mm square and ST's chip has a 3.6 mm one. Both makers say this pad isn't connected inside the chip, so this is untidy, not a fault.

## Known limits

- **SE052F centre pad:** I couldn't read its size or connection in NXP's drawing. The board has a 2.1 mm pad tied to ground. Check it against NXP's package drawing (SOT917-7) before ordering.
- **Inductor (L1):** I couldn't read the maker's pad drawing. The board uses two 1.03 × 1.4 mm pads, 0.8 mm apart. Another open project drew [0.8 × 1.6 mm pads, 0.9 mm apart](https://github.com/avwohl/z80replacement/blob/main/hardware/schematic/z80r.pretty/L_Abracon_AOTA-B201610S.kicad_mod) for the same part, so they're close, but this check is still open.
- The storage chips' signals pass under the crystal on the back of the board. The firmware runs them at 10 MHz, in short bursts. I haven't simulated the effect, so check that the clock and USB stay steady on the first boards while the storage chips are busy.
- In `schematic.pdf`, one row of small capacitors is cut off at the top of the page. The KiCad file shows them all.
- Pin headers J2 to J4 and the whole TPM group are left out of both CSV files. Leave the debug header J2 unfitted on boards you give away.
- Part rotations come straight from KiCad. Check them in JLCPCB's preview, especially U3 to U6, U14, D1, D2, J1, L1 and Y1.
