# W72 package drawing check

Checked 31 December 2026 for the MCXW727AMFTBR and MCXW727AMFTBT (same chip, reel or tray). All sizes are in mm. Tracked in [issue 13](https://github.com/Ziggista/HSM-lol/issues/13).

## Result

- **The rev C footprint is confirmed against NXP's SOT619-17(DD) drawing.** Pads, centre pad and solder paste all match. The pad mask openings are 0.0125 shorter at each end, which I don't expect to matter.
- **The footprint needs no change.**
- **One separate point needs a decision before ordering fitted boards:** all nine ground holes under the W72 sit inside the solder paste openings. See [Ground holes](#ground-holes-under-the-chip).

## Sources

- **(DD):** drawing 98ASA02055D, revision O, 21 February 2023. It is printed in NXP's UG10273, MCX W72 Hardware Design Guide, rev 1.1, 10 November 2025, which needs an NXP sign-in. The guide shows drawing pages 1, 3, 4 and 5 of 7.
- **(D):** [98ASA01307D](https://www.nxp.com/docs/en/package-information/SOT619-17(D).pdf), revision O, 28 September 2018. The footprint was drawn from this one.
- **Board:** U10 in `hsm-board-v5c/kicad/HSM5c.kicad_pcb`.

## The chip

| | (DD) | UG10273 page | (D) |
|---|---|---|---|
| Body | 7 x 7 | 3 | 7 x 7 |
| Height, nominal | 0.85 | 2, 3 | 0.85 |
| Contacts and pitch | 48 at 0.5 | 3 | 48 at 0.5 |
| Contact width | **0.20 to 0.30** | 3 | **0.18 to 0.30** |
| Contact length | 0.35 to 0.55 | 3 | 0.35 to 0.55 |
| Centre pad | 5.45 to 5.75 square | 3 | 5.45 to 5.75 square |

Height limits, standoff and flatness are on drawing pages the guide leaves out. For (D) they are 0.8 to 1.0, 0 to 0.05, and 0.05.

## The footprint

| | (DD) | UG10273 page | Rev C board | Match |
|---|---|---|---|---|
| Pads | 0.27 x 0.875, rounded ends | 5 | 0.27 x 0.875, oval | Yes |
| Pad centre from chip centre | 3.463 | 5 | 3.4625 | Yes, rounded |
| Centre pad | 5.6 square | 5 | 5.6 square | Yes |
| Mask opening, pads | 0.37 x **1.0** | 7 | 0.37 x **0.975** | 0.025 shorter |
| Mask opening, centre | 5.7 square | 7 | 5.7 square | Yes |
| Paste, pads | 0.27 x 0.875 | 9 | Same as the pads | Yes |
| Paste, centre | 9 of 1.46 square, 1.8 apart | 9 | 9 of 1.46 square, 1.8 apart | Yes |
| Stencil thickness | 0.125 or 0.15 | 8, 9 | Set when ordering | |

The board's mask opening still clears the copper by 0.05 all round. NXP calls these figures a guideline.

## Ground holes under the chip

| | Rev C | NXP's FRDM-MCXW72 board (UG10273, page 13) |
|---|---|---|
| Holes | 9, in a 3 x 3 grid 1.6 apart | 12, in a 3 x 4 grid |
| Drill | 0.3 | 0.25 (page 4) |
| Position | All nine inside the paste openings | Between the paste openings |
| Centre paste | 9 larger squares | 20 smaller rectangles |

- **Solder:** molten solder can run down an open hole that sits in the paste, leaving less under the chip. I found nothing in the board files asking for the holes to be filled.
- **Radio:** NXP "strongly recommends" copying its own board's centre pad area, hole positions included, and says changes may reduce performance (page 13). This matters if the radio is used.

Either of these would deal with the solder:

1. **Order the holes filled and capped.** The layout stays as it is.
2. **Move the holes between the paste openings.** At 0.34, the gaps in the present paste pattern are narrower than the 0.5 hole pads, though wider than the 0.3 drill. Copying NXP's holes and paste pattern together also follows its radio advice.

## Supporting check: a photo of a real chip

Before the guide was available, I measured the underside photo on JLCPCB's page for the [MCXW727AMFTBT](https://jlcpcb.com/partdetail/C49310187), using the 0.5 pitch as the ruler. The centre pad came to about 5.63 square and the contacts about 0.45 x 0.28, with an estimated error of 0.05. All are inside the (DD) limits.

## Not checked

- Drawing pages 2, 6 and 7 of 98ASA02055D, which the guide doesn't include.
- A chip measured by hand.

The rest of UG10273, on the power supply, crystal and antenna, is compared with the board in the [circuit check](w72-circuit-check.md).
