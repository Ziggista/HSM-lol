# Board scripts

The scripts used to make board version 3, kept so a later version can reuse them. They're working scripts, not polished tools: paths such as `/tmp/kc`, `/tmp/work` and `/w` are written into them, so change those first.

KiCad 9 runs from the Docker image `kicad/kicad:9.0`. In a cloud container, start `dockerd`, then mount the working folder:

`docker run --rm --network none -v /tmp/kc:/w -w /w/v3 kicad/kicad:9.0 sh ../run6.sh`

| File | Use |
| --- | --- |
| `gen_sch.py`, `gen3_sch.py`, `k.py` | Edit the schematic as text. `gen3_sch.py` reuses part of `gen_sch.py`, and `k.py` reads KiCad's file format |
| `gen3_pcb.py`, `paths3.json` | Turn the version 2 board into version 3: parts, tracks, outline and ground vias |
| `pads.py` | Match the U6 and L1 pads to the makers' drawings, and move what they hit. Run once, on the board as it was before that change |
| `polish.py`, `polish2.py` | Clear leftover track stubs and clipped printing |
| `fill.py`, `run3.sh`, `run4.sh`, `run6.sh`, `exp.sh` | Refill copper, run KiCad's checks and export the factory files |
| `drc.py` | Print KiCad's check results |
| `bom3.py` | Write the parts list and part positions, with the turns JLCPCB's library needs |
| `rot.py`, `cplcheck.py` | Compare JLCPCB's part footprints with the board. They need footprint data fetched from `easyeda.com/api/products/<part number>/components` |
| `gerb.py` | Open the factory files with a second program (`pip install gerbonara`) |

Two traps:

- A ground fill must be redone after the board file is reloaded, or KiCad's check reports false errors.
- KiCad's part angles aren't JLCPCB's. Five chips on version 3 would have been a quarter turn out.
