# HSM board family 6, rev A: the drawn board

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board. It has no firmware yet, and its memory encryption has [a known fault](#before-anyone-orders) with no fix from ST. The firmware has to avoid it.

This is ["Large" rev C](../hsm-board-v5c/README.md) with a faster main chip (STM32H7S3V8T6, 600 MHz) and 8 MB of outside working memory. It follows the [family 6 architecture](architecture.md).

**There is also a [ball version](ball/README.md)** with the same chip in a 225-ball package. It has faster and larger outside memory, and costs about A$8 to A$14 more a box.

![Front of the main board, without parts](renders/front.jpg)

[Back of the board](renders/back.jpg), [circuit](schematic.pdf). The pictures show the bare board.

## Summary

| Question | Answer |
| --- | --- |
| Size | 90 x 55 mm, 4 layers, every factory part on the top. Rev C was 85 x 48 mm. The last 5 mm help hold the cable connector and sit under the key board |
| Does the chip have enough pins? | Yes. 67 usable: 11 of the 13 memory pins and 49 of the other 54 are used. 5 stay free |
| Do ST's figures match the architecture? | The pins do. [Four other points differ](#checked-against-the-data-sheets) |
| Key board | Shared with rev C. Use [its files](../hsm-board-v5c/keys/). A [small flat cable](order.md#the-cable) joins it, with both connectors on top |
| Price for 5 boxes, with GST | **About A$161 a box at JLCPCB, A$195 at PCBWay** |

**Every feature of rev C is here:** one W72 on the board, SE052F, 64 MB flash, two 4 MB backup chips, SH1106 screen, both USB-C ports with the CH340C on the serial one, keypad PIN entry, wipe switch, `APPROVE` lights, debug lights, 8-way DIP switch, and the clock with its coin cell.

## Before anyone orders

1. **The memory encryption freezes the chip.** ST's block encryption of outside memory locks up the STM32H7S, and ST has published no fix. Stream encryption works, but is only safe for data that is written once. **The design never uses block encryption,** so [the freeze can be avoided](memory-encryption-freeze.md), in firmware that isn't written or tested. If stream encryption fails on this board too, the program can run without it at little loss.
2. **The memory chip is now the S27KL0642DPBHI023,** because JLCPCB stocks it: 15 on 2 January 2027, at US$5.49. It has the same size, 8 MB, and the same balls as the APS6408L first drawn, so no wire moved. It speaks another language, HyperBus, which the main chip supports. The firmware has to be [written for it](architecture.md#the-memory-chip).
3. **Six kinds of chip must be bought first if you use JLCPCB.** PCBWay buys everything as part of its order. It holds them for your order, so you don't post anything. [How to order](order.md) lists them, with prices.
4. **JLCPCB has backup chips on the shelf for 5 boxes, not for 10.** On 1 January 2027 its page showed 11 of the M95P32-IXMNT/E (C5267629). 10 boxes need 20, so they need its pre-order, estimated at US$2.88 each. Mouser had 65,380 at US$1.30 for 10 or more. The 1 MB M95P08-IXMNT/E fits the same pads, but has no room for the [second and third copy of the firmware](storage.md).
5. **Look at the factory's placement preview.** See [angles to check](#angles-to-check).

## Price

| With GST and a few spare chips, without case or keycaps | JLCPCB, total | JLCPCB, a box | PCBWay, total | PCBWay, a box |
| --- | --- | --- | --- | --- |
| **5 boxes** | **A$803** | **161** | **A$974** | **195** |
| **10 boxes** | **A$1,345** | **135** | **A$1,672** | **167** |
| First estimate, before drawing, 5 boxes | 762 | 152 | 908 | 182 |

**These are estimates, not full quotes.** I read the calculators and shop pages on 31 December 2026, using sizes and part counts. I uploaded no files, ordered nothing and put nothing in a cart. Allow 10 to 15 percent either way.

| US$ for 5 | JLCPCB | PCBWay | Where from |
| --- | --- | --- | --- |
| Main boards, gold finish | 25.10 | 62.04 | Read live |
| Key boards | 2.00 | 5.00 | Rev C's price |
| Fitting the parts, with fees | 63.51 | 131.86 | JLCPCB: rev C's price plus three fees of 3.07. PCBWay: read live for 36 kinds, 145 parts |
| X-ray of parts with hidden pads | 16.40 | 5.00 | JLCPCB's published fee for 20 chips. PCBWay: allowance |
| Main chips, 6 | 52.74 | 61.38 | JLCPCB pre-order, 8.79. ST's own shop, 10.23 |
| Memory chips, 6 | 29.94 | 29.94 | Mouser, 4.99 |
| SE052F | 39.92 | 39.92 | Rev C's price |
| W72, 6 | 48.66 | 48.66 | Rev C's price |
| Fitting the W72 | 3.60 | | Rev C's allowance |
| All other fitted parts | 77.75 | 76.60 | Rev C's price, plus 1.75 for the new regulator, coil and capacitors |
| **Total, before shipping and GST** | **360** | **460** | |

- The rest is as for rev C, in A$ and the same for both: shipping 63, screens 58, switches 33, pins and other hardware 40. US$1 is taken as A$1.54.
- For 10 boxes the boards, PCBWay's fitting and the chip price steps were read live. Shipping and hardware are scaled up by guess.
- **Why it costs more than the first estimate:** the dearer memory chip, JLCPCB's X-ray fee, and PCBWay's real fitting price for this many parts (131.86 against 89.26).
- **The larger backup chips, chosen on 1 January 2027, aren't in these totals.** They add at most about A$5 a box at JLCPCB and about A$2 at PCBWay.
- PCBWay showed a US$30 order discount, which isn't counted.
- Sending bought-in chips to the factory costs extra postage, which isn't counted.

## Checked against the data sheets

Every pin function was compared by script with ST's own pin data, and the supplies with the [full data sheet](https://www.st.com/resource/en/datasheet/stm32h7s3v8.pdf) (DS14359, revision 7) and application note AN5935. **All pin functions in the architecture are right.** The other corrections below are now in it too.

| Architecture first said | What I found | What the board does |
| --- | --- | --- |
| Main chip gives off up to 0.9 W hot, 32 °C above the air | Up to 360 mA when the chip itself is at 105 °C. That is about 1.2 W and 41 °C | The 2 A regulator has room. The case needs air, or the firmware a lower speed when hot |
| 24 MHz crystal, no type given | The chip can only be sure to start a low-capacitance crystal. A common 20 pF one fails ST's formula by nearly double | Uses a 9 pF crystal, which needs under half the limit |
| The data sheet gives this chip the full public-key unit | The front page says signature checking only. The features table and section 3.34 say full | Nothing changes. Test key making and signing early on a real chip |
| About 40 mA for the outside memory | 14 mA at most for the chip itself | The allowance is ample |

Three rules the architecture doesn't mention:

- **The memory's reset command is only allowed at power-up.** Its reset ball is therefore joined to the main chip's reset, so both always restart together.
- **The firmware should not leave the chip's automatic pin tuning on.** ST's errata (ES0596, 2.2.15) says to write fixed values instead. Users saw the fast port fail past about 55 °C without this. Their boards ran it at 200 MHz and 1.8 V, so this one is less exposed.
- The high-speed low-voltage option (HSLV) must never be switched on here. It can destroy the chip above 2.7 V. This matches the architecture.

## What changed from rev C

| Part | Change |
| --- | --- |
| Main chip `U1` | STM32H7S3V8T6, 100 legs |
| Memory `U13` | New. 8 MB, 24 balls underneath, straight below the main chip |
| 3.3 V supply `U2`, `L1` | 2 A switching regulator TLV62569DBVR, set to 3.33 V. The old one would run too hot |
| Main crystal `Y1` | 24 MHz, 9 pF |
| Backup chips `U3`, `U4` | 4 MB M95P32 in place of 1 MB M95P08, on the same pads. Each has room for the keys and the firmware |
| 64 MB flash `U7` | Moves to a plain one-line port, because the memory takes the only fast one |
| `APPROVE` lights and the DIP switches 6 to 8 | Go to the main chip instead of the lights expander, so a bad screen module can't switch the `APPROVE` lights on |
| SE052F wire row `J10` | Now upright, at the right edge |

The lower screw holes and the 12-pin key row haven't moved. That is why rev C's key board fits.

### Compromises

- **The memory wires run on the top and bottom, not inside.** The inner layers are whole ground and 3.3 V planes. The data wires and strobe are 5.9 to 9.3 mm long, the clock 9.5 mm and the select 16 mm. I haven't simulated them. Start the memory slowly and speed it up on a real board.
- The PC USB pair is 33.3 and 33.9 mm long. Its impedance hasn't been calculated for either factory's layers.
- The memory can't be soldered with an iron. The factory fits it, and a bad one needs hot air.

## First power-up

Do this on one board before plugging in anything else.

1. Turn all DIP switches off. Switch 6 keeps the W72 without power.
2. With no USB plugged in, check with a meter that `3V3` and `GND` aren't shorted.
3. Plug in the `PC` port. The board takes its power only from there. `3V3` should read 3.25 to 3.45 V. If it doesn't, unplug at once.
4. Plug in `SERIAL USB` as well, then hold BOOT while plugging in `PC` again. ST's loader answers on the serial port. **Nothing can be loaded through the `PC` port,** unlike rev C.
5. Load a small test program that blinks the light, then one that tests the memory at low speed. The [factory test](ball/factory-test.md) does both, and checks the rest of the board too. Fit the screen first.
6. Turn switch 6 on and check the W72's `1.8V` and `1.1V` points, as in [rev C's steps](../hsm-board-v5c/README.md#first-power-up).

- ST's loader reaches only the 64 KB inside the chip. The program that fills the 64 MB flash still has to be written.
- **Never load family 5's firmware on this board.**
- **Leave every permanent fuse alone.** Use only the locks that can be undone, as the architecture describes. A chip set to "Closed" with a wrong or missing unlock password is locked for good.
- Start the W72 before raising the main chip to full speed. Together their peaks could pass USB's 500 mA.

## Angles to check

In the factory's preview, before paying:

| Part | Why |
| --- | --- |
| `U13` memory, `U10` W72 | I found no JLCPCB footprint to compare, so the file uses KiCad's angle |
| `U1` main chip, `U2` regulator | Turned to match the footprints in JLCPCB's own library, but not seen in its preview |
| `U6`, `U12`, `SW4`, `Q1`, `Q2` | Same angles as rev C, which weren't seen in its preview either |

## Checks

| Check | Result |
| --- | --- |
| KiCad circuit check | 0 errors |
| KiCad board check | 0 unconnected, 0 spacing errors, circuit and board match. 16 warnings, the same kinds as rev C: 4 printed lines that touch the board's edge, and outlines I removed on purpose from four pin rows and the eight link places under the DIP switch |
| [JLCPCB's published limits](https://jlcpcb.com/capabilities/pcb-capabilities), 2 January 2027 | Holes, tracks, gaps, rings, slots and copper to the edge all pass, on this board and on the key board. Before that, [a script](scripts/factory_fixes6.py) moved the ground holes under `U7` and `U6` out of the solder paste, and took copper from 0.15 to 0.2 mm away from unplated holes. Run it again if the board is ever rebuilt from the other scripts. Small printed labels are under JLCPCB's 1 mm height and may be hard to read |
| [JLCPCB's own checker](https://jlcdfm.com/), 2 January 2027 | No track, hole or gap between different nets breaks JLCPCB's published limits. It still marks some things red under its own stricter levels: 0.1 mm copper rings round holes, 0.6 mm USB slots, printing over holes, and pins under 2 mm from surface parts. Its smallest copper gaps are all within one net. Its assembly check wasn't run |
| After adding the key cable, 2 January 2027 | Both KiCad checks give the same result, and so do JLCPCB's published limits, on this board and the key board. All 12 wires reach the same signal on both boards. JLCPCB's own checker wasn't run again |
| After the change of backup chips, 1 January 2027 | Both KiCad checks give the same result. The factory files for the bare board, exported again, match the ones here apart from their dates |
| Pin functions | All match ST's pin data |
| Keypad, in a model with rev C's key board | All 20 keys and the wipe switch read as their own place. All 210 pairs read correctly |
| Real board, firmware, memory speed, heat, case fit | **Not checked** |

## Files

- [KiCad project](kicad/) and [circuit as PDF](schematic.pdf)
- [How to order](order.md) from PCBWay in one order, or from JLCPCB, with pin rows, sockets and coin holder fitted. You solder the 21 key switches
- [Factory files](fab/): `HSM6-gerbers.zip`, and a parts list and placement file for each factory. [A script](scripts/fit_everything6.py) adds the pin rows, sockets, cable connectors and coin holder to both
- [Scripts](scripts/): `design6.py` lists the parts, nets and positions, starting from rev C's `design5c.py`. `s1.sh`, `s2.sh` and `s3.sh` run the rest in the KiCad 9 container. They also need `k.py` and `v4k/` (version 4's KiCad folder), and KiCad's own symbol libraries in `lib/`. [`add_cable6.py`](scripts/add_cable6.py) then adds the key cable, after `factory_fixes6.py`. The router makes a slightly different, equally valid layout on each run
- Key board: [rev C's](../hsm-board-v5c/keys/), with its [board files](../hsm-board-v5c/fab/HSM5c-keys-gerbers.zip). Or the [soft-click key board](soft-keys/README.md), which arrives with every button soldered. [Other key boards compared](key-board-options/README.md)
