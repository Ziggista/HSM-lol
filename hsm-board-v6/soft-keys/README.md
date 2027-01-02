# Soft-click key board

The key board for the HSM box with every button soldered at the factory. It is option 1 of the [five compared](../key-board-options/README.md). **Nothing has been built or ordered.**

![The key board with its printed caps](renders/with-caps.png)

| | |
| --- | --- |
| Size | 90 x 88 mm, 2 layers, flat back |
| Buttons | 21 of [XKB TS-1103ST-B-B](https://jlcpcb.com/partdetail/C561240), 12 mm square, a short clear click at about 160 g |
| Spacing | 16.5 mm across, 16 mm up |
| Estimate for 5, with GST, sent with the main boards | For the ball board, about A$45 at JLCPCB, or A$76 at PCBWay before it prices fitting the pin row. For the 100-leg board, A$55 or A$81 |
| Fits | [The ball board](../ball/README.md), by plugging straight in, or the 100-leg board with [its cable](../order.md#the-cable). The wiring hasn't changed, so the firmware doesn't either |
| Screw holes | Nine, for M2.5 screws and standoffs |

`APPROVE` stands apart at the top and sits 0.8 mm lower than the other caps, so a stray bump meets its neighbours first.

## Order it

Put it in the same cart as the main boards, in place of rev C's key board. Choose 2 layers, the cheapest finish, and parts on the top.

| | JLCPCB | PCBWay |
| --- | --- | --- |
| Board files, either box | [gerbers](fab/HSM6-soft-keys-gerbers.zip) | The same |
| **Ball board**: parts, placement | [bom](fab/ball/bom-jlcpcb.csv), [cpl](fab/ball/cpl-jlcpcb.csv) | [bom](fab/ball/bom-pcbway.csv), [cpl](fab/ball/cpl-pcbway.csv) |
| **100-leg board**: parts, placement | [bom](fab/100-leg/bom-jlcpcb.csv), [cpl](fab/100-leg/cpl-jlcpcb.csv) | [bom](fab/100-leg/bom-pcbway.csv), [cpl](fab/100-leg/cpl-pcbway.csv) |

- **Look at the placement preview before paying.** The button legs must sit on their pads. Every second button is turned a quarter, on purpose. Check `D1` too, and `J2` if it's in your list.
- JLCPCB had 237 buttons on 2 January 2027. Five boxes use 105 and ten use 210.

## Join it to the ball board

The ball board has no cable connector. Its 12-hole socket `J7` sits exactly under this board's pin row `J1`, and the two top screw holes line up too. So it needs **one 12-pin row on the back and no cable**. `J2` stays empty.

- **PCBWay:** the row is in its parts list. Add this note: *Fit J1 on the back of the key board, with the long pins pointing away from the board.*
- **JLCPCB:** its cheap assembly only works on one side, so you solder the row: 12 joints a box. Use a plain 1x12 row, 2.54 mm apart and 11.5 mm long over all. I looked for a long-pin row that could go in from the front, and JLCPCB had none in stock.

Plug the row in before you solder it, with the spacers on, so it lines itself up.

## Standoffs

It mounts like a PC motherboard: standoffs on the case floor, screws from above. Put the screws in before the caps. Heads up to 5 mm wide fit.

| Where | How many | Height |
| --- | --- | --- |
| Top two holes, between the main board and this one | 2 | 11 mm |
| Under the main board, its four corners | 4 | 5 mm |
| Under this board: two bottom corners, one in the middle, four between the buttons | 7 | 17.6 mm |

The last height is 5 + 1.6 + 11. Printed posts can be exactly that. With bought 18 mm standoffs, put a 0.4 or 0.5 mm washer on each of the four 5 mm ones. The lower two of those sit right under the 11 mm ones, so use a long stud or a male-to-female standoff there.

If you want fewer, fit the two bottom corners and the middle one first.

## Print the caps

1. Print [fit-test.stl](caps/fit-test.stl) first. `A`, `B` and `C` have holes of 3.85, 3.95 and 4.05 mm for the button's 3.8 mm stem. Use the one that pushes on firmly and stays on.
2. Print [caps-20.stl](caps/caps-20.stl) once for each box. It uses size `B`. For another size, change `FIT` in [caps.py](scripts/caps.py) and run it again.
3. Print [cap-approve.stl](caps/cap-approve.stl) in its own colour.

They lie top face down, so they need no supports.

## Compromises

- **It isn't for fast typing.** The click is short, about 0.25 mm.
- **It needs its standoffs.** Only the two top screws reach the main board, so without the others the lower part hangs free and bends when you press. There is no case for it yet.
- **The buttons have no locating pins**, so they can sit a fraction of a degree crooked after soldering.
- **The buttons are rated for 100,000 presses each**, far fewer than a keyboard switch, but plenty for entering a PIN.
- **The caps haven't been printed.** Their sizes come from the button's drawing.
- It came out 88 mm long, not the 80 mm first planned, to leave room for the labels and the spacer screws. It still fits JLCPCB's cheapest size, up to 100 x 100 mm.

## Checks

| Check | Result |
| --- | --- |
| KiCad's circuit and board checks | No errors or warnings on the board, nothing unconnected, and the board matches the circuit |
| Wiring, pin by pin | Same as rev C's key board, the ball board and the 100-leg board |
| Key reading, in a model with the main board | All 20 keys and all 210 pairs read correctly |
| JLCPCB's published limits | Tracks, holes, gaps, copper to the edge and label size pass |
| Screw holes, pin row and cable connector | Same places as on rev C, measured from the top left screw. The pin row and screws also line up with the ball board |
| Caps | Every file is a closed solid. A pressed cap clears the button, even with the longest travel in its drawing |
| Not done | The factories' own file checks and placement previews, and anything on real hardware |

Files: [KiCad project](kicad/), [circuit](schematic.pdf), [bare board](renders/bare-board.png). [build.sh](scripts/build.sh) rebuilds the board, [fab.sh](scripts/fab.sh) makes the factory files and [check.py](scripts/check.py) repeats the comparison.
