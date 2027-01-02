# Soft-click key board

The key board for the HSM box with every button soldered at the factory. It is option 1 of the [five compared](../key-board-options/README.md). **Nothing has been built or ordered.**

![The key board with its printed caps](renders/with-caps.png)

| | |
| --- | --- |
| Size | 90 x 88 mm, 2 layers, flat back |
| Buttons | 21 of [XKB TS-1103ST-B-B](https://jlcpcb.com/partdetail/C561240), 12 mm square, a short clear click at about 160 g |
| Spacing | 16.5 mm across, 16 mm up |
| Estimate for 5 | A$55 at JLCPCB, A$81 at PCBWay, with GST, sent with the main boards |
| Fits | [The ball board](../ball/README.md) and the 100-leg board, both with [the same cable](../order.md#the-cable). The wiring hasn't changed, so the firmware doesn't either |
| Screw holes | Nine, for M2.5 screws and standoffs |

`APPROVE` stands apart at the top and sits 0.8 mm lower than the other caps, so a stray bump meets its neighbours first.

## Order it

Put it in the same cart as the main boards, in place of rev C's key board. Choose 2 layers, the cheapest finish, and parts on the top.

| | JLCPCB | PCBWay |
| --- | --- | --- |
| Board files | [gerbers](fab/HSM6-soft-keys-gerbers.zip) | The same |
| Parts list | [bom-jlcpcb.csv](fab/bom-jlcpcb.csv) | [bom-pcbway.csv](fab/bom-pcbway.csv) |
| Placement | [cpl-jlcpcb.csv](fab/cpl-jlcpcb.csv) | [cpl-pcbway.csv](fab/cpl-pcbway.csv) |

- **Look at the placement preview before paying.** The button legs must sit on their pads. Every second button is turned a quarter, on purpose. Check `D1` and `J2` too.
- JLCPCB had 237 buttons on 2 January 2027. Five boxes use 105 and ten use 210.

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
- The old 12-hole row `J1` stays empty. It is there as a spare, and any pins go on the back.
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
| Screw holes, pin row and cable connector | Same places as on rev C, measured from the top left screw. The pin row and top screws also line up with the ball board |
| Caps | Every file is a closed solid. A pressed cap clears the button, even with the longest travel in its drawing |
| Not done | The factories' own file checks and placement previews, and anything on real hardware |

Files: [KiCad project](kicad/), [circuit](schematic.pdf), [bare board](renders/bare-board.png). [build.sh](scripts/build.sh) rebuilds the board, [fab.sh](scripts/fab.sh) makes the factory files and [check.py](scripts/check.py) repeats the comparison.
