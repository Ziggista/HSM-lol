# Post-quantum chips: packages, pins and what fits a daughter board

Written 31 December 2026 for the plug-in daughter boards on "Large". This is the chip side only. The main-board socket, the daughter board drawings and the quotes are done in the board design work.

Read from each maker's data sheet or data brief on the day. Nothing was measured. Where a data sheet is behind a sign-in or doesn't exist, it says so.

## Short answer

> **Decision, 31 December 2026:** Ziggista has ruled out the ST TPM (ST33KTPM2X and its family) for "Large". None are to be bought. What this document says about that chip is kept as a record only.

- **One 32-pad daughter board covers five or six chips.** ST, Infineon and SEALSQ all use the same 5 x 5 mm, 32-pad package with the TPM industry pin layout. Power, ground, I2C, SPI, reset and interrupt land on the same pads. Only one pad (pad 6) is treated differently, and a solder jumper deals with it.
- **A second daughter board is needed for the NXP MCX W72** (48 pads, 7 x 7 mm). It is a small computer of its own, so its board carries a few support parts and a programming header.
- **One chip is to be bought today:** the MCX W72 for the 48-pad board. The ST chip for the 32-pad board is ruled out, and every other 32-pad chip is samples only, so the 32-pad boards are for SEALSQ or Infineon chips later.
- The remaining candidates are either ball-grid parts with unpublished pins, or better bought as a ready-made board.

## Every candidate

| Chip | Package | Body | Pad pitch | Supply | Link to host | Hand solderable | Buy now |
|---|---|---|---|---|---|---|---|
| ST ST33KTPM2X | UFQFPN32, pad underneath | 5 x 5 x 0.55 mm | 0.5 mm | 1.62 to 3.6 V | I2C to 1 MHz or SPI to 48 MHz | Yes, with hot air or a fine tip and flux | Yes |
| ST ST33KTPM2I | Same, or 24-ball WLCSP | 5 x 5 mm | 0.5 mm | 1.62 to 3.6 V | Same | 32-pad yes, 24-ball no | 24-ball only in stock |
| Infineon SLB 9672 / 9673 | PG-UQFN-32 | 5 x 5 mm | 0.5 mm | 1.8 or 3.3 V | SPI (9672) or I2C (9673) | Yes | Yes, but no ML-DSA |
| Infineon SLB 9678 | Said to match the 9672 and 9673 pins | 5 x 5 mm | 0.5 mm | Not published | SPI or I2C | Yes | No, samples |
| SEALSQ QVault TPM 185 | QFN32 | 5 x 5 x 0.85 mm | 0.5 mm | 1.62 to 3.6 V | I2C to 1 Mbit/s or SPI to 33 MHz, found automatically | Yes | No, samples |
| SEALSQ QS7001 | QFN32, "TPM compliant pinout" | 5 x 5 mm | 0.5 mm | 1.62 to 3.6 V | I2C or SPI | Yes | No, kit by enquiry |
| SEALSQ VaultIC409 | QFN32 | 5 x 5 mm | Pin list not published | 1.62 to 3.6 V | I2C or SPI, found automatically | Yes | No, mid 2027 |
| Nuvoton NPCT8xx | QFN32, said to match NPCT75x | Not read | Not read | 1.8 or 3.3 V | I2C or SPI | Yes | No, samples |
| NXP MCX W72 | 48 HVQFN, pad underneath | 7 x 7 x 0.85 mm | 0.5 mm | 1.71 to 3.6 V | SPI, I2C or UART, by our firmware | Yes, same skill as above | Yes |
| NXP MCX N947T | 100-leg HLQFP, 172-leg HDQFP, 184-ball VFBGA, 123-ball WLCSP | 14 x 14, 16 x 16, 9 x 9, 4.95 x 4.4 mm | 0.5, 0.65, 0.5, 0.4 mm | Up to 3.6 V | Any | Leg versions yes, ball versions no | Yes |
| Microchip MEC1753B | 144-ball or 176-ball WFBGA | 176-ball is 10 x 10 mm | 0.65 mm | Data sheet behind sign-in | Any | No, needs BGA gear | Yes |
| Baochip-1x | Wafer-level ball package | Not read | Not read | Not read | Any | No | Board yes |
| Dyber QuantaSE | QFN-20 claimed | 5 x 5 mm claimed | No data sheet | No data sheet | I2C or SPI claimed | Unknown | Unverified |
| ICTK G5N, Goodix GSE30, Microchip TS1800 | Not published | | | | | | No |

