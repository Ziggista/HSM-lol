# RP2354A HSM board, version 3: factory files

**Unbuilt and not ready to order.** These boards will be the first hardware the firmware runs on. KiCad reports no design-rule or electrical errors, nothing unconnected, and a schematic that matches the board. That doesn't prove it works. Read the [build plan](../hsm-board-build-plan.md).

Based on [jenschr/RP2354A v1.1](https://github.com/jenschr/RP2354A), commit c6c1781, © 2026 Jens Chr Brynildsen, MIT licence (see `LICENSE`).

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: 2 layers, 63.8 × 34 mm, 1.6 mm thick, with a notch at the USB socket |
| `bom-jlcpcb.csv` | Parts list with JLCPCB part numbers (56 parts, 23 lines) |
| `cpl-jlcpcb.csv` | Part positions |
| `schematic.pdf`, `board-top.png` | For reading and checking |
| `kicad/` | Editable KiCad 9 project, with the U6 and L1 footprints in `hsm.pretty` |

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

- SEALSQ's pinout drawing (datasheet page 4) has been read in a browser, and its power, ground, data, reset and interrupt pins match this board. Glance at the final datasheet before fitting one.
- The centre pad on the board is 3.1 mm square and ST's chip has a 3.6 mm one. Both makers say this pad isn't connected inside the chip, so this is untidy, not a fault.

## First power-up: what to measure

Every point is a labelled hole along the board's long edges, so you don't need to touch the small parts. **The resistance limits are my rules of thumb, not measured values.** Write down the readings for all five boards: one that differs a lot from the others is suspect.

### 1. Unplugged

Set the meter to resistance, with the black probe on `GND`. Readings may climb for a few seconds while capacitors charge.

| Red probe on | What it checks | Short | Go ahead |
| --- | --- | --- | --- |
| `VIN` | 5 V after the fuse | Under 10 Ω | Over 1 kΩ |
| `3.3` | Main supply | Under 10 Ω | Over 100 Ω |
| `1.1` | Main chip's core supply | Under 2 Ω | Over 20 Ω |
| `3.3`, with black on `1.1` | The two supplies touching | Under 10 Ω | Over 100 Ω |
| `VIN`, with black on `3.3` | The regulator bridged | Under 10 Ω | Over 1 kΩ |

If a reading falls between the two, swap the probes, compare the other boards, and look for solder bridges before plugging in. The core supply can read low on a healthy chip, so compare it between boards.

### 2. Plugged in

Use a USB hub or charger you don't mind losing. Black probe on `GND`:

| Point | Expect | Unplug if |
| --- | --- | --- |
| `VIN` | 4.5 to 5.25 V | Under 4.3 V: something is drawing too much, or the fuse has tripped |
| `3.3` | 3.2 to 3.4 V | Outside 3.1 to 3.5 V |
| `1.1` | 1.05 to 1.15 V | Over 1.2 V. If it's zero, suspect L1 or the main chip |

Nothing should feel hot after 30 seconds. A USB power meter, if you have one, should show well under 100 mA.

### 3. First sign of life

A new board has no firmware, so it should appear as a drive called `RP2350` as soon as it's plugged into a computer. If it doesn't, hold `USBDEV1` while plugging in.

| What you see | Look at first |
| --- | --- |
| All three voltages right, no drive | Another cable, then the crystal (Y1), then the USB socket and U5 |
| `VIN` right, `3.3` missing | U2 |
| `3.3` right, `1.1` missing | L1, then the main chip |

### 4. Make faults easier to find

None of these changes the board:

- **Solder the 3-pin debug header (J2) on boards 1 and 2 only.** With a debug probe, you can then load and pause firmware even if USB isn't working.
- **Use GPIO0 for a text log.** GPIO0 and 1 are free and can be the chip's first serial port. A bench build that prints its progress there separates a USB fault from a firmware crash. This needs a small firmware change.
- **Start without the case**, and keep at least one board bare.
- **A missing SE052F doesn't stop testing.** Everything except the secure chip can be tested without it.

## Known limits

- **Security chip (U6) and inductor (L1) pads follow the makers' drawings.** Both drawings were read in a browser on 30 December 2026: [NXP SOT917-7](https://www.nxp.com/docs/en/package-information/SOT917-7.pdf), pages 4 to 6, and Abracon AOTA-B201610S3R3-101-T revision A. U6 has a 2.5 mm square centre pad and 0.27 × 0.9 mm contacts. L1 has two 1.0 × 1.6 mm pads with a 1.0 mm gap.
- **L1's dot goes on the 1.1 V side**, next to the small printed circle. The "+" by the dot in the inductor drawings only shows the current direction used for that picture. Figure 26 on page 412 of [Raspberry Pi's datasheet](https://pip-assets.raspberrypi.com/categories/1214-rp2350/documents/RP-008373-DS-4-rp2350-datasheet.pdf#page=412), viewed in a browser on 30 December 2026, shows the mark at the output (1.1 V) end.
- The storage chips' signals pass under the crystal on the back of the board. The firmware runs them at 10 MHz, in short bursts. I haven't simulated the effect, so check that the clock and USB stay steady on the first boards while the storage chips are busy.
- Pin headers J2 to J4 and the whole TPM group are left out of both CSV files. Leave the debug header J2 unfitted on boards you give away.
- **Part angles are set for JLCPCB, so `cpl-jlcpcb.csv` differs from KiCad.** I compared JLCPCB's own library footprints with the board, pad by pad. U2 to U6 needed a quarter turn, and the USB socket's position moved 1.57 mm because JLCPCB measures from a different point. With those changes, every polarised part's pads line up within 0.21 mm. Another factory may need KiCad's own angles.
- **The crystal isn't Raspberry Pi's approved one.** That part, Abracon ABM8-272-T3, was sold out at JLCPCB on 30 December 2026, so the parts list uses CF4012M00010001. Its listed ratings fit, but I couldn't open its datasheet. The [build plan](../hsm-board-build-plan.md#parts-to-check-on-the-day) says how to switch back.
- **Check L1 yourself in JLCPCB's preview.** Its library marks two different ends of this part. I turned it so the printed dot in that library lands on the 1.1 V end, but only the preview or a factory photo can confirm it.

## What only an order or a real board can settle

Everything that could be checked from files has been. These are left:

| Open item | Settled by |
| --- | --- |
| Stock on the day, final price and the security chip's lead time | A signed-in JLCPCB quote |
| JLCPCB's own file review, and part placement | Its preview and "Confirm Parts Placement". Look at L1 first |
| Whether the board starts with the replacement crystal, and its 3.3 V and 1.1 V supplies | The first power-up readings above |
| USB and clock staying steady while the storage chips are busy | A long storage check on a real board |
| The security chip answering and its bus keys being changed | A real board with U6 fitted |
| The APPROVE button, lights and USB plug fitting the case | One printed case |
| Locking, and updates on a locked board | Board 3, last of all |
