# "Large": block diagrams, logic levels and conflicts

Taken from the KiCad board, not from memory. Nothing here has been measured on a real board.

## Power

![Power](diagrams/power.png)

- **Everything on the board runs at 3.3 V.** 5 V goes only to the fuse, the regulator and the USB surge guard.
- **Load:** about 225 mA by my estimate with two W72 boards working. The 500 mA fuse is the limit, not the 600 mA regulator.
- **Heat:** at that load the regulator turns about 0.4 W into heat. Check how hot it gets on the first board.

## Chips and buses

![Chips and buses](diagrams/buses.png)

## Clock and coin cell

![Clock and coin cell](diagrams/clock.png)

- **What it gives you:** date and time for certificates and logs, and a case switch that is still watched while the box is unplugged.
- **Accuracy:** the crystal is rated ±20 ppm at room temperature, which is about 10 minutes a year.
- **Cell life:** about 10 years by my estimate, at roughly 2 µA from 225 mAh. Without a cell the box still works, but it forgets the time when unplugged.
- **Fit it with + facing up.** The wrong way round, D4 blocks it and nothing should be harmed.
- **The time can only be as honest as whoever sets it.** The firmware should ask for APPROVE before it changes the clock.

## Logic levels

The main chip reads 2.31 V and above as high, and 0.99 V and below as low. Its outputs swing close to 0 and 3.3 V.

| Connection | Levels | Result |
| --- | --- | --- |
| 64 MB flash, U7 | 3.3 V both ways. High from 2.31 V | Fits |
| Backup chips, U3 and U4 | 3.3 V both ways | Fits |
| SE052F, U6 | 3.3 V, with 4.7 kΩ pull-ups to 3.3 V | Fits. Its reset must never be driven high |
| Screen, on the keypad board | 3.3 V, with 4.7 kΩ pull-ups to 3.3 V | Fits a module fed with 3.3 V |
| Console converter, U8 | High from 2.0 V in, at least 2.7 V out | Fits |
| RJ45 jack | About ±5.4 V out, accepts ±25 V | Fits RS-232. **Not** for 3.3 V or 5 V serial leads |
| Socket switches, U9 and U10 | On from 1.1 V, off below 0.66 V | Fits. 10 kΩ holds them off at start-up |
| W72 boards | 3.3 V supply, 220 Ω in each SPI and ready line | Fits |
| USB data | Goes straight to the chip's own USB pins | Fits |
| Keypad board, J7 | 3.3 V. A key read through a BAV99 pulls down to about 0.7 V | Fits, 0.3 V under the limit |
| Debug header, J2 | 3.3 V | Use a 3.3 V probe. **Never feed 5 V in** |

## Conflicts found

| Conflict | What I did |
| --- | --- |
| The clock crystal only works on PC14 and PC15, which ran the sockets | **Fixed on the board.** Socket power moved to PC9 and the ready line to PB3 |
| No pin was left for that | **Fixed on the board.** Both lights share PA15: low is green, high is red, floating is off. The spare debug output (SWO) is gone |
| The battery pin was tied to 3.3 V | **Fixed on the board.** Two diodes feed it from 3.3 V or the cell |
| A socket that is off can be powered through its signal wires, up to about 12 mA each | **Firmware rule.** Hold PA4, PB2, PA5 and PB5 low whenever PC9 is low |
| Two W72 boards would both drive the shared data line | **Firmware change.** [Details](two-w72-chips.md) |
| Screen and socket I2C share wires | Off by default through JP3 and JP4 |
| 20 keys need 9 pins, and 7 were free | **Fixed on the board.** Three BAV99 double diodes make 6 key lines from 3 pins |
| The keypad cable carries the screen's I2C | A 30 cm ribbon adds little load. Not measured. Start at 100 kHz |
| The chip's USB-C charging circuit can pull on PB15, a keypad row, and PA15 | **Firmware rule.** Set `UCPD_DBDIS` first thing |

No two chips on the same bus have the same address or select line. The SE052F and the screen are on separate I2C buses.

## Sources

[STM32U5A5 data sheet](https://www.st.com/resource/en/datasheet/stm32u5a5aj.pdf) · [ST's hardware guide](https://www.st.com/resource/en/application_note/an5373-getting-started-with-stm32u5-mcu-hardware-development-stmicroelectronics.pdf) · [W25Q512JV](https://www.mouser.com/datasheet/2/949/W25Q512JV_SPI_RevB_06252019_KMS-2487502.pdf) · [MAX3232](https://www.ti.com/lit/ds/symlink/max3232.pdf) · [TPS2553](https://www.ti.com/lit/ds/symlink/tps2553.pdf) · [CR2032](https://energy.panasonic.com/dam/master/pdf/en/datasheet/lithium/CR2032_Datasheet_EN.pdf)

The M95P08, SE052F, W72 and screen were checked by supply voltage only, not against their threshold tables.