## The shared 32-pad board

Pad numbers as each data sheet gives them. "nc" means not connected inside the chip.

| Pad | ST33KTPM2X | Infineon SLB 9672 / 9673 | SEALSQ QVault TPM 185 | SEALSQ QS7001 | Wire the daughter board to |
|---|---|---|---|---|---|
| 1 | Supply | Supply | Supply | Supply | 3.3 V |
| 2 | Ground | Ground | Ground | Ground | Ground |
| 3, 4 | nc | Spare inputs/outputs | Spare inputs/outputs | Spare inputs/outputs | Test pads |
| 5 | nc | nc | nc | nc | Nothing |
| 6 | Pull down to choose I2C | Must float | nc | nc | Resistor to ground through a solder jumper |
| 7 | Physical presence input | Spare input/output | Spare input/output | Spare input/output | Test pad or a spare socket pin |
| 8 | nc | nc or supply | Supply | Supply | 3.3 V |
| 9 | nc | Ground | Ground | Ground | Ground |
| 10 to 13, 15 | nc | nc | nc | Debug port on development chips | Test pads |
| 14 | nc | Supply | Supply | Supply | 3.3 V |
| 16 | Ground | nc or ground | Ground | Ground | Ground |
| 17 | Reset, active low | Reset | Reset | Reset | Socket reset pin, with a pull-up |
| 18 | Interrupt, open drain | Interrupt | Interrupt | Spare input/output | Socket interrupt pin, with a pull-up |
| 19 | SPI clock | SPI clock (9672), must float (9673) | SPI clock | SPI clock | Socket SPI clock |
| 20 | SPI select | SPI select | SPI select | SPI select | Socket SPI select |
| 21 | SPI data in | SPI data in (9672), must float (9673) | SPI data in | SPI data in | Socket SPI data to chip |
| 22 | Supply | Supply | Supply | Supply | 3.3 V |
| 23 | nc | Ground | Ground | Ground | Ground |
| 24 | SPI data out | SPI data out (9672), must float (9673) | SPI data out | SPI data out | Socket SPI data from chip |
| 25 to 28, 31 | nc | nc | nc, or a spare input/output on 27 and 28 | Same | Nothing |
| 29 | I2C data | I2C data (9673) | I2C data | I2C data | Socket I2C data |
| 30 | I2C clock | I2C clock (9673) | I2C clock | I2C clock | Socket I2C clock |
| 32 | nc | Ground | Ground | Ground | Ground |
| Centre pad | nc | Ground | Floating, ground suggested | Floating, ground suggested | Ground |

Notes for the drawing:

- A 100 nF capacitor at each supply pad (1, 8, 14, 22).
- Pad 6 is the only clash. ST needs it pulled down to talk I2C. Infineon says it must float. So: a resistor to ground with a solder jumper, closed for ST and open for the others.
- The Infineon SLB 9673 says pads 19, 21 and 24 must float. That chip has no ML-DSA, so it isn't a target. If one is ever fitted, the SPI wires need cutting or series jumpers.
- The TPMs and the SE052F can share the I2C wires. The TPMs answer at address 0x2E, the SE052F at 0x48 and the screen at 0x3C.
- In I2C mode the board needs only two new wires from the main chip: reset and interrupt. SPI adds four more.

Not confirmed: Infineon's pad 8 (its drawing shows one pad as "nc or supply" and I read it as pad 8), the SLB 9678's own data sheet (not public), the VaultIC409 pin list, and Nuvoton's pin list.

