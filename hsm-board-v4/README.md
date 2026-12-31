# RP2354A HSM board, version 4: with a chip that signs ML-DSA itself

**Unbuilt, and not ready to order.** KiCad reports no design-rule or electrical errors, nothing unconnected, and a schematic that matches the board. Nobody has run the new chip yet, so everything about it below comes from NXP's documents.

Version 4 is [version 3](../hsm-board-v3/README.md) plus an NXP MCX W72, and a position for an optional screen and second button. Its secure enclave makes ML-DSA-65 and ML-DSA-87 keys and signs with them without showing the key to the rest of the board. Based on [jenschr/RP2354A v1.1](https://github.com/jenschr/RP2354A), MIT licence.

![Top of the board](board-top.png)

## Decisions

| Question | Answer |
| --- | --- |
| Which W72 | **MCXW727AMFTBT**. The A version has no CAN or radio-location engine, which we don't need. The T at the end means it's supplied in trays; MCXW727AMFTBR is the same chip on a reel |
| Link to the main chip | SPI, on GPIO24 to 27 |
| Loading its firmware | **For now, a debug probe** on the holes in the next row. The wiring also lets the main chip load it over SPI through the W72's built-in boot loader, but that firmware [isn't written yet](../w72-firmware/README.md) |
| Debugging it | Two labelled holes, `DIO` and `CLK`, plus header holes `29` (reset), `3.3` and `GND` |
| USB on the W72 | None is used. NXP's pin table lists no USB pins |
| Security chip (SE052F) | **Kept.** It's still the only certified chip here, and it does the PIN limit, random numbers and half of the storage key. The W72 replaces none of those with anything certified |
| Empty TPM position | **Removed.** Its main purpose was a future chip that signs ML-DSA. The W72 does that and can be bought now. Version 3 keeps the position if SEALSQ's chip turns out better |
| Screen | **Optional.** A 1.14 inch colour screen and a NEXT button, for [checking Bitcoin transactions](../bitcoin-multisig/README.md) before signing. A board used only as a CA works without them. The board didn't need to grow. [Details](#optional-screen-and-second-button) |
| Radio | Not used. No antenna, and its amplifier supply is left open as NXP's data sheet requires |

**Everything version 3 does still works without the W72.** If the chip is missing or its firmware doesn't work out, this is a version 3 board without the TPM position.

## Can its keys be backed up? No

**Treat an ML-DSA key made inside the W72 as impossible to back up.** If that chip dies, the key is gone.

- The enclave has no permanent memory. It hands out each key encrypted so that only that one chip can read it.
- The main chip keeps that encrypted copy in its three-copy storage. This protects against memory faults, but not against losing the W72.
- NXP's manual describes moving keys between two enclaves and loading a plain key, but shows neither for ML-DSA. The firmware thread will try loading one on the first real chip.

So the board offers two kinds of ML-DSA key:

| | Made in the main chip, as in version 3 | Made in the W72 |
| --- | --- | --- |
| 2-of-3 backup | Yes | **No** |
| Key visible to the main firmware while signing | Yes | No |
| Survives a dead board | Yes, restored to another board | No |
| Good for | The root CA | An issuing CA that the root can replace |

This split is my recommendation. Lock the W72 before making real keys: NXP says its derived keys can change when the chip's lifecycle state changes, which would make earlier encrypted copies unreadable.

## Pin map

This is the only pin map for version 4. Firmware should follow it.

| GPIO | Use | Notes |
| --- | --- | --- |
| 0, 1 | Free | On header J3 |
| **2** | Screen backlight | **Low is on.** 10 kΩ to 3.3 V keeps it off until firmware drives it |
| **3** | Screen reset, active low | |
| 4, 5, 6, 7 | Copy B (U4), SPI0: MISO, CS, SCK, MOSI | As version 3 |
| **8, 9, 10, 11** | Screen: data/command, chip select, clock, data | Meant for the chip's PIO block. SPI1 is already shared by copy A and the W72 |
| 12, 13, 14, 15 | Copy A (U3), SPI1: MISO, CS, SCK, MOSI | As version 3 |
| 16, 17, 18 | APPROVE button, green light, red light | As version 3 |
| **19** | NEXT button, to ground | Use the chip's own pull-up |
| 20, 21, 22 | SE052F: SDA, SCL, reset | As version 3. Never drive GPIO22 high |
| **23** | W72 boot select, to PTA4 (pin 10) | 4.7 kΩ to ground. High at reset starts the W72's boot loader |
| **24** | SPI1 MISO, from W72 PTB3 (pin 1) | |
| **25** | SPI1 CS, to W72 PTB0 (pin 46) | |
| **26** | SPI1 SCK, to W72 PTB2 (pin 48) | |
| **27** | SPI1 MOSI, to W72 PTB1 (pin 47) | |
| **28** | W72 ready, from PTC5 (pin 43) | High when ready. 4.7 kΩ to ground |
| **29** | W72 reset, to PTD0 (pin 23), active low | 10 kΩ to 3.3 V. Pull low or leave as an input; **never drive it high** |

