# Ordering family 6 from JLCPCB

For 5 boxes with the 100-leg board. JLCPCB buys the parts, makes the boards and fits everything it can, pin rows included. Prices and stock were read on 2 January 2027. Nothing has been ordered.

## 1. Buy the scarce parts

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

## 2. Order the boards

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

## 3. What's left for you

- Plug in a 1.3 inch I2C screen with 4 pins. JLCPCB can't fit it.
- Clip in a CR2032 cell.
- Plug the two boards together, with two M2.5 spacers.
- Push on keycaps, and print a case if you want one.
- Do the [first power-up](README.md#first-power-up). The firmware for this board isn't finished.

**Order 2 to 5 first.** No family 6 board has been built yet.