## The MCX W72 board

- 48 pads at 0.5 mm, 7 x 7 mm, ground pad underneath. NXP package drawing SOT619-17(DD).
- It needs what board version 4 already gives it: its crystal, the coil and capacitors for its built-in regulator, and a programming header. The version 4 drawing is the pattern to copy.
- It has no USB pins. The host talks to it over SPI, I2C or a serial line, whichever our firmware uses.
- NXP's hardware guide for it is behind a sign-in and hasn't been compared with our drawing.

## What a common socket has to carry

Enough for every board above: 3.3 V, ground, I2C data and clock, SPI clock, select, data in and data out, reset, interrupt, and one spare. That is 11 signals, so a 2 x 6 pin header at 2.54 mm fits, and it is easy to solder by hand.

## Not worth a daughter board now

- **Microchip MEC1753B.** Ball-grid only, pin list and key sizes behind a sign-in. It is a laptop controller with about 150 pins, so the board would be a project of its own.
- **NXP MCX N947T.** Its ML-DSA is only in the start-up code today. If wanted for trials, the ready-made FRDM-MCXN947T board is about A$37.
- **Baochip-1x.** Buy the US$12 Dabao board, which already has header pins.
- **Dyber, ICTK, Goodix, TS1800.** No data sheet to draw from.

## What to buy, with spares

For 8 main boards. Prices read on 30 and 31 December 2026.

| Item | Need | Suggest | Where | About |
|---|---|---|---|---|
| ST33KTPM2X32DKJ1 | 0 | None, ruled out | | |
| MCXW727AMFTBR | 8 | 12 | DigiKey, US$8.11 for one | US$97 |
| 32-pad daughter boards, bare | 8 | 20 | With the main board order | Quoted with the boards |
| 48-pad daughter boards, bare | 8 | 15 | With the main board order | Quoted with the boards |

The extra 32-pad boards are for the SEALSQ and Infineon chips when samples can be had.

**Changed later on 31 December 2026: hold off buying 16 ST chips.** The upgrade firmware looks out of reach for one person at the moment (see below), so I now suggest three chips, enough to prove the daughter board and ordinary TPM work, and the rest only once the firmware question is answered. Bare boards cost little, so the spare boards stay.

What changed:

- EnactTrust's TPM Updater is priced by volume for companies. Its pricing page lists the post-quantum update under the paid offline product; a figure of US$10,000 to start was read from that page in another lookup, which my own read of the page didn't show.
- EnactTrust also has a free tool on GitHub (EnactTrust/enact). Its example shows an Infineon SLB 9672 being updated. Nothing on that page says it carries ST's post-quantum update, so that is untested.
- ST's newer chip, the ST33KTPMXQ, is said to ship with the post-quantum algorithms. I found no ST product page, no data brief and no shop listing for it, so its package, sizes and price are unknown. If it keeps the family's 32-pad package it would drop onto the same daughter board, but that is a guess.

Compromises:

- The ST chip does no ML-DSA until it gets the upgrade firmware, and whether one person can get that is still an open question for EnactTrust or ST.
- element14 lists two ST part numbers, ending DKJ1 (in stock) and DKG9 (from 7 February 2027). I couldn't find what differs between them beyond the factory settings, so that should be asked before buying 16.
- The W72's keys can't be backed up.

## Sources

- ST data brief DB5174 (ST33KTPM2X) and DB5172 (ST33KTPM2I), and ST's FIPS security policy pin table
- Infineon SLB 9672 and SLB 9673 data sheets, 7 January 2026 editions
- SEALSQ QVault TPM 185 data sheet TPR1026A, QS7001 summary data sheet of 15 September 2026, VaultIC409 page
- NXP MCX W72 data sheet Rev. 5, MCX N T data sheet, package pages SOT2172-1 and SOT1940-1
- Microchip MEC175x data brief and MicrochipDirect listing
