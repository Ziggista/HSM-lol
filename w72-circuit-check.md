# W72 circuit check against NXP's hardware guide

Checked 31 December 2026 for the MCXW727A on the rev C board (`hsm-board-v5c`, U10). Versions 4 and 5a wire the chip the same way. This follows the [package drawing check](w72-package-drawing.md), which covered the footprint and the area under the chip.

## Result

- **Power: the wiring matches NXP's.** The board uses the supply arrangement the data sheet calls LDO mode, and every unused pin is connected as the data sheet asks.
- **Power: the one missing part is now fitted.** The data sheet lists a 0.1 µF capacitor on the chip's 1.8 V output (pin 22) beside the large one, and NXP fits one on its own board. Rev C now has it too (`C85`), 1.6 from the pin. Versions 4 and 5a don't have it.
- **Crystal: nothing to compare yet.** The crystal position is empty on purpose. The guide's crystal advice only matters if one is fitted, and two points of it are not met. See [Crystal](#crystal).
- **Antenna and radio: not applicable.** The radio pins are left open, which is what the data sheet requires when the radio isn't used. Most of the guide is about the radio and doesn't apply to this board.
- **Nothing here blocks an order.** One thing should be measured on the first board: the 3.3 V supply when the W72 is switched on. See [Switch-on current](#switch-on-current).

## Sources

- **Guide:** NXP UG10273, MCX W72 Hardware Design Guide, rev 1.1, 10 November 2025. It needs an NXP sign-in and is NXP's copyright, so it isn't in this repository.
- **Data sheet:** [MCXW72](https://www.nxp.com/docs/en/data-sheet/MCXW72.pdf), Rev. 5, 28 July 2026.
- **NXP's own board:** FRDM-MCXW72 design files, 91744 rev D, October 2025. They need the same sign-in and aren't in this repository either.
- **Board:** `hsm-board-v5c/kicad/HSM5c.kicad_pcb` on `main`. Pins, nets and distances were read from the file by script.

## Power

The guide's power section (6.1.2, pages 14 and 15) covers only the DC-DC converter: a 1 µH inductor and where to put its capacitors. Rev C doesn't use the converter, so there is no inductor and that section doesn't apply. The comparison below is with the data sheet instead.

**Supply arrangement.** In LDO mode the data sheet (section 3.2.7, page 19) puts 3.3 V on six supply pins. The board does the same.

| Pin | Name | Data sheet, LDO mode | Rev C | Match |
|---|---|---|---|---|
| 4 | VDD_IO_ABC | 3.3 V | 3.3 V | Yes |
| 6 | VDD_SWITCH | 3.3 V | 3.3 V | Yes |
| 15 | VDD_LDO_CORE | 3.3 V | 3.3 V | Yes |
| 21 | VDD_IO_D / VDD_DCDC | 3.3 V | 3.3 V | Yes |
| 29 | VDD_ANA | 3.3 V | 3.3 V | Yes |
| 34 | VDD_RF | 3.3 V | 3.3 V | Yes |

**Unused pins.** From the data sheet's table 58, pages 70 to 72.

| Pin | Name | Data sheet | Rev C | Match |
|---|---|---|---|---|
| 7 | VOUT_SWITCH | Float | Open | Yes |
| 19 | VSS_DCDC | Ground | Ground | Yes |
| 20 | DCDC_LX | Float | Open | Yes |
| 30 | VREFO | Float | Open | Yes |
| 31, 32, 33 | 32 MHz crystal | Float | Open, to an empty crystal position | Yes |
| 35 | ANT_2P4GHZ | | Open | |
| 36 | VPA_2P4GHZ | Must float when the radio isn't used | Open | Yes |
| 5 | SWITCH_WAKEUP_B | Float, with the internal pull-up turned on | Open | Yes, if the firmware turns the pull-up on |
| 24 | NMI | 10 kΩ pull-up, or turned off | 10 kΩ to 3.3 V | Yes |

**Capacitors on the chip's own regulators.** From tables 15 and 17, pages 17 and 18.

| Output | Data sheet | Rev C | Match |
|---|---|---|---|
| Core, pins 16 and 41 | 3.7 to 10 µF, and 0.1 µF | 4.7 µF + 1 µF + 0.1 µF | Yes |
| 1.8 V, pin 22 | 1.5 to 10 µF, and 0.1 µF | 4.7 µF + 0.1 µF | Yes, since `C85` was added |

`C85` sits 1.6 from pin 22, and the 4.7 µF is 3.4 away.

**NXP's own board, FRDM-MCXW72.** From its circuit diagram, SPF-91744 rev D, sheets 3 and 4. It runs the chip from the DC-DC converter, unlike rev C, so only some of it compares.

| Supply | NXP's board | Rev C |
|---|---|---|
| 1.8 V, pin 22 | 4.7 + 1.5 + 0.1 µF | 4.7 + 0.1 µF |
| Core, pins 16 and 41 | 4.7 + 0.1 µF at pin 16, 0.1 µF at pin 41 | 4.7 µF at pin 16, 1 + 0.1 µF at pin 41 |
| Input supplies, pins 4, 6, 15, 21, 29 and 34 | Separate supplies, 0.1 to 10 µF on each | One 3.3 V supply: 10 + 4.7 + 1 µF and four of 0.1 µF around the chip |

NXP has a second 0.1 µF at pin 16. Rev C has only the 4.7 µF there. The data sheet asks for one 0.1 µF on the core supply, and rev C has it at pin 41, so I left this as it is.

**Distance from each supply pin to its nearest capacitor,** centre to centre: 2.2 to 4.2. The longest is pin 34, VDD_RF, which matters only to the radio.

### Switch-on current

The data sheet gives the chip's regulators a start-up current of up to 500 mA for the core (table 16, with 4.7 µF; the board has 5.8 µF) and 120 mA for the 1.8 V output. The board's 3.3 V regulator supplies 600 mA for everything. The transistor behind switch 6 turns on slowly, but that only softens the charging of the 3.3 V capacitors. The chip starts its own regulators afterwards.

The pulse is short and the 16 µF beside the chip supplies most of it, so I expect no trouble. It is still worth a look on the first board: watch the main 3.3 V supply while turning switch 6 on with the main chip running. A dip that resets the main chip would show there.

## Crystal

Rev C leaves the 32 MHz crystal off. Whether the chip's security part runs without it can only be found on a real chip, as the board's README already says. If a crystal is fitted later:

| Guide, sections 6.1.4 and 6.1.5, pages 16 to 19 | Rev C |
|---|---|
| Keep the two crystal tracks as alike as possible | The pads are 2.6 from the pins. Not compared in detail |
| Open the power layer under the crystal pins and tracks | **Not done.** The W72's 3.3 V area in the power layer runs under them |
| The ground layer may be opened over the tracks, with ground around them on top | **Not done.** The ground layer is solid there |
| Put the crystal at right angles to the antenna track | No antenna track |

Both open points reduce stray capacitance on the crystal pins. That affects how exactly the frequency can be trimmed, which the radio needs. For a crystal that only clocks the chip I expect it to start as the board is. The crystal itself should be 32 MHz, 6 pF load, 60 Ω or less (data sheet page 28). The position is for a 3.2 x 2.5 part.

## Antenna and radio

Not applicable to rev C. For the record, the guide asks for these, and none are on the board:

- A four-part matching network after the antenna pin, a 50 Ω track, and a board stack-up copied from NXP's own board (section 6.2, pages 20 and 21).
- A pull-up coil and capacitors on the radio's supply pins (section 6.1.3, page 15).
- 3 pF capacitors on pins PTC0 to PTC3 for radio approval tests (section 6.1.1, page 13). Rev C leaves those four pins open.

Using the radio later means a new board area copied from NXP's FRDM-MCXW72 design files, not a change to this one.

## Not checked

- **The radio side of NXP's FRDM-MCXW72 board.** Its circuit diagram and board files were compared only for the supplies above and for the [ground holes](w72-package-drawing.md#ground-holes-under-the-chip).
- **Anything on a real board:** the supply voltages, the switch-on dip, and whether the chip runs without the crystal.
- The reference manual's chapter on the power controller.
