# Rev C: how real is each part in the pictures?

Checked 31 December 2026. Every fitted part has a 3D model with its real outside size. Two are typical shapes in place of an exact one: the keycaps and the key switches. No part has been measured by hand, because none has been bought.

Sizes are length x width x height in mm.

## Drawn from the maker's own sizes

| Part | Size | Source |
| --- | --- | --- |
| USB-C sockets (HRO TYPE-C-31-M-12) | 8.94 x 7.35 shell, 3.26 above the board | HRO drawing, 2020-12-08 |
| RESET, APPROVE and BOOT buttons (XKB TS-1187A) | 5.1 x 5.1 x 1.5 | XKB drawing |
| W72 (MCXW727AMFTBT) | 7.0 x 7.0 x 0.85 | NXP SOT619-17(D). The chip's own (DD) drawing [agrees](../w72-package-drawing.md) |
| SE052F | 4.0 x 4.0 x 0.85 | NXP SOT917-7 |
| 64 MB flash (W25Q512JV) | 8.0 x 6.0 x 0.75 | Winbond data sheet |
| Coil (DFE201612P) | 2.0 x 1.6 x 1.2 | Murata sheet |
| Small lights (KT-0603G and KT-0603R) | 1.6 x 0.8 x 0.6 | KENTO sheets. KiCad's own model is 1.1 tall, so I drew a new one |
| 1.3 inch screen module | 35.4 x 33.5 | DisplayModule and Zhongjingyuan drawings. Other sellers' modules may differ |
| CR2032 cell | 20 x 3.2 | Panasonic sheet |

## KiCad's model, compared with the maker's sizes

| Part | Model | Maker |
| --- | --- | --- |
| DIP switch (Kingtek DSHP08TS) | 11.76 long | 11.74 long |
| Coin cell holder (Keystone 3034) | 23.24 x 16.41 x 4.00 | 23.24 x 16.41 x 4.06 |

## KiCad's model for the standard package

These sizes are fixed by the package standard, and I didn't compare them with each maker's drawing: main chip (LQFP-64), backup chips (SOIC-8), CH340C (SOIC-16), TCA9555 (TSSOP-24), the small 3, 5 and 6 leg parts (SOT-23), crystals, resistors, capacitors, fuse (0805), 2.54 mm pin rows and sockets, and the 3 mm light on the key board.

## Typical shape, not the exact part

| Part | What it is | What could differ |
| --- | --- | --- |
| Keycaps | A plain 18 x 18 x 8 cap | Yours will be printed to your own shape |
| Key switches | Cherry MX sizes | No drawing was found for the Gateron Milky Yellow. MX-style switches share the board holes and the cap fitting |

## Drawn by eye

Colours, the lettering on chips and keys, the words on the screen, and small details such as the chip inside each light.

## Not shown as parts

Solder bridges, test points and mounting holes have no body. The eight empty 0 ohm places under the DIP switch and the W72's crystal place stay empty in a normal build. The five extra pin rows are holes in most pictures and are fitted in [headers.jpg](renders/headers.jpg).

## Do the parts fit together?

With both boards, the screen and all 21 keys stacked at these sizes, a check of each part's outside box found nothing overlapping. The boards sit 11 mm apart. This doesn't cover your case, solder height or cables.

**Some printed labels are covered or tight once the parts are on:** the pin names beside the key board socket are half hidden (they are also printed in full on the back), and one `W72` label sits tight against `1.1V`. This is only print, not wiring. The coin holder's label was partly covered too, and has moved clear to its left.
