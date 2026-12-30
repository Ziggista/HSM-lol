# RP2354A lab board: factory files (version 1, superseded)

**Use [version 3](../hsm-board-v3/README.md) instead.** This version runs its colour LED from 5 V with 3.3 V signals, which is outside the LED's ratings.

**Untested.** Nobody has built this exact version. KiCad's design-rule and electrical checks report no errors, but that doesn't prove a board works. Read the [build plan](../hsm-board-build-plan.md) first.

Based on [jenschr/RP2354A v1.1](https://github.com/jenschr/RP2354A), commit c6c1781, © 2026 Jens Chr Brynildsen, MIT licence (see `LICENSE`).

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: 2 layers, 40 × 23.2 mm, 1.6 mm thick |
| `bom-jlcpcb.csv` | Parts list with JLCPCB part numbers |
| `cpl-jlcpcb.csv` | Part positions |
| `schematic.pdf`, `board-top.png` | For reading and checking |
| `kicad/` | Editable KiCad 9 project |

## Changes from the original

| Part | Was | Now | Why |
| --- | --- | --- | --- |
| C42 | Missing | 4.7 µF from USB power to ground, next to U2 | The regulator's datasheet circuit has an input capacitor; the original board had none |
| C5, C6 | 10 pF | 15 pF | Matches Raspberry Pi's circuit for this crystal |
| R50, R51 | 33 Ω | 27 Ω | Matches Raspberry Pi's USB circuit |

The USB connector (J1) and pin headers (J2 to J4) are deliberately left out of both CSV files. You solder those.

## Known limits

- No surge protection on the USB lines.
- The USB connector's metal shell isn't connected to ground.
- Part rotations come straight from KiCad. JLCPCB's preview may show some parts turned, so check them there.
