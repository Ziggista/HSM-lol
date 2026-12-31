# W72 package drawing check

Checked 31 December 2026 for the MCXW727AMFTBR and MCXW727AMFTBT (same chip, reel or tray). All sizes are in mm.

## Result

- **NXP hasn't published the SOT619-17(DD) drawing where I could find it.** The board's W72 footprint is therefore not confirmed against a (DD) drawing.
- **The footprint does match the drawing NXP tells W72 designers to use for now.** NXP's own [W72 board design page](https://community.nxp.com/t5/Wireless-Connectivity-Knowledge/The-best-way-to-build-a-PCB-first-time-right-with-KW47/ta-p/1899624), last updated 24 August 2026, gives the package as "SOT619-17(D) pending release of SOT619-17(DD)".
- **No board change is needed on this evidence.**
- **Before paying for fitted boards,** measure one real chip or get NXP's answer. See [What the gap means for ordering](#what-the-gap-means-for-ordering).

## Sizes in the (D) drawing, and the board

Source for the drawing columns: [SOT619-17(D)](https://www.nxp.com/docs/en/package-information/SOT619-17(D).pdf), package information dated 23 October 2018, drawing 98ASA01307D, revision O, dated 28 September 2018.

### The chip

| | Size | PDF page |
|---|---|---|
| Body | 7 x 7 nominal, edge profile tolerance 0.1 | 2 |
| Height | 0.8 to 1.0 (0.85 nominal, page 1) | 3 |
| Standoff | 0 to 0.05 | 3 |
| Contacts | 48, 12 a side | 1, 2 |
| Pitch | 0.5 | 2 |
| Contact width | 0.18 to 0.30 | 2 |
| Contact length | 0.35 to 0.55 | 2 |
| Centre pad | 5.45 to 5.75 square | 2 |
| Flatness of contacts and centre pad | 0.05 | 3 |
| Dimple in the contact ends | 0.15 wide, 0.1 high (reference) | 3 |
| Smallest metal gap | 0.25 | 7 |

### The footprint

I read these from the W72 as placed in `hsm-board-v5c/kicad/HSM5c.kicad_pcb` (U10, rev C) and in the v5a W72 daughter board. The two are the same.

| | (D) drawing | PDF page | Board | Match |
|---|---|---|---|---|
| Pads | 48 of 0.27 x 0.875, rounded ends | 5 | 48 of 0.27 x 0.875, oval | Yes |
| Pitch | 0.5 | 5 | 0.5 | Yes |
| Pad centre from chip centre | 3.463 | 5 | 3.4625 | Yes, rounded |
| Centre pad | 5.6 square | 5 | 5.6 square | Yes |
| Mask opening, pads | 0.37 x 0.975 | 4 | 0.05 added all round, so 0.37 x 0.975 | Yes |
| Mask opening, centre | 5.7 square | 4 | 0.05 added all round, so 5.7 square | Yes |
| Paste, centre | 9 of 1.46 square, 1.8 apart | 6 | 9 of 1.46 square, 1.8 apart | Yes |

NXP calls its land pattern a guideline, not a guarantee. It recommends a stencil 0.125 or 0.15 thick (page 6).

This agrees with what was already recorded: 7 x 7 body, 48 pads, 0.5 pitch, ground pad underneath. The SE052F uses a different package, SOT917-7, and isn't affected.

## What NXP says about (DD)

| Source | What it says |
|---|---|
| [MCX W72 data sheet](https://www.nxp.com/docs/en/data-sheet/MCXW72.pdf), rev 5, 28 July 2026, section 5.1 and Table 3 (page 7) | 48-pin package drawing is SOT619-17(DD). No sizes. |
| [KW47 data sheet](https://www.nxp.com/docs/en/data-sheet/KW47DS.pdf), the W72's automotive sister | Also SOT619-17(DD), no sizes |
| [NXP package search](https://www.nxp.com/packages/search?q=SOT619-17), 31 December 2026 | Lists SOT619-17 and SOT619-17(D) only |
| `SOT619-17(DD).pdf` at the address NXP uses for such files | Not found (404) |
| NXP W72 board design page, 24 August 2026 | (D), "pending release of" (DD) |
| [AN14802](https://www.nxp.com/docs/en/application-note/AN14802.pdf), rev 2.0, 17 July 2026, section 2 | 48-pin W71 and W72 are pin-to-pin compatible |
| [UG10146](https://www.nxp.com/docs/en/user-guide/UG10146.pdf), W71 design guide, rev 1.0, 10 September 2024, pages 2 to 4 | The 48-pin W71 is SOT619-17(D), shown with this same drawing and land pattern |

## Is (DD) likely to differ?

Probably not in any way the board would notice. This is my reading, not a statement by NXP:

- **The same renaming on a sister package changed no size on the main outline page.** [SOT618-13](https://www.nxp.com/docs/en/package-information/SOT618-13.pdf) and [SOT618-13(DD)](https://www.nxp.com/docs/en/package-information/SOT618-13(DD).pdf) are both drawing 98ASA01025D, at revisions O and A. I compared page 2 of each.
- **The plain [SOT619-17](https://www.nxp.com/docs/en/package-information/SOT619-17.pdf)** (98ASA00620D, revision B, 13 January 2016) has the same body, pitch and 5.6 nominal centre pad (5.5 to 5.7).
- **NXP describes the W71, which uses (D), as pin-to-pin compatible.** That covers which pin does what. It doesn't promise identical pad sizes.

**Don't borrow another (DD) drawing.** [SOT619-26(DD)](https://www.nxp.com/docs/en/package-information/SOT619-26(DD).pdf) is also 7 x 7 with 48 contacts at 0.5, but its centre pad is only 4.5 to 4.7 and most of its contacts are 0.75 to 0.85 long.

## What the gap means for ordering

If (DD) did have a different centre pad or contact length, the chip could solder badly or short underneath, where it can't be seen. The chance looks low, but a fitted board can't be corrected afterwards.

Either of these closes the gap:

1. **Measure one real MCXW727A.** The chips have to be bought before the order anyway. Check the body is 7.0 square, the centre pad is 5.45 to 5.75 square, and the contacts are 0.35 to 0.55 long and 0.18 to 0.30 wide.
2. **Ask NXP support** for the SOT619-17(DD) drawing, or for written confirmation that its land pattern is the same as 98ASA01307D.

## Not checked

- **UG10273, the MCX W72 Hardware Design Guide,** rev 1.1, 10 November 2025. NXP asks for a sign-in, and Chrome on this PC wasn't signed in. The W71 version of this guide prints the package drawing, so this one may too.
- The files attached to NXP's board design page, including its design checklist.
- No real chip has been measured.
