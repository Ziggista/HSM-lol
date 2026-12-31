# HSM board version 5b, "Large" rev B: everything on one board

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board, and its firmware has never run on a real chip. The keypad type and the main chip are still open choices. [Rev A](../hsm-board-v5a/README.md) stays as it is, so it is easy to go back.

![Front, with keys and screen](renders/front-angle.png)

![Back, with the chips and the W72 daughter board](renders/back-angle.png)

The pictures are drawings, not photos. Straight-on views are in [renders](renders/).

## What changed from rev A

- **One 100 x 100 mm board** holds the keys, the screen and all the chips. Rev A used two boards and a ribbon cable.
- **A second USB-C port** marked SERIAL, with a CH340C serial chip, takes the place of the RJ45 console.
- **One daughter board slot** in place of two. The same W72 and blank daughter boards fit.
- **Soldered 5-pin mechanical switches** in place of plug-in sockets.
- The BOOT button is a common part that JLCPCB always stocks.

The main chip, its pins, the 64 MB flash, both backup chips, the SE052F, the clock and the coin cell are unchanged. Firmware written for rev A needs three changes: turn the screen picture upside down, use one slot, and nothing is on pin 26 now.

## Price

**5 boxes cost about A$880, or A$176 a box,** with GST and spares and without cases. Rev A is about A$995, or A$199 a box.

| US$ for 5, read at JLCPCB on 31 December 2026 | |
| --- | --- |
| Bare boards, 4 layers, gold finish | 25.70 |
| Fitting the parts, with fees | 47.36 |
| Main chips from Avnet, through JLCPCB's Global Sourcing (minimum of 7) | 94.02 |
| SE052F security chips, JLCPCB's own pre-order | 39.92 |
| All other fitted parts | 69.18 |
| **Fitted boards, before shipping and GST** | **276** |

The rest is the same as in the [cost comparison](costs.md): W72 chips and boards, screens, switches and keycaps, spacers, coin cells, shipping and GST.

**How firm this is**

- These files were uploaded to JLCPCB's quote page with an account signed in. Its page showed US$152.67 for 5 fitted boards. That leaves out the SE052F and uses a similar 64-leg chip at US$13.52 in the main chip's place, because neither real chip can be quoted there until it is bought.
- I took out the stand-in's cost, then added the two real chips and the SE052F's US$3.09 fee.
- Nothing was ordered or put in the cart. PCBWay isn't priced for rev B.
- Shipping, spacers, coin cell parts and local postage are allowances.

## How it fits

- **Front:** 20 keys at the normal 19.05 mm spacing, APPROVE at the top right, the screen, and two lights at the top left. You solder these by hand.
- **Back:** every factory-fitted part, so JLCPCB does one side only. You add the coin cell holder and the daughter board socket.
- **Screen:** it plugs in upside down, with its pins at the bottom, and hangs about 8 mm past the top edge. The firmware turns the picture round. It clears the 7-8-9-F keycaps by about 0.9 mm, from [the drawings of two screen makers](https://github.com/Ziggista/HSM-lol/pull/9). Measure your screens before ordering.
- **Daughter board:** it stands on 11 mm spacers over the back of the keys.
- **Ports:** PC on the left and SERIAL on the right, seen from the front. Both sit on the back face.
- A case has to leave about 17 mm behind the board.

## Second USB port

The CH340C runs from the box's own 3.3 V, so the PC sees the port only while the box is on, and that port never powers the box. It carries text only. It can't debug or reprogram the main chip, which still has its own debug holes.

## Checks

| Check | Result |
| --- | --- |
| KiCad circuit check | 0 errors |
| KiCad board check | 0 unconnected, 0 spacing errors, circuit and board match. 12 warnings, all about printed labels |
| Keys, in a model of the wiring | 20 of 20 keys read as their own place, and all 190 pairs read correctly. Three at once can misread, as on rev A |
| JLCPCB placement preview | Part angles looked right except the 64 MB flash, which I corrected afterwards and haven't looked at again. The SE052F can't be shown there, so its angle is from rev A's working |

**Not checked:** anything on a real board, and how the second port's wires behave at full speed.

## Files

- [Circuit](schematic.pdf) and [KiCad project](kicad/)
- [Factory files](fab/): board files, parts lists and placement
- [Cost comparison](costs.md) with one board, two boards, other keypads and hot plate fitting
- [Scripts](scripts/): `design5b.py` is the one list of parts, nets and positions. The others draw the circuit, route the board and write the factory files, in the way that rev A's `build.sh` describes.
