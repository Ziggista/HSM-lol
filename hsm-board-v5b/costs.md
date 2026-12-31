# "Large" rev B: what a box costs

**Prices only. Nothing has been ordered.** This is the comparison made before rev B was drawn. The one-board version has since been [drawn, routed and priced](README.md#price) at about A$176 a box with soldered mechanical keys, against A$178 worked out here. All figures are for 5 boxes, include GST and spares, and leave out cases. US$1 is taken as A$1.54.

Rev B is [rev A](../hsm-board-v5a/README.md) with three changes: a second USB-C port in place of the RJ45 console, one daughter board slot in place of two, and a smaller board. Rev A stays as it is, so it is easy to go back.

## The choices

| 5 boxes | Total A$ | A$ a box |
| --- | --- | --- |
| Rev A, as quoted | 995 | 199 |
| Rev B on two boards: main board and keypad | 960 | 192 |
| **Rev B on one board, 100 × 100 mm** | **910** | **182** |
| Rev B on one board, 100 × 116 mm | 950 | 190 |
| Rev B on one board, 100 × 100 mm, parts fitted by you on a hot plate | 900 | 180, plus tools |

**100 × 100 mm is the line that matters.** A 4-layer board up to that size is US$25.70 for 5 with a gold finish. At 100 × 116 mm it is US$50.10. Shrinking the main board alone saves 30 US cents.

To fit in 100 × 100 mm, the screen has to hang about 10 mm past the top edge. The layout has since shown that it fits, hanging about 8 mm past the edge.

## One board or two

| | One board | Two boards |
| --- | --- | --- |
| Cost a box | A$182 | A$192 |
| Case depth, my estimate | about 35 mm | about 50 mm |
| If a chip or the board fails | The whole box, keys included | Swap one board |
| Where the chips go | On the back, behind the screen and between the key rows | Anywhere on the main board |
| Factory-fitted parts | All on the back, one pass | All on the front of the main board, one pass |
| Hand work | Keys go on after the factory parts | The same, plus the cable headers |
| Reusing the keypad for another version | No | Yes |

## What each change does, per box

| Change | A$ |
| --- | --- |
| Remove the RJ45 jack and its RS-232 parts | saves about 8 |
| Add the second USB-C port with a CH340C serial chip | adds about 3 |
| Remove slot 2 | saves about 1 to 2 |
| One 100 × 100 mm board in place of two | saves about 10 |

**Given up:** direct connection to Cisco-style console gear, and a second security chip at the same time.

**The second port is for serial only.** It doesn't power the box. The serial chip runs from the box's own 3.3 V, so the PC sees the port only while the box is on.

**Chip debugging over that port** is possible with a CH347F in place of the CH340C. It adds about A$4.40 a box. [OpenOCD](https://openocd.org/doc/html/Debug-Adapter-Configuration.html) lists it as a supported adapter. I'd leave it out, because the debug holes are already on the board and one probe serves every box.

Debugging is safe only after locking. At protection level 2 the main chip [switches its debug port off for good](https://www.st.com/resource/en/reference_manual/rm0456-stm32u5-series-armbased-32bit-mcus-stmicroelectronics.pdf), unless an unlock password was set first. Before locking, anyone with a cable in that port controls the box.

## Where the money goes, one-board rev B

| Rank | Part | A$ a box | Best cut |
| --- | --- | --- | --- |
| 1 | Main chip | 32 | The shop's minimum is 7, so 2 are spares. A run of 7 boxes brings it to about 23 |
| 2 | Keys, caps, sockets, lights, postage | 30 | See the keypad table |
| 3 | W72 daughter board | 26 | Fit it in 2 boxes only: about 13 less a box |
| 4 | Other fitted parts | 24 | 14 of this is the 64 MB flash. The 32 MB one saves about 8 |
| 5 | JLCPCB's fitting | 17 | A standard BOOT button saves about 2 |
| 6 | SE052F security chip | 14 | None found at JLCPCB |
| 7 | Screen | 12 | |
| 8 | Shipping, allowance | 10 | |
| 9 | Bare board | 9 | |
| 10 | Spacers, sockets, coin cell and holder | 9 | |

**The biggest cost is the main chip. The best single cut is the W72,** because the slot stays on every box and a W72 can be added later. The main chip can do ML-DSA signing in software.

## Cheaper keypads

| Keypad | A$ a box saved | What you give up |
| --- | --- | --- |
| Mechanical switches, soldered straight in | 4 | Swapping a switch without soldering |
| 12 mm push buttons with coloured caps | 8 | Printed key names on the keys, keyboard feel |
| 4 × 4 stick-on membrane pad with 5 small buttons | 20 | Feel. The pad says 0 to 9, A to D, `*` and `#`, so E and F need labels |
| 21 tiny buttons fitted by JLCPCB | 27 | Feel. They are 5 mm wide, with names printed on the board. They must face the front, so the chips move to the front too or fitting costs more |

With the membrane pad the board can shrink to the main board alone, about A$162 a box. The last two rows use an allowance of A$15 for lights, headers and postage.

## Fitting the parts yourself

| 5 boxes, A$ | JLCPCB fits | You fit |
| --- | --- | --- |
| Total | 910 | 900 |
| Spare small parts | JLCPCB's own allowance | 1 or 2 of each chip, 100 of each small part |
| Wait for parts | About 5 weeks: main chip 8 to 15 business days, SE052F about 14 days, then fitting | About 2 weeks |

**It saves only about A$2 a box.** JLCPCB charges about US$51 to fit 5 boards. Buying 6 main chips in small numbers costs US$107 at Mouser, against US$94 for 7 through JLCPCB, and there is a stencil and a second parcel to pay for.

**One-off tools, about A$320:** a 200 × 200 mm hot plate (a 946C was about A$279 on [eBay](https://www.ebay.co.uk/itm/389011043150)), [solder paste](https://www.jaycar.com.au/solder-paste-smd-syringe-15g/p/NS3046) at A$17.50 and [flux](https://www.jaycar.com.au/solder-flux-paste-50g-tub/p/NS3070) at about A$23. At A$2 a box that takes about 160 boxes to pay back. Small USB plates are 30 to 50 mm wide, too small for this board. The 946C is a cheap imported mains appliance, so check that it is earthed.

**It could get better.** [ST's own shop](https://estore.st.com/en/stm32u5a5rjt6q-cpn.html) lists the main chip at US$12.15 and [NXP's](https://www.nxp.com/part/SE052F2HN2) lists the SE052F at US$3.52. That would save up to A$20 a box before postage from two more shops, which I couldn't see.

**Hard to do by hand:**

- SE052F and the 64 MB flash: their pads are underneath, so you can't see the joints.
- Main chip: 64 legs, 0.5 mm apart. Bridges are likely, and fixable with flux and braid.
- USB-C sockets: fine legs at the back.
- About 55 resistors and capacitors 1 mm long on each board.

**You need some of this anyway.** The W72 boards are yours to solder in every version, and that chip also has its pads underneath. Hot air or a small plate does those.

## How firm this is

- Read at JLCPCB on 31 December 2026, signed in: board prices for each size, and fitting for 5 boards with rev B's parts list. I used rev A's board drawing to get the fitting price, because rev B isn't drawn.
- Added by hand, as for rev A: the main chip, the SE052F and the CH340C, with their fees.
- The stencil is US$7.22 there. The small parts are JLCPCB's prices for the same parts; LCSC sells them loose.
- Main chip and SE052F prices at Mouser, ST and NXP are from stored copies of their pages, not live.
- Allowances: shipping, spacers, coin cell parts, jacks, headers and local postage.
- PCBWay isn't priced for rev B.
