# KiCad parts for "Large"

3D models, footprints and a screen symbol for parts that KiCad 9 doesn't cover. Made for "Large" rev B, and they fit rev A too.

**Work in progress.** The sizes in [`parts.json`](parts.json) are being checked against each maker's drawing. The table says which are done.

| Part | In here | Sizes from | Checked against the maker's drawing |
| --- | --- | --- | --- |
| 1.3 inch SH1106 I2C screen module | Model, footprint, 2 symbols | EastRising ER-OLEDM013-1 data sheet, 2019-08-14, read as text | Not yet: the pin row's distance from the top edge (1.8 mm) is a guess |
| USB-C socket, HRO TYPE-C-31-M-12 | Model, footprint | Published readings of HRO's 2020-12-08 drawing | Not yet |
| Button, XKB TS-1187A-B-A-B | Model | Part listing, KiCad's pads | Not yet: button width and lead shape are guesses |
| Coil, Murata DFE201612P | Model | Murata's catalogue page | Sizes yes, as text |
| NXP MCX W72, SOT619-17 | Model | This project's footprint | Not yet: height is a guess |
| NXP SE052F, SOT917-7 | Model | This project's footprint | Not yet: height is a guess |
| Winbond W25Q512JV, 8 x 6 mm WSON | Model | KiCad's footprint | Not yet: height is a guess |
| CR2032 cell | Model | Standard cell size | Not needed |
| 5-pin MX key switch, yellow stem | Model | Cherry's published MX sizes, simplified shape | Not yet |
| 1u keycap | Model | A plain cap of typical size, no one maker's | Not needed |
| Kailh CPG151101S11 switch socket | Model | A published reading of Kailh's drawing | Not yet |

The CH340C, the TS-1187A's footprint and the Keystone 3034 holder are already in KiCad 9.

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

Everything in this folder was drawn for this project and is under its [MIT License](../LICENSE). No model or footprint was copied from KiCad or from a maker. KiCad's own library is CC-BY-SA, so this library points to KiCad's models where it uses them and doesn't include them.
