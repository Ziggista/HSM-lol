# Two W72 chips in one "Large"

**Yes, it should work on the boards as already drawn: one W72 daughter board in each socket.** The main chip can talk to each one separately. No board changes are needed, but the W72 firmware needs three. This comes from reading the circuit, the firmware and NXP's documents. Nothing has run on a real W72.

## How the main chip tells them apart

| Signal | Shared or separate | What it means |
| --- | --- | --- |
| Chip select | **Separate**, PA4 and PB2 | The main chip picks one W72 at a time |
| Clock, data in, data out | Shared | Only one message at a time, but both chips can compute at once |
| "Ready" line | Shared | The main chip sees that one is ready, then asks each which it was |
| Power on | Shared switch signal, separate current limits | They can't be power-cycled one at a time |

- **Fit:** the two 40 mm wide boards sit with a 4 mm gap between them.
- **Power:** NXP's highest listed running figure is 40 mA typical at 25 °C and 56 mA hot, so about 112 mA for two. Each socket allows about 270 mA and the 3.3 V supply is rated for 600 mA in total.

## Firmware changes

1. **Let go of the shared data line when not selected.** The version 4 firmware uses NXP's default setting, which keeps driving the line. With two chips they would fight. It is one setting, `kLpspiDataOutTristate`.
2. **Make "ready" low-active and open-drain, and add a "was it you?" question.** The first part was already needed for "Large".
3. **Let a chip start a new session without a hardware reset.** Today each session needs a reset, and here a reset hits both chips.

On the main chip, each socket needs its own pairing key and its own record of which chip holds which key. A key's encrypted copy opens only in the chip that made it, so swapped boards must be noticed.

## What two chips gain

| Idea | Verdict |
| --- | --- |
| Two separate jobs, such as a CA key in one and everyday signing in the other | **Best reason** |
| Carry on if one chip dies | **Partly.** Each chip needs its own key and its own certificate, made beforehand |
| Faster signing | Up to twice, if the W72 is the slow part. I found no published ML-DSA speed for it, so measure one first |
| One chip as the other's backup | **No.** NXP documents no way to copy an ML-DSA key between them |
| Two chips each holding half of one key | **No.** The W72 has no documented support for it |

**One dead chip can still stop the other.** If it jams the shared wires, unplug it and the other should carry on.

## Two boards, or two chips on one board?

| | One chip on each of two boards | Two chips on one board |
| --- | --- | --- |
| New design | None | New daughter board |
| Telling chips apart | Each socket has its own select | A socket has one select, so one chip would have to relay for the other |
| One chip burns out | Swap one small board | Both chips are on the board you swap |
| Sockets used | Both | One, leaving one free |

**Use two boards.** Two on one board only makes sense if you want a socket free for another kind of chip.

## Effect on the price

| | W72 chips | Bare boards | Extra cost |
| --- | --- | --- | --- |
| Current order: one per box, 4 spare chips | 12 | 15 | none |
| Two in all 8 boxes, 4 spare chips | 20 | 20 | **about A$130** |

That takes the total to about **A$1,590 through JLCPCB** or **A$1,820 through PCBWay**. The extra is 8 chips at US$7.45, about US$13 of small parts, a few dollars of bare boards, and GST. The price for 20 bare boards is my estimate, not read from a calculator.

**The current order is enough to try it.** Eight chips go to the 8 boxes, and the 4 spares can double up some of them. I'd prove one box with two chips first, then buy more chips.

## Sources

- Circuit: the netlists in `kicad/` and `daughter-boards/nxp-w72/kicad/`
- W72 firmware: `w72/target/board.c` and `w72/README.md` on branch `claude/project-thread-cez963`
- NXP's default setting: [fsl_lpspi.c](https://github.com/nxp-mcuxpresso/mcux-sdk/blob/main/drivers/lpspi/fsl_lpspi.c), and [the same clash reported on another NXP chip](https://community.nxp.com/t5/Model-Based-Design-Toolbox-MBDT/S32K144-LPSPI-Peripheral-Chip-Select/td-p/784864)
- Current: [NXP's data sheet table](https://docs.nxp.com/bundle/MCXW72/page/topics/power_consumption_operating_behaviours_new.html)
