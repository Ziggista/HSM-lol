# Tamper-evident case for board version 3

**Not printed yet.** A computer check found no overlaps between the case, the button and a simplified model of the board. Print one and try it before making a batch.

| File | Part |
| --- | --- |
| `base.stl` | Bottom half |
| `lid.stl` | Top half, already turned over for printing |
| `approve-button.stl` | Button cap, held in by its flange |
| `make_case.py` | The script that makes all three, if the board changes |

Closed size is about 67.9 × 38.6 × 11.7 mm.

## How it shows tampering

- The halves overlap, and the USB opening has a collar around the socket, so there's no straight gap to slide a tool through.
- The lights glow through 0.6 mm of plastic instead of holes.
- The reset, boot and debug points can't be reached from outside.
- Each long side has a 24 × 8 mm recess for a seal label across the join. Use numbered labels that tear or leave a mark when peeled, and record both numbers for each board.

**This shows opening; it doesn't prevent it.** Someone careful with heat or a new set of labels may get past it, and numbers only help if they're checked. For stronger evidence, also put a drop of coloured epoxy over each screw. It hasn't been tested against any standard.

## Print and assemble

1. Print in dark, opaque plastic, 0.2 mm layers, at least 4 solid layers top and bottom. No supports should be needed except perhaps at the USB opening. Print the lid in a colour that lets a little light through at 0.6 mm; test this first.
2. Finish testing, loading and locking the board. Afterwards, the boot button can't be reached.
   **Firmware updates on a sealed board depend on a restart-into-update command that is only requested so far.** Until it exists, an update means opening the case and fitting new labels.
3. Drop the button cap into the lid from inside, flange towards the board.
4. Put the board in the base and close the lid.
5. Fit four M2 × 8 mm self-tapping screws from below. Don't overtighten.
6. Check that APPROVE clicks, both lights show and a USB cable goes fully in.
7. Fit the two labels and write down their numbers.

To rebuild after a board change: `pip install manifold3d trimesh numpy`, then `python make_case.py <output folder> <board .kicad_pcb file>`. The sizes at the top of the script must match the board.
