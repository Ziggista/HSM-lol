# RP2354A HSM board, version 2: factory files (superseded)

**Use [version 3](../hsm-board-v3/README.md) instead.** It adds a certified security chip and fixes the USB socket, which sits 0.15 mm behind the board edge here.

**Untested.** Nobody has built this board. KiCad reports no design-rule or electrical errors, nothing unconnected, and a schematic that matches the board. That doesn't prove it works. Read the [build plan](../hsm-board-build-plan.md) first.

Based on [jenschr/RP2354A v1.1](https://github.com/jenschr/RP2354A), commit c6c1781, © 2026 Jens Chr Brynildsen, MIT licence (see `LICENSE`).

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files: 2 layers, 63.8 × 23.2 mm, 1.6 mm thick |
| `bom-jlcpcb.csv` | Parts list with JLCPCB part numbers (50 parts, 20 types) |
| `cpl-jlcpcb.csv` | Part positions |
| `schematic.pdf`, `board-top.png` | For reading and checking |
| `kicad/` | Editable KiCad 9 project |

## What changed from version 1

| Change | Why |
| --- | --- |
| Two M95P08 storage chips (U3, U4), each on its own bus | Two extra copies of the keys, so one failed or shorted chip can't take out both |
| USB-C socket is now TYPE-C-31-M-12, fitted at the factory | JLCPCB fits it in the cheaper Economic service |
| Surge protection (U5) and a 500 mA resettable fuse (F1) | Boards that get carried around will see static and bad cables |
| Green and red lights (D1, D2) replace the colour LED | The old LED's data signal was below its rated level |
| APPROVE button (SW3) | A real button that firmware can require before signing |
| USB shell tied to ground, four M2 screw holes | Sturdier, and easier to put in a case |

## Pins for the firmware

| Pins | Use |
| --- | --- |
| GPIO12, 13, 14, 15 | Copy A (U3), SPI1: MISO, CS, SCK, MOSI |
| GPIO4, 5, 6, 7 | Copy B (U4), SPI0: MISO, CS, SCK, MOSI |
| GPIO16 | APPROVE button to ground, so use the internal pull-up |
| GPIO17, GPIO18 | Green and red lights, on when high |

CS, W and HOLD on each storage chip have 10 kΩ pull-ups. Don't use the chips' quad mode.

## Known limits

- The empty header holes marked 04 to 07 and 12 are wired to the storage chips. Leave them empty.
- The storage chips' signals pass under the crystal on the back of the board. They're slow and brief, but check the clock on the first boards.
- The inductor (L1) sits on standard 0805 pads. It should solder, but I haven't compared them with the maker's drawing.
- Pin headers J2 to J4 are left out of both CSV files.
- Part rotations come straight from KiCad. Check them in JLCPCB's preview, especially U3, U4, U5, U14, D1, D2, J1, L1 and Y1.
