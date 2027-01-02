# HSM board family 6, ball version, rev A

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board or simulated its signals. Its firmware is written, on the [`firmware` branch](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32H7.md), and has run only on an emulated board.

This is [family 6](../README.md) with the ball-grid version of the same main chip. The ball version is the only one with a 16-line memory port and a second fast port. Everything else on the board stays.

"Rev A" here means the first ball version. The 100-leg board is also a rev A, so this one's files and back label say "6 ball".

![The board with its parts and screen](renders/with-screen.jpg)

**Changed on 2 January 2027:** it now has the 100-leg board's flat cable connector, is 5 mm longer, and has wider tracks, gaps and hole rings. The older pictures don't show this yet. The [new front](renders/cable-top.png) and [new back](renders/cable-bottom.png) do.

**[How the ball board runs](how-it-runs.md)** has more pictures, the data path map, the memory map, and how the program runs from power-on to a signature.

[Bare front](renders/front.jpg), [bare back](renders/back.jpg), [circuit](schematic.pdf).

## Recommendation

**Build family 6 as the ball version, and keep the 100-leg board as the fallback.** It adds about A$8 to A$14 a box. The best reasons are not speed:

1. **ST sells a test board very close to it.** The [STM32H7S78-DK](https://www.st.com/en/evaluation-tools/stm32h7s78-dk.html) (US$157.31) has the same package and the same kind of 16-line memory. Most memory code could be proven there first. The 100-leg board has no such match.
2. **The main chip should run cooler.** Its built-in switching regulator roughly halves the current.
3. **Outside memory grows from 8 MB to 32 MB.**
4. **The 64 MB flash gets its own fast port.** That opens ST's own start-up check as an extra layer.

**It does not fix** the [memory encryption freeze](../memory-encryption-freeze.md), and it gives no extra memory inside the chip.

## What differs

| | 100-leg board | Ball version |
| --- | --- | --- |
| Main chip | STM32H7S3V8T6, 14 x 14 mm body | **STM32H7S3L8H6H**, 225 balls at 0.8 mm, 13 x 13 mm |
| Speed and inside memory | 600 MHz, 620 KB RAM, 64 KB flash | The same |
| Usable pins | 67, with 5 free | 150, with 79 free |
| Outside working memory | 8 MB, 8 lines, 133 MHz, 3.3 V | **32 MB, 16 lines, up to 200 MHz, 1.8 V** |
| Top speed on paper | 266 MB/s | 800 MB/s |
| 64 MB flash | Plain one-line port | Second fast port, 4 lines |
| Two backup chips | 1 MB each as first drawn, 4 MB planned | 4 MB each, M95P32-IXMNT/E |
| Main chip current, typical, units off / on | 125 / 130 mA | 66 / 70 mA |
| Board | 90 x 55 mm, 4 layers, with the key cable | 90 x 55 mm, 4 layers, with the same key cable |
| Finest track and gap | 0.12 and 0.11 mm | 0.102 and 0.102 mm, in a few places |
| Price for 5, a box | A$161 / A$195 | **About A$174 / A$203** |

- The prices are JLCPCB / PCBWay, with GST.
- The current figures are for the chip alone at 25 °C. ST gives no upper limits with the switching regulator on.
- **The final "H" in the part number matters.** STM32H7S3L8H6 without it has two 8-line ports and no 16-line one. All the smaller ball packages have only one 8-line port.
- Every port pin the 100-leg board uses is also on this chip. Only the flash moves, so most firmware pin settings carry over.

## How much faster is it?

**Less than "800 against 266" suggests.** ST measured a 16-line memory against an 8-line one on this chip family, both at 190 MHz ([AN6062](https://www.st.com/resource/en/application_note/an6062-introduction-to-stm32h7rx7sx-system-architecture-and-performance-stmicroelectronics.pdf)):

| ST's test | 8 lines | 16 lines | Gain |
| --- | --- | --- | --- |
| Long runs of data | 351 MB/s | 578 MB/s | 65% |
| Scattered data | 138 MB/s | 162 MB/s | 18% |

- Each access has a fixed wait, and scattered reads are mostly waiting.
- Our drawn board's memory is also slower, at 133 MHz. So this board gains on both counts, but I have no measurement for the two boards.
- In ST's test, a maths routine run from 16-line memory took only 9% longer than from the fastest inside memory. **Most program code won't feel the difference,** because the chip's caches hide it.
- **Threshold signing gains little.** Its sealed pages are limited by the encryption, about 71 MB/s. Its shortage of inside memory stays the same.

## New traps for the firmware

1. **The low-voltage speed option (HSLV) now has one right setting.** The memory port runs at 1.8 V, and ST recommends HSLV there for 200 MHz. Set it for **port 1 only**. Setting it for port 2 or the general pins, which run at 3.3 V, can destroy the chip. Our tools should refuse the other two. The chip comes with all three off.
2. **Turn off automatic pin tuning once the chip has started.** Two users saw the fast port fail once the chip passed about 55 °C. ST's errata (ES0596, 2.2.15) says to fix the values instead, from a reading at 30 °C, with a correction of 2 steps. ST's note AN6456 ties the fault to 200 MHz at 1.8 V, which is **exactly this board's setting**. The 100-leg board, at 133 MHz and 3.3 V, is less exposed.
3. **The memory has no reset pin.** After a restart of the main chip alone it may still be in 16-line mode, so the loader must send its reset command first.
4. **Block encryption of outside memory still freezes the chip.** Both public reports came from this class of chip with 16-line memory. Stream encryption and no encryption worked there.

### ST's start-up check

With the flash on a fast port, ST's built-in check (STiRoT) can check our own loader before it runs. It knows only P-256 signatures, which aren't post-quantum. So it can only be an extra layer under our ML-DSA-87 check, not a replacement. Nothing on the board depends on it.

## The memory wiring

![Wires between the main chip, top, and the memory, bottom. Red is the front layer and blue the back](renders/memory-wires.png)

The wires follow ST's routing advice ([AN5935](https://www.st.com/resource/en/application_note/an5935-getting-started-with-stm32h7rx7sx-mcus-hardware-development-stmicroelectronics.pdf), section 10.4). Red is the front layer and blue the back. The small loops make short wires longer.

| | ST's advice | This board |
| --- | --- | --- |
| Lower half (D0 to D7 and their strobe) | Within 10 mm of each other | 14.1 to 15.5 mm, **1.4 mm apart** |
| Upper half (D8 to D15 and their strobe) | Within 10 mm of each other | 17.1 to 19.0 mm, **1.9 mm apart** |
| All data wires and strobes together | Within 10 mm | 4.9 mm apart |
| Clock | No loops, few or no holes | 12.4 mm, no loops, no holes |
| Room around the clock | Three wire widths, 0.42 mm | At least 0.46 mm between the chips. **Down to 0.11 mm under them** |
| Longest wire | 120 mm | 19.0 mm |
| Impedance | 50 ohm, within 10% | 0.14 mm wires, 50 ohm by calculation |
| Layers for data | One if possible | **Two.** 10 of the 20 wires use the back, with 2 holes each |

- Each hole counts as 1.35 mm, from the front layer to the back. The chip select is 16.0 mm, plus 5 mm to its resistor.
- 1.9 mm is about 13 picoseconds. One data step at 200 MHz lasts 2,500.
- The flash wires are 9.8 to 11.2 mm long.

### Layers to order

**The wire widths are only right with the right layers.** At JLCPCB choose **JLC04161H-3313**, a free option for 4-layer 1.6 mm boards. Its outer layers sit 0.0994 mm from the inner ones. At PCBWay, ask for outer layers about 0.1 mm from the inner ones, and for 50 ohm at 0.14 mm. The PC USB pair is 0.12 mm wide with a 0.13 mm gap, which is 90 ohm on the same layers.

## Price

| With GST and a few spare chips, without case or keycaps | JLCPCB, total | JLCPCB, a box | PCBWay, total | PCBWay, a box |
| --- | --- | --- | --- | --- |
| **5 boxes** | **A$868** | **174** | **A$1,015** | **203** |
| 100-leg board, 5 boxes | 803 | 161 | 974 | 195 |
| **10 boxes, rougher** | **A$1,420** | **142** | **A$1,745** | **175** |
| 100-leg board, 10 boxes | 1,345 | 135 | 1,672 | 167 |

**These are estimates, not full quotes.** I uploaded no files, ordered nothing and put nothing in a cart. Allow 15 percent either way.

| US$ for 5 | JLCPCB | PCBWay | Where from |
| --- | --- | --- | --- |
| Main boards, gold finish | 25.10 | 62.04 | Read live, 1 January 2027. The same as the 100-leg board |
| Key boards | 2.00 | 5.00 | As for the 100-leg board |
| Fitting the parts | 68.00 | 139.00 | The 100-leg board's price, raised by my sum for 38 kinds and 153 parts |
| X-ray | 20.50 | 5.00 | JLCPCB: 25 chips at its published rate. PCBWay: allowance |
| Main chips, 6 | 68.24 | 64.26 | JLCPCB 11.37, Mouser 10.71, both live |
| Memory chips, 6 | 42.36 | 42.36 | Mouser 7.06, live |
| SE052F, W72 and fitting the W72 | 92.18 | 88.58 | As for the 100-leg board |
| All other fitted parts | 79.35 | 78.20 | The 100-leg board's, plus 1.60 for the coil, 1.8 V regulator and capacitors |
| **Total, before shipping and GST** | **398** | **484** | |

- The rest is unchanged: A$194 for shipping, screens, switches and hardware, and US$1 as A$1.54.
- For 10 boxes the bare boards were read live (US$31.60 and US$87.47). The rest is the 100-leg board's total plus the extra parts.
- JLCPCB charges nothing extra for 0.2 mm holes while their copper ring is at least 0.45 mm wide, as here. Ticking its 0.2 mm option adds fees that we don't need.
- **Stock on 1 January 2027:** Mouser had 1,469 main chips and 15,131 memory chips. JLCPCB had 5 main chips. I didn't check the memory there, so plan to send it in.
- **Backup chips:** the 4 MB part costs about the same as the 1 MB one, US$1.30 at Mouser for 10 or more, so the totals above stand. Another check the same day found 65,380 at Mouser but only 11 on JLCPCB's own shelf. 10 boxes need 20, so they need JLCPCB's pre-order.

## Assembly

- **You can't fit or rework the main chip with an iron.** The factory has to place it, and X-ray is the only way to see its joints. Replacing it needs a hot air station, a hot plate under the board, and practice.
- The factory already X-rays and reflows the other hidden-pad parts, so this adds no new process.
- The chip has other parts as close as about 1 mm, so hot air would disturb them.

## Compromises

- **The wiring is still tighter than the 100-leg board's.** Most signal tracks are now 0.127 mm (5 mil). Where there is no room, tracks and gaps go down to 0.102 mm, just inside PCBWay's 4 mil (0.1016 mm). Choose the 4/4 mil setting, which may cost more than 5/5.
- **The copper rings round 428 of the 690 small holes are 0.125 to 0.128 mm.** PCBWay's main page asks for 0.15 mm, and its advanced table accepts 0.102. The other 262 have 0.15 mm. Ask PCBWay to confirm.
- **The memory wires are balanced but not simulated.** Ten of them change layers, and the clock has less room than ST asks for under the two chips, where the balls leave no space. Start slowly and speed up on a real board.
- **The core supply shares the back layer.** It is a copper area with fixed tracks joining every core ball, broken up by other wires. Its voltage drop hasn't been calculated.
- The PC USB pair is 31 and 32 mm long.
- Five more kinds or values of part, and a 1.8 V supply to check at first power-up.

## Before anyone orders

1. Prove the memory at speed, with stream encryption, on ST's test board.
2. Ask the factory to confirm 0.102 mm tracks and gaps, the 0.125 mm copper rings, and [the layers](#layers-to-order).
3. Check `U1`, `U13` and `U10` in the factory's placement preview. I had no JLCPCB footprint to compare them with. `U14` is turned like `U2`, also unseen.
4. Read the [100-leg board's warnings](../README.md#before-anyone-orders). All but the memory stock apply here. Its first power-up steps apply too. Also check for 1.8 V on `U14` pin 5.
5. Run the [factory test](factory-test.md) on the first board at home before a factory uses it.

## Checks

| Check | Result |
| --- | --- |
| Main chip's ball map | All 225 balls match: 202 against ST's data sheet, and the other 23 against ST's test board circuit |
| Memory's ball map | Matches its data sheet and ST's test board circuit |
| Pins used on the 100-leg board | All present |
| Memory wire lengths | Measured on the finished board, in the table above |
| KiCad circuit check | 0 errors |
| KiCad board check | 0 unconnected, 0 spacing errors, circuit and board match. 20 warnings, all about printed lines or outlines removed on purpose |
| [JLCPCB's published limits](https://jlcpcb.com/capabilities/pcb-capabilities), 2 January 2027 | Holes, tracks, gaps, rings, slots and copper to the edge all pass. Before that, [a script](../scripts/factory_fixes6.py) moved the ground holes under `U7` and `U6` out of the solder paste, and moved four other holes slightly. Run it again if the board is ever rebuilt from the other scripts. Small printed labels are under JLCPCB's 1 mm height and may be hard to read |
| [PCBWay's published limits](https://www.pcbway.com/capabilities.html), 2 January 2027 | Nothing is under 4 mil (0.1016 mm). Hole spacing, slots, inner copper round holes and copper to the edge pass. USB leg rings are now 0.254 mm. See the two points on tracks and rings under [Compromises](#compromises) |
| [JLCPCB's own checker](https://jlcdfm.com/), 2 January 2027, **before the tracks were widened** | No track, hole or gap between different nets breaks JLCPCB's published limits. It marks every 0.10 mm track and gap red, though the published limit is 0.09 mm, so there is little margin. It also marks the 0.6 mm USB slots, printing over holes, and pins under 2 mm from surface parts. Its smaller copper gaps are all within one net. Its assembly check wasn't run |
| Firmware on an emulated board | [Runs](how-it-runs.md), from power-on to a signed root certificate |
| Real board, memory speed, heat, case fit | **Not checked** |

## Files

- [KiCad project](kicad/) and [circuit as PDF](schematic.pdf)
- [Pictures](renders/) and [drawings](drawings/), which open and edit in draw.io. Their scripts are in [scripts/render/](scripts/render/)
- [Factory files](fab/): `HSM6B-gerbers.zip`, a parts list and a placement file for each factory. The factory fits everything, including the pin headers, the screen socket and the coin holder. `J7` stays as empty holes
- [Scripts](scripts/): `add_cable6b.py` and then `roomier6b.py` made the 2 January changes on the finished board; `../scripts/fit_everything6.py` then makes the factory lists. Run all three again if the board is ever rebuilt. `design6b.py` lists what changes from `../scripts/design6.py`. `run2.sh` draws and checks everything, and `run3.sh` makes the factory files, both in the KiCad 9 container. `mem6b-search.py` finds the balanced memory wiring and `mem6b-routes.json` holds the result. They expect these scripts and the 100-leg board's in `tools/`, KiCad's symbol libraries and `HSM6B.kicad_sym` in `lib/`, `HSM6B.kicad_pro.good` and the compiled `pathfind` beside them, and version 4's KiCad folder as `v4k/`
- Key board: [rev C's](../../hsm-board-v5c/keys/), unchanged, or the [soft-click one](../soft-keys/README.md), which takes the same cable and has its buttons fitted

## Sources

- ST: [data sheet DS14359](https://www.st.com/resource/en/datasheet/stm32h7s3v8.pdf) (packages, current, port speeds), AN6062 (memory speeds), AN5935 (hardware), AN6045 (start-up check)
- AP Memory: APS256XXN-OB9-BG data sheet
- The heat fault: ST forum reports [one](https://community.st.com/t5/stm32-mcus-products/stm32h7s7l8h6h-xspi-instability/td-p/749315) and [two](https://community.st.com/stm32-mcus-products-25/stm32h7s7-xspi-thermal-issues-151527), [errata ES0596](https://www.st.com/resource/en/errata_sheet/es0596-stm32h7rxx7sxx-device-errata-stmicroelectronics.pdf) 2.2.15, and [AN6456](https://www.st.com/resource/en/application_note/an6456-guidelines-for-the-io-compensation-cell-on-stm32h7rx7sx-mcus-stmicroelectronics.pdf)
