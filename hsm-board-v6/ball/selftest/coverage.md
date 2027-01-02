# What the factory test covers on the ball board, HSM6B

Made by [`coverage.py`](coverage.py) from the board's own files. All 141 wires and 182 parts are in this table, and the program's pins match the board's. The names are those of the 26 tests in the report.

| On the board | Tested by | What stays unproven |
| --- | --- | --- |
| Power from `PC` USB | the program loads and runs | The surge parts' protection |
| 3.3 V supply | `supply`, **meter** | Ripple, and its limit under full load |
| Main chip's core supply | `core-supply` | Its exact voltage, and one missing capacitor of several |
| Main chip | the program loads and runs, `memory`, `own-flash`, `random`, `sha256` | Its other built-in units, and work at full speed |
| 24 MHz crystal | `main-crystal` |  |
| Clock crystal | `time-crystal` | Exact time: the limit is 200 ppm |
| 32 MB memory's 1.8 V | `big-ram`, **meter** |  |
| 32 MB memory | `big-ram` | Its speed: tested at 50 MHz, far below its limit |
| 64 MB flash | `flash-64mb` | Most of its cells, and its speed: 50 MHz |
| Backup chip A | `backup-a` | Most of its cells. R57 missing may not show |
| Backup chip B | `backup-b` | Most of its cells. R60 missing may not show |
| Backup lock | `backup-lock`, `switches` | One of R56 and R59 missing, since either does the job |
| SE052F | `se052f` | Its keys and its insides are left alone |
| W72 power and switch 6 | `w72`, `switches` |  |
| W72 and its wires | `w72` | Its insides, and signing with it |
| W72's own two supplies | `w72`, **meter** |  |
| W72's pull-up on a spare leg | **not tested** | The loader doesn't use that leg |
| W72 radio crystal, left off | **not tested** | Not fitted |
| Light chip | `light-chip` |  |
| Eight debug lights | `light-chip`, `lights-seen`, **by eye** | The chip finds joined wires, only the eye finds a dead light |
| Main light | `lights-seen`, **by eye** |  |
| Light by APPROVE | `approve-wire`, `lights-seen`, **by eye** |  |
| Key board's APPROVE light | `lights-seen`, **by eye** | Needs the key board and its cable. The test plug doesn't show it |
| Power lights, ON and W72 | `lights-seen`, **by eye** |  |
| Screen | `screen`, `lights-seen`, **by eye** | The chip finds a missing screen, only the eye finds bad dots |
| Keys and switches 1 to 4 | `keys` | A surge part, D5 to D7, that is missing on a wire it only protects. Through the key board and its cable it tests `J12`, through the test plug only the holes `J7` |
| Switch 5, erase arm | `switches` |  |
| Switch 7, spare | `switches` |  |
| APPROVE button on the board | `lights-seen` | The chip can't tell it from the key board's own. Use this one to answer the lights |
| Case switch | `case-switch` |  |
| RESET | `reset-button` |  |
| BOOT | the program loads and runs |  |
| `PC` USB data | `pc-usb` | Long cables and hubs |
| `PC` USB-C plug sense | `pc-usb` | Only a C-to-C cable needs them, so use one, and try it both ways up |
| `SERIAL USB` | the program loads and runs, `serial-usb` |  |
| `SERIAL USB` plug sense | `serial-usb` | As for the other port |
| Coin cell | `coin-cell` | A slow leak: it is off for ten seconds only |
| Debug pins | **not tested** | Nothing in normal use needs them |
| Spare holes beside chips | **not tested** | The wires on them are tested, the holes aren't |
| Smoothing capacitors | **not tested** | One missing out of many shows at most as an odd failure. The factory's camera finds it |
| Left off on purpose | **not tested** | Only for a board without the 8-way switch |
| Screw holes | **not tested** |  |
