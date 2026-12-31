# W72 package drawing check

Checked 31 December 2026 for the MCXW727AMFTBR and MCXW727AMFTBT (same chip, reel or tray). All sizes are in mm.

## Result

- **NXP hasn't published the SOT619-17(DD) drawing where I could find it.** The board's W72 footprint is therefore not confirmed against a (DD) drawing.
- **The footprint does match the drawing NXP tells W72 designers to use for now.** NXP's own [W72 board design page](https://community.nxp.com/t5/Wireless-Connectivity-Knowledge/The-best-way-to-build-a-PCB-first-time-right-with-KW47/ta-p/1899624), last updated 24 August 2026, gives the package as "SOT619-17(D) pending release of SOT619-17(DD)".
- **A photo of a real MCXW727AMFTBT fits the (D) sizes.** The centre pad measures about 5.63 square and the contacts about 0.45 x 0.28. See [Measured from a photo](#measured-from-a-photo-of-a-real-chip).
- **No board change is needed on this evidence.**
- **Risk that is left: small.** A photo is not NXP's drawing. See [What the gap means for ordering](#what-the-gap-means-for-ordering).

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

## Measured from a photo of a real chip

JLCPCB's page for the [MCXW727AMFTBT, C49310187](https://jlcpcb.com/partdetail/C49310187) has photos of the top and the underside. The top photo shows the W72 marking and mask set 3P57K. I flattened the perspective of the underside photo and used the 0.5 contact pitch as the ruler.

| | Photo, about | (D) drawing | Fits |
|---|---|---|---|
| Contacts | 48, 12 a side | 48, 12 a side | Yes |
| Centre pad | 5.63 square | 5.45 to 5.75 | Yes |
| Contact length | 0.45 | 0.35 to 0.55 | Yes |
| Contact width | 0.28 | 0.18 to 0.30 | Yes |
| Body, centre to edge | 3.47 | 3.5 | Yes |
| Dimples in the contact ends | Visible | Shown | Yes |

- I estimate the error at about 0.05. The four sides agreed on the pad size to within about 0.02 when averaged.
- Contact length assumes the body edge is 3.5 from the centre.
- JLCPCB says its images are for reference only. The underside carries no marking, so I'm relying on it being the same chip as the top photo.
- Height, flatness and tolerances can't be read from a photo.

## Is (DD) likely to differ?

Not in a way the board would notice, going by the photo. The package itself has changed inside, though:

- **The W72's metal frame is not the one in the W71.** NXP's material declarations list 41.2 mg of copper alloy frame with silver plating for the [W72](https://www.nxp.com/webapp/chemical-content/MCXW727AMFTBR.html), and 78.6 mg with nickel, palladium and gold for the [W71](https://www.nxp.com/webapp/chemical-content/MCXW716CMFTAR.html), which uses (D). That could be why it has a new drawing name. It also means "pin-to-pin compatible" was not enough evidence by itself, which is why the photo matters.
- **The same renaming on a sister package changed no size on the main outline page.** [SOT618-13](https://www.nxp.com/docs/en/package-information/SOT618-13.pdf) and [SOT618-13(DD)](https://www.nxp.com/docs/en/package-information/SOT618-13(DD).pdf) are both drawing 98ASA01025D, at revisions O and A. I compared page 2 of each.

**Don't borrow another (DD) drawing.** [SOT619-26(DD)](https://www.nxp.com/docs/en/package-information/SOT619-26(DD).pdf) is also 7 x 7 with 48 contacts at 0.5, but its centre pad is only 4.5 to 4.7 and most of its contacts are 0.75 to 0.85 long.

## What the gap means for ordering

The danger was a smaller centre pad or longer contacts, which could solder badly or short underneath where it can't be seen. The photo shows neither, so I wouldn't hold the order for the missing drawing.

Two cheap checks are still worth doing, because a fitted board can't be corrected afterwards:

1. **Measure one real chip** if any pass through your hands before fitting: centre pad 5.45 to 5.75 square, contacts 0.35 to 0.55 long and 0.18 to 0.30 wide.
2. **Ask the assembly house** to check the W72 against the footprint, and to X-ray the first board's centre pad.

NXP support could also confirm that the (DD) land pattern is the same as 98ASA01307D.

## Not checked

- **UG10273, the MCX W72 Hardware Design Guide,** rev 1.1, 10 November 2025. NXP asks for a sign-in, and Chrome on this PC wasn't signed in. The W71 version of this guide prints the package drawing, so this one may too.
- NXP's design checklist, attached to its board design page, was searched. It asks whether the footprint is "strictly similar to the NXP reference" but gives no sizes.
- No chip has been measured by hand, only from the photo.
- SnapMagic had no footprint for the MCXW727CMFTBT. Other footprint libraries were not checked one by one.