Copy A and the W72 share the main chip's SPI1 block on different pins, so firmware must switch between them. Leave used GPIOs unconnected at the header holes. If the screen group isn't fitted, GPIO2, 3, 8 to 11 and 19 are free.

## W72 circuit

Checked against NXP's [data sheet](https://www.nxp.com/docs/en/data-sheet/MCXW72.pdf) (Rev. 5, 28 July 2026): the voltage table on page 12, the pin table on pages 62 to 70, and the unused-pin table on pages 70 to 72.

| W72 pins | Connected to |
| --- | --- |
| 4, 6, 15, 21, 29, 34 (supplies) | 3.3 V, each with its own capacitor |
| 16 and 41 (core) | Each other, with 4.7 µF, 1 µF and 100 nF. The chip makes this supply itself |
| 22 (VDD_SYS) | 4.7 µF only. The chip raises it to 2.5 V to burn fuses, so nothing else may connect |
| 19, 49 | Ground |
| 20 (DC-DC output) | Open. **Firmware must never start the DC-DC converter** |
| 24 (NMI) | 10 kΩ to 3.3 V |
| 25 (tamper input) | The `CASE` hole, for a future case-open switch |
| 32, 33 (32 MHz crystal) | An empty crystal position, Y2. The firmware uses the internal clock. Only a real chip can confirm that the enclave runs without the crystal |
| 35, 36 (radio) | Open. **Firmware must never start the radio** |

