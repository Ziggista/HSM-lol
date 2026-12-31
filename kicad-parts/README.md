# KiCad parts for "Large"

3D models for parts that KiCad 9 has none for, plus a footprint and symbols for the screen. Made for "Large" rev B, and they fit rev A too.

![All the parts on a test board](images/all-parts.png)

| Part | In here | Sizes from |
| --- | --- | --- |
| 1.3 inch SH1106 I2C screen module | Model, footprint, 2 symbols | DisplayModule DM-OLED13-637 (2018-09-13, page 8). Zhongjingyuan's drawing agrees. Header height and pin length from EastRising ER-OLEDM013-1 (2019-08-14) |
| USB-C socket, HRO TYPE-C-31-M-12 | Model | HRO drawing rev A, 2020-12-08 |
| Button, XKB TS-1187A-B-A-B | Model | XKB drawing TS-1187A-X-X-X, A0 |
| Coil, Murata DFE201612P | Model | Murata J(E)TE243A-9101D-01 |
| NXP MCX W72, HVQFN48 | Model | NXP SOT619-17(D), 2018-10-23 |
| NXP SE052F, HVQFN20 | Model | NXP SOT917-7, 2024-03-27 |
| Winbond W25Q512JV, 8 x 6 mm WSON | Model | Winbond data sheet rev I, 2026-05-05, printed page 88 |
| 0603 lights, KENTO KT-0603G and KT-0603R | Models, green and red | KENTO sheets: 1.6 x 0.8 x 0.6 mm. KiCad's own 0603 light is 1.1 mm tall |
| CR2032 cell | Model | Panasonic CR2032 data sheet, 2026-02 |
| 5-pin MX key switch, yellow stem | Model | Cherry MX catalogue, page 1. Stands in for the Gateron Milky Yellow |
| Kailh CPG151101S11 switch socket | Model | Kailh KHA-PG1511-094EN rev B, 2019-01-03 |
| 1u keycap | Model | A plain cap of typical size, not any one maker's |

The CH340C symbol, the TS-1187A footprint and the Keystone 3034 holder are already in KiCad 9. Its TYPE-C-31-M-12 footprint is fine too: HRO's drawing shows longer slots at the mouth end, 1.40 mm against 1.20 mm, but the legs that go through them are 0.80 mm wide.

## Know before you use them

- **Screens differ between sellers.** The pin row is 2.0 mm below the top edge on both drawings we have. Other modules may differ, and some have power on pin 1 where others have ground. Check yours before connecting it. That is why there are two symbols.
- **The W72's sizes are from NXP's SOT619-17(D) drawing.** The chip's own (DD) drawing [agrees with them](../w72-package-drawing.md).
- **The Murata sheet lists the 2.2 uH part as DFE201612PD.** Only its size was used.
- **No Gateron drawing was found,** so the switch has Cherry's sizes.
- **Shapes are simplified.** Outside sizes, leads and pegs follow the drawings. Small details, such as the shell's latches and the shape of the switch housing, are drawn by eye.

## How they were checked

- Each model's sizes were compared with the maker's drawing listed above, apart from the keycap.
- For the eight parts that are soldered or pressed into the board, a script compared every lead and peg with KiCad's or this project's footprint. All sit within their pads and holes, some with no margin to spare.
- `attach_models.py` was run on both rev A boards. Pads and tracks were the same before and after.
- Nothing has been compared with a real part, because none has been bought.

## Use it

1. In KiCad, open Preferences > Configure Paths and add `HSM_PARTS_3D`, pointing at the `hsm-parts.3dshapes` folder. On the command line, add `-D HSM_PARTS_3D=/path/to/hsm-parts.3dshapes` to `kicad-cli pcb render`.
2. To use the footprints and symbols, add `hsm-parts.pretty` and `hsm-parts.kicad_sym` as libraries named `hsm-parts`.
3. To put the models on a board that already exists, run `attach_models.py` with KiCad's Python. It changes no pads or tracks.

```sh
python3 attach_models.py board.kicad_pcb board-3d.kicad_pcb --screen J2 --keycaps
```

## Change a size

Edit `parts.json`, then run:

```sh
pip install cadquery==2.8.0
python3 make_models.py        # all models, or name the ones you want
python3 make_footprints.py
```

## Licence

Everything in this folder was drawn for this project and is under its [MIT License](../LICENSE). No model or footprint was copied from KiCad or from a maker, and the makers' data sheets aren't included. KiCad's own library is CC-BY-SA, so this library points to KiCad's models where it uses them and doesn't include them.
