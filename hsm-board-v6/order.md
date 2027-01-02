# Ordering family 6

For 5 boxes with the 100-leg board. Nothing has been ordered.

| | [PCBWay](#pcbway-one-order) | [JLCPCB](#jlcpcb-parts-first-then-boards) |
| --- | --- | --- |
| Least for you to do | **Yes.** Upload once, answer its questions, pay its quote | You buy 7 kinds of part first, wait, then order the boards |
| Buys all the parts | Yes, after you approve them | Yes, in two places on its site |
| Key board header on the back | Yes | Yes |
| Can also fit the screen and join the boards | It offers box building. Ask for a price | No |
| Estimate for 5, before the key board and pin rows were added | A$974 | A$803 |

## PCBWay: one order

1. Open [PCBWay's assembly page](https://www.pcbway.com/quotesmt.aspx) and choose **Turnkey**, where PCBWay supplies the parts.
2. Order 5 of each board with these files:

| | Main board | Key board |
| --- | --- | --- |
| Board files | [HSM6-gerbers.zip](fab/HSM6-gerbers.zip) | [HSM5c-keys-gerbers.zip](../hsm-board-v5c/fab/HSM5c-keys-gerbers.zip) |
| Parts list | [bom-pcbway.csv](fab/bom-pcbway.csv) | [keys-bom-pcbway.csv](../hsm-board-v5c/fab/keys-bom-pcbway.csv) |
| Placement | [cpl-pcbway.csv](fab/cpl-pcbway.csv) | [keys-cpl-pcbway.csv](../hsm-board-v5c/fab/keys-cpl-pcbway.csv) |
| Layers, finish | 4, gold (ENIG) | 2, the cheapest |
| Assembly sides | Top | Both |

3. Paste this in the notes: *Please supply and fit all parts, including through-hole. Ask before replacing any part, except the plain pin headers and sockets. Please also quote for supplying a 1.3 inch SH1106 I2C 128x64 screen with 4 pins, in the order GND, VCC, SCL, SDA (not VCC first), fitting it in J3, joining each main board to a key board with M2.5 spacers, and supplying keycaps.*
4. Check its quote, then pay.

- PCBWay buys from sellers such as Digi-Key and Mouser, and says sourcing usually takes 5 to 10 working days. Fitting starts after that.
- Don't use its firmware loading. This board's firmware isn't finished, and keys must never be sent.
- Its files use KiCad's own angles. Don't swap them with JLCPCB's.

## JLCPCB: parts first, then boards

Prices and stock were read on 2 January 2027. JLCPCB buys the parts, makes the boards and fits everything it can, pin rows included.

### 1. Buy the scarce parts

Do this first. JLCPCB keeps them for your boards. The W72 takes 8 to 18 working days. Pre-orders showed about 15 days.

| Part | Where | Buy | US$ |
| --- | --- | --- | --- |
| Main chip, STM32H7S3V8T6 | [C28314555](https://jlcpcb.com/partdetail/C28314555), pre-order | 6 | 53 |
| SE052F | [C22461249](https://jlcpcb.com/partdetail/C22461249), pre-order | 6 | 48 |
| Backup chips, M95P32-IXMNT/E | [C5267629](https://jlcpcb.com/partdetail/C5267629), pre-order | 12 | 33 |
| CH340C | [C7464026](https://jlcpcb.com/partdetail/C7464026), pre-order, smallest lot | 18 | 9 |
| Key switches, Cherry MX1A-11NW | [C3316924](https://jlcpcb.com/partdetail/C3316924), pre-order | 110 | 79 |
| Memory, S27KL0642DPBHI023 | [C17640742](https://jlcpcb.com/partdetail/C17640742), **15 in stock** | 6 | 33 |
| W72, MCXW727AMFTBT | [Global sourcing](https://jlcpcb.com/user-center/smtPrivateLibrary/orderParts/?global=1), from element14 | 6 | 59 |
| **Total** | | | **about 314** |

Global sourcing can add US$20 for each kind of switch or connector, and may charge for baking chips that take up damp.

### 2. Order the boards

Once the parts show in your JLCPCB parts list, order both boards in one cart:

| | Main board | Key board |
| --- | --- | --- |
| Board files | [HSM6-gerbers.zip](fab/HSM6-gerbers.zip) | [HSM5c-keys-gerbers.zip](../hsm-board-v5c/fab/HSM5c-keys-gerbers.zip) |
| Parts list | [bom-jlcpcb.csv](fab/bom-jlcpcb.csv) | [keys-bom-jlcpcb.csv](../hsm-board-v5c/fab/keys-bom-jlcpcb.csv) |
| Placement | [cpl-jlcpcb.csv](fab/cpl-jlcpcb.csv) | [keys-cpl-jlcpcb.csv](../hsm-board-v5c/fab/keys-cpl-jlcpcb.csv) |
| Layers | 4 | 2 |
| Finish | Gold (ENIG) | The cheapest |
| Sides with parts | Top | Both. The pin row goes on the back |
| If asked | Let JLCPCB add edge rails | |

- JLCPCB's page files `U13`, the memory, under wave soldering. It has solder balls underneath, so it must go through the oven (reflow). If the order page treats it as a through-hole part, ask JLCPCB before paying.
- Look at the placement preview before paying. Check the [angles on the main board](README.md#angles-to-check), the coin holder `BT1`, the switches, and the light `D1`. None of these has been seen in the preview.
- **Cheaper key board:** untick `J1`. All parts are then on one side, which saves about US$74 in JLCPCB's published fees. You solder one 12-pin row to the back of each key board.

## What's left for you with either factory

- Plug in a 1.3 inch SH1106 I2C screen with 4 pins, in the order `GND VCC SCL SDA`. Many are sold with `VCC` first, and those would be powered backwards. JLCPCB can't fit it.
- Clip in a CR2032 cell.
- Plug the two boards together, with two M2.5 spacers.
- Push on keycaps, and print a case if you want one.
- Do the [first power-up](README.md#first-power-up). The firmware for this board isn't finished.

**Order 2 to 5 first.** No family 6 board has been built yet.