The chip's pads, mask and solder paste follow NXP's [SOT619-17(D) drawing](https://www.nxp.com/docs/en/package-information/SOT619-17(D).pdf), pages 4 to 6.

## Optional screen and second button

| | |
| --- | --- |
| Screen | EastRising ER-TFT1.14-2, 240 × 135, ST7789, [US$3.27](https://www.buydisplay.com/1-14-inch-tft-lcd-display-ips-panel-screen-135x240-for-smart-watch). Order it without its connector |
| Ribbon connector J5 | [Molex 5034800800](https://jlcpcb.com/partdetail/C293338), 1 mm high. It has contacts on both faces, so the ribbon connects whichever way its contacts face |
| Backlight | Transistor Q1 and 22 Ω (R81), about 14 mA |
| NEXT button SW4 | Same part as APPROVE, just below it |
| Not fitting it | Use the two `-no-screen` files. They leave out J5, Q1, R80, R81, C80 and SW4 |

**Where it goes:** flat over the lower left of the board, on 1.5 mm foam tape, with the ribbon folded underneath from the right. The panel covers 31 × 17.6 mm, from 5.8 mm to 36.8 mm in from the left edge. It ends about 3.1 mm above the board, and the case has 3.6 mm.

**Fitting it by hand:**

1. Do the first power-up checks first. The panel covers header holes `3.3`, `VIN` and `19` to `23`.
2. Don't solder pins into those seven holes.
3. Stick 1.5 mm insulating foam tape on the board, clear of J5 and the ribbon's path. The back of the panel may be metal, so nothing on the board should touch it.
4. Flip J5's black bar up, push the ribbon in from the right, and close the bar. Do this with the panel turned over to the right of the board.
5. Fold the panel over to the left onto the foam and peel off its film.

**Checked against drawings only:** the ribbon length and pin order come from the [screen's data sheet](https://download.mikroe.com/documents/datasheets/ER-TFT1.14-2_datasheet.pdf) (page 6), and J5's pads from [Molex's drawing](https://www.farnell.com/cad/4812862.pdf). Try one real screen before a batch. Firmware may need to turn the picture by 180°.

## Files

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: 2 layers, 63.8 × 38 mm, 1.6 mm, with a notch at the USB socket. The same board with or without the screen |
| `bom-jlcpcb.csv`, `cpl-jlcpcb.csv` | With the screen parts: 77 parts in 28 lines, and their positions. The screen itself isn't in them |
| `bom-jlcpcb-no-screen.csv`, `cpl-jlcpcb-no-screen.csv` | For CA-only boards: 71 parts in 25 lines |
| `schematic.pdf`, `board-top.png` | For reading |
| `kicad/` | Editable KiCad 9 project |
| `case/` | Version 3's case, 4 mm deeper. For the screen, print `lid-screen.stl` and `next-button.stl` as well as the base and APPROVE button, and glue a 28.2 × 17 × 1 mm clear acrylic sheet inside the window. Otherwise print `lid.stl`. A computer check found no overlaps; not printed. It has no switch for `CASE` yet. [Printing steps](../hsm-case/README.md) are the same |
| `scripts/` | How version 4 was made from version 3. The `screen_` scripts and `pathfind.c` then add the screen. They also need `k.py`, `gen_sch.py` and `gen3_sch.py` from `hsm-tools/` |

The layout from before the screen is in git at commit `4568689`.

The board is 4 mm deeper than version 3. The two lower screw holes moved with the edge, so the version 3 case doesn't fit.

## Buying the W72

Checked 30 December 2026:

| Seller | Price each | Stock |
| --- | --- | --- |
| [JLCPCB, C49310187](https://jlcpcb.com/partdetail/C49310187) | US$6.91 for 1, US$6.66 at 30 | **3** |
| [DigiKey, reel version](https://www.digikey.com/en/products/detail/nxp-usa-inc/MCXW727AMFTBR/26918284) | US$8.60 for 1, US$7.45 at 10, US$7.06 at 25 | 1,833 |

JLCPCB can fit it with its cheaper Economic service, but doesn't hold enough for five boards. The ways round that are its pre-order or sourcing service, a factory that buys from DigiKey, or fitting the chip at home with hot air. The chip's centre pad is hidden, so an iron alone won't do.

## Cost at both makers

Estimates from 30 December 2026, in Australian dollars, before shipping, GST and cases:

| | 5 boards | 20 boards | 50 boards |
| --- | --- | --- | --- |
| **JLCPCB, no screen** | 315 | 860 | 1,980 |
| **JLCPCB, with screen** | 360 | 995 | 2,290 |
| **PCBWay, no screen** | 340 | 1,140 | 2,290 |
| **PCBWay, with screen** | 380 | 1,290 | 2,615 |

**JLCPCB is cheaper at every size.** The screen adds about A$9 a board at 5, A$7 at 20 and A$6 at 50.

How the figures are made, in US dollars:

| | 5 | 20 | 50 |
| --- | --- | --- | --- |
| Boards and assembly at PCBWay, no screen | 5 + 88 | 29 + 247 | 40 + 303 |
| Boards and assembly at PCBWay, with screen | 5 + 88 | 29 + 259 | 40 + 316 |
| W72 chips, with spares (6, 21, 53) | 41 | 145 | 359 |
| Screen panels, with spares | 20 | 67 | 159 |
| J5, Q1, SW4 and small parts, with spares | 5 | 17 | 39 |

- **PCBWay's** board and assembly prices come from its [public calculator](https://www.pcbway.com/orderonline.aspx). It prices parts only after you upload files, so both makers use the same parts figures.
- **JLCPCB's** are version 3's [estimate](../hsm-board-build-plan.md#cost) plus the new parts and US$3 for each non-standard one. It has no public calculator for assembly that I could use without signing in.
- **The other parts** are version 3's figures: US$87, US$320 and US$784.
- **The W72** is at JLCPCB's price, though it has only 3. DigiKey's price adds A$16 to A$32 a run.
- **Screens** are at buydisplay.com's price, ordered separately and fitted at home. Their shipping is extra.
- An X-ray of the W72, if a maker charges for one, is extra. PCBWay's prices use its default finish, JLCPCB's use gold.

## First power-up

Follow [version 3's steps](../hsm-board-v3/README.md#first-power-up-what-to-measure), then measure these with the black probe on `GND`:

| Point | Expect |
| --- | --- |
| C53, the end nearest U8 | 1.0 to 1.15 V |
| C57, the end nearest U8 | 1.71 to 1.98 V |
| Header hole `29` | About 3.3 V. If it's low, the W72 is held in reset |

## Before ordering

- [ ] The W72 firmware runs on a real chip, on NXP's FRDM-MCXW72 board or on the first board of this version.
- [ ] You have a debug probe for loading the W72.
- [ ] A way to get enough W72 chips is settled.
- [ ] The storage chips (C22396240) are in stock. JLCPCB had 95 on 30 December, too few for a 50 run.
- [ ] **The W72's angle is checked in JLCPCB's preview.** Pin 1 is at the corner by the small triangle. JLCPCB has no published footprint for this chip, so I couldn't check its angle as was done for the version 3 parts. The file uses KiCad's angle, and the SE052F needed a quarter turn.
- [ ] **The angles of J5 and Q1 are checked in JLCPCB's preview**, if you fit the screen parts. J5's opening faces right, towards the SE052F.
- [ ] One real screen has been tried in J5 before a batch.
- [x] NXP's own hardware design guide for the W72 (UG10273) is compared with this circuit. The [package and footprint](../w72-package-drawing.md) are confirmed, and the [power, crystal and radio wiring](../w72-circuit-check.md) agrees with NXP's, apart from a 0.1 µF capacitor missing on pin 22. NXP's own board has one, and rev C now does too. Both checks were made on rev C, which wires the chip the same way.
- [ ] The ground holes and solder paste under the W72 are compared with NXP's guide. That was done for rev C only, where the holes were moved out of the paste. This version's 16 holes were placed before the guide was read. See the [package check](../w72-package-drawing.md#ground-holes-under-the-chip).

## Known limits

- No certification covers the W72's ML-DSA functions, as far as NXP's pages say.
- Two back-layer supply tracks run under or beside the W72 and split the ground there. At this chip's low speed I expect no trouble, but I haven't simulated it.
- Fitting the screen's tracks took copy B's data tracks along a longer way and cut the ground up more in the upper left. KiCad finds everything connected. Start both storage chips at a low speed, such as 10 MHz.
- The screen's data sheet gives 3.3 V as its highest normal supply, and the board's supply is 3.3 V. Its damage limit is 4.6 V.
- The case window is easier to break into than solid plastic. Seal the acrylic with glue that shows marks if it's lifted.
- Version 3's [known limits](../hsm-board-v3/README.md#known-limits) also apply, except those about the TPM.
