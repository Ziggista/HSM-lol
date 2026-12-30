# STM32U5A5 HSM board, version 5

**Unbuilt, and not ready to order.** The board is fully laid out, and KiCad reports no electrical or layout errors, nothing unconnected, and a schematic that matches the board. No firmware has run on this chip yet, and nobody has built this design.

Version 5 replaces the main chip with ST's **STM32U5A5RJT6Q**: 2.5 MB of memory in place of 520 KB, 4 MB of flash inside the chip, and high-speed USB. Everything the brief asked for fits, with 18 pins to spare.

![Top of the board](board-top.png)

## Decisions

| Question | Answer |
| --- | --- |
| Main chip | STM32U5A5RJT6Q, 64 legs, chosen by Ziggista on 30 December 2026. [Why not the N6 or G7](#why-this-chip) |
| Storage | Three copies, as before. Copies A and B are in two M95P08 chips on separate buses. Copy C is in the main chip's own flash |
| Security chip | SE052F kept, for the PIN limit, random numbers and half of the storage key |
| W72 signing chip from version 4 | **Removed.** Its keys can't be backed up |
| Screen and NEXT button | Optional, same parts and place as version 4. The screen was meant mainly for checking Bitcoin payments, which is now shelved, so **build without it** unless that changes. Its empty places cost nothing |
| Board | Same 63.8 × 38 mm outline as version 4, but **four layers**. Parts on top only |
| Case | [Version 4's case](../hsm-board-v4/README.md) fits unchanged. Only checked by computer |
| Loading firmware | Hold `BOOT` while plugging in USB. ST's built-in loader answers. This works only until the chip is locked, and `BOOT` is inside the case |
| RP2354 header rows | Removed. One row of six debug holes replaces them |

## What it doesn't solve

- **ML-DSA still runs as ordinary software**, so a key is in the chip's memory while it signs. This chip has no ML-DSA hardware.
- **It isn't faster.** The clock is 160 MHz. The [chip review](../review/rev5-stm32n6-review.md) estimates at least 13 s for 2-of-3 threshold signing, and 3-of-5 fits only in its smaller mode.
- **It has no certification as a product.** The SE052F is the only certified part.

## Pin map

The firmware work agreed to this map. The legs were checked twice: against [ST's data sheet](https://www.st.com/resource/en/datasheet/stm32u5a5rj.pdf) (DS13543 Rev 3) and against KiCad's symbol.

| Use | Pins (leg) |
| --- | --- |
| Copy A (U3), SPI2 | PB10 clock (27), PC2 MISO (10), PC3 MOSI (11), PC0 select (8) |
| Copy B (U4), SPI3 | PC10 clock (51), PC11 MISO (52), PC12 MOSI (53), PD2 select (54) |
| SE052F (U6), I2C2 | PB13 SCL (34), PB14 SDA (35), PC6 reset (37). **Never drive PC6 high** |
| Screen, SPI1 | PA5 clock (21), PA7 data (23), PA4 select (20), PA6 data/command (22), PB0 reset (24), PB1 backlight (25), low is on |
| APPROVE, NEXT | PC1 (9), PA1 (15). They pull to ground, so use the chip's pull-ups |
| Green and red lights | PA2 (16), PA3 (17). Low is on |
| Case switch | PC13, tamper input 1 (2), on the `CASE` hole |
| USB | PA11 D− (44), PA12 D+ (45) |
| 16 MHz crystal | PH0 (5), PH1 (6). USB needs it. There's no 32 kHz crystal |
| Debug holes | `3V3`, `DIO` PA13 (46), `CLK` PA14 (49), `RST` (7), `SWO` PB3 (55), `GND` |
| Loader button | PH3 (60) to 3.3 V, 10 kΩ to ground |

Firmware must switch off the USB-C dead-battery function (`UCPD_DBDIS`) before it uses PB14.

## Power

One 3.3 V supply feeds everything. The chip makes its own core supply (`VDD11`) with L1, so each supply leg has its own capacitor, as [ST's hardware guide](https://www.st.com/resource/en/application_note/an5373-getting-started-with-stm32u5-mcu-hardware-development-stmicroelectronics.pdf) (AN5373 Rev 7) asks. The second layer is solid ground and the third is 3.3 V.

I went through the headings of [ST's fault list for this chip](https://www.st.com/resource/en/errata_sheet/es0553-stm32u59xxx-and-stm32u5axxx-device-errata-stmicroelectronics.pdf) (ES0553 Rev 6) and found nothing that changes the board. Two entries matter to firmware: a debugger can cause false tamper alarms on an unlocked chip (2.14.5), and the tamper flag can set after tamper is switched off (2.14.3).

## Cost at both makers

Estimates from 30 December 2026, in Australian dollars, before shipping, GST and cases. Both use gold finish.

| | 5 boards | 20 boards | 50 boards |
| --- | --- | --- | --- |
| **JLCPCB, no screen** | 445 | 1,340 | 3,145 |
| **JLCPCB, with screen** | 485 | 1,475 | 3,455 |
| **PCBWay, no screen** | 535 | 1,455 | 2,825 |
| **PCBWay, with screen** | 575 | 1,600 | 3,150 |

**JLCPCB is cheaper for 5 and 20. PCBWay is cheaper for 50**, because the main chip is over half of JLCPCB's price at that size and JLCPCB's price for it is higher. If JLCPCB could get the chip at Mouser's price, a 50 run without screens would drop to about A$2,480 and JLCPCB would win at every size.

How the figures are made, in US dollars:

| | 5 | 20 | 50 |
| --- | --- | --- | --- |
| JLCPCB boards, from its [quote page](https://cart.jlcpcb.com/quote) | 25 | 49 | 59 |
| JLCPCB assembly, from its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price), no screen / with | 51 / 54 | 64 / 68 | 99 / 104 |
| PCBWay boards, from its [calculator](https://www.pcbway.com/orderonline.aspx) | 62 | 101 | 120 |
| PCBWay assembly, no screen / with | 88 / 88 | 225 / 236 | 265 / 277 |
| Main chips with spares (6, 21, 53), JLCPCB pre-order at 21.98 | 132 | 462 | 1,165 |
| Main chips with spares, Mouser's price (used for PCBWay) | 117 | 324 | 732 |
| SE052F with spares, at JLCPCB's 7.97 | 48 | 167 | 422 |
| Other parts (estimate) | 32 | 127 | 296 |
| Screens and their parts, with spares | 25 | 84 | 198 |

- **Other parts** are version 3's estimate with its main chip taken out. PCBWay prices parts only after you upload files.
- **JLCPCB's 21.98** is its pre-order price for one. It may be lower for more.
- US$1 is taken as A$1.54, as in the earlier versions.

## Getting the main chip

Checked on live shop pages, 30 December 2026:

| Seller | Stock | Price each, US$ |
| --- | --- | --- |
| [Mouser](https://www.mouser.com/c/?q=STM32U5A5RJT6Q) | **1,247** | 19.52 for 1, 15.45 at 10, 13.82 at 25, 13.31 at 100 |
| ST's own shop | In stock | The same |
| [JLCPCB, C22452348](https://jlcpcb.com/partdetail/C22452348) | **None.** Pre-order, about 9 days | 21.98 |

JLCPCB fits only parts in its own warehouse, so the chip has to be pre-ordered there first. PCBWay buys from distributors. The chip has visible legs, so it can also be soldered at home with an iron and flux.

The SE052F is pre-order only at JLCPCB as well, and it had 195 of the storage chips, enough for 50 boards.

## Files

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: **4 layers**, 63.8 × 38 mm, 1.6 mm. Order: `F_Cu`, `In1_Cu`, `In2_Cu`, `B_Cu` |
| `bom-jlcpcb.csv`, `cpl-jlcpcb.csv` | With the screen parts: 54 parts in 26 lines |
| `bom-jlcpcb-no-screen.csv`, `cpl-jlcpcb-no-screen.csv` | Without: 48 parts in 23 lines |
| `schematic.pdf`, `board-top.png` | For reading |
| `kicad/` | Editable KiCad 9 project |
| `case/` | Version 4's case, checked again against this board |
| `scripts/` | `design5.py` lists every part, connection and position. `build.sh` makes everything else from it |

## First power-up

Black probe on the `GND` hole. The resistance limits are rules of thumb.

| Check | Expect |
| --- | --- |
| Unplugged, `3V3` hole | Over 100 Ω. Stop if it's under 10 Ω |
| Unplugged, C11, the end nearest the main chip | Over 20 Ω. Stop if it's under 2 Ω |
| Plugged in, `3V3` hole | 3.2 to 3.4 V |
| Plugged in, C11, the same end | About 0.9 to 1.3 V |
| Plugged in holding `BOOT` | The computer shows an ST "DFU" device |

## Before ordering

- [ ] The firmware runs on ST's NUCLEO-U5A5ZJ-Q board, which has the same chip family.
- [ ] The main chip and SE052F are secured at the maker you choose.
- [ ] **The angles of U1 and Y1 are checked in JLCPCB's preview.** They're new, and I couldn't read JLCPCB's own footprints for them. U1's pin 1 is by the small triangle. The other angles carry over from versions 3 and 4; check J5 and Q1 too if you fit the screen.
- [ ] Order 5 first. Four layers and a new main chip make this a new board, not a small change.

## Known limits

- USB runs at 480 Mbit/s here, against 12 on earlier versions. The pair is short, evenly spaced and over solid ground, and its width is worked out for JLCPCB's usual 4-layer stack at about 90 Ω. I haven't simulated it.
- The crystal's 12 pF capacitors are calculated, not measured.
- C11's 0.9 to 1.3 V range depends on the speed setting the firmware picks.

## Why this chip

| | STM32N657 (N6) | STM32U5G7 | **STM32U5A5, 64 legs** |
| --- | --- | --- | --- |
| Memory | 4.2 MB | 3.0 MB | 2.5 MB |
| Flash inside | **None** | 4 MB | 4 MB |
| Clock | 800 MHz | 160 MHz | 160 MHz |
| Package | Ball grid, joints hidden | 100 legs | 64 legs |
| Stock, 30 December 2026 | None at Mouser, 1,008 due 12 July 2027. JLCPCB had 3 | None anywhere I could read. Mouser has 1,080 due 18 March 2027 | **1,247 at Mouser** |
| Price for one | US$22.83 | US$21.92 | US$19.52 |

**The N6** was the first choice. What the design work found:

- With no flash inside, firmware and keys would sit on an outside chip that anyone could copy or put back. Its fuses can count 32 firmware versions, but nothing in it stops an old key store being put back, so the SE052F would become compulsory.
- It needs several supplies switched on in order, and ball-grid assembly that can't be done or repaired at home.
- Its built-in loader takes a signed first stage from an outside flash chip, on the chip's second XSPI port.
- ST's on-the-fly flash encryption hides data but doesn't detect changes, and an early driver used an all-zero key ([ST advisory SA0054](https://www.st.com.cn/resource/en/security_advisory/sa0054-stm32cube-software-mce-driver-encryption-with-zero-value-key-in-stm32n6-stmicroelectronics.pdf)).

**The U5G7** was the second choice and suits the job, but can't be had until March. The 100-leg U5A5 (STM32U5A5VJT6Q) has exactly the same pins as the G7, all 100 compared, and 1,349 are due on 8 February 2027. If this board runs short of memory or pins, that pair is the way up, and it needs a new layout.

DigiKey's stock isn't included, because its site blocked the automatic check.
