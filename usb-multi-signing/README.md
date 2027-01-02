# Several HSMs on one USB hub for M-of-N signing

A thought experiment, 31 December 2026. Nothing was built, bought or changed, and no real board has been plugged into a hub.

## Short answer

- **Use an ordinary powered USB hub on the bench.** It must run at 480 Mbit/s. A 7-port one with a switch for each port costs about A$35 to A$55. No board change is needed.
- **The hub isn't what is missing.** No board can do threshold signing yet. It is a PC prototype, and the work left is firmware and a PC program.
- **Don't keep the real signers on one hub.** M-of-N protects you because the signers are apart. For keys that matter, give each holder their own box on their own computer and connect those over the network.
- **Skip data switches and USB isolators.** They cost more and make signing harder or solve a different problem.

## Where threshold signing stands

| Piece | State |
| --- | --- |
| [Threshold ML-DSA prototype](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-up144y/threshold-mldsa) | Runs on a PC. The signers are programs in folders, not boards |
| Version 3 and 4 boards | Can't do it. One signer needs at least 825 KiB of memory and the chip has 520 KB |
| Version 5 and "Large" | 2 of 3 fits, and 3 of 5 in its smaller mode. [Tried on an emulated processor only](../rev5-firmware/README.md#threshold-signing) |
| Commands, share storage and approval on the board | Not written. About 100 KB of program space is left for them, measured with [PR 24](https://github.com/ziggista/hsm-lol/pull/24) |
| The method itself | Not peer reviewed, no standard, and pending patents may cover it. Throwaway keys only |

**Two things that are easy to mix up with it:**

- **2-of-3 backup shares** already work in the emulator. They rebuild a lost key on one board. They don't make several boards sign together.
- **Several separate signatures.** Each board has its own ordinary key, and whoever checks demands any 2 of 3 signatures. That needs no new cryptography and suits firmware releases or documents you check with your own script. It doesn't give one normal certificate signature, so it doesn't suit a CA.

## What signing asks of the USB link

I ran the prototype with a counter on each link, signing a 1.5 KB file once per setting.

| Setting | To each signer | From each signer | Making the key, to / from |
| --- | --- | --- | --- |
| 2 of 3, ML-DSA-87 | 28 KB | 57 KB | 133 / 31 KB |
| 2 of 3, ML-DSA-87, `--small` | 15 KB | 24 KB | 133 / 31 KB |
| 2 of 3, ML-DSA-65 | 29 KB | 64 KB | 120 / 29 KB |
| 3 of 5, ML-DSA-87, `--small` | 38 KB | 42 KB | 313 / 59 KB |
| 3 of 5, ML-DSA-65, `--small` | 56 KB | 58 KB | 269 / 50 KB |

- **Speed isn't a reason to choose one hub over another.** This is little data for 480 Mbit/s. The board's own arithmetic takes at least 15 s for 2 of 3, so it decides the wait. The boards can work at the same time.
- **Every signer has to stay connected.** After connecting there are 4 back-and-forth steps, or 5 with `--small`. Each needs the answers of all signers from the step before. This is what rules out a switch that shows one board at a time.
- **Messages are too long for one command.** The firmware takes 4 KB at a time, so they have to be sent in pieces.

## The options

| Option | Cost | Verdict |
| --- | --- | --- |
| **Each board in its own port on the PC** | Nothing | **Best if the PC has the ports.** The boards can't overhear each other the way they can on a hub, see below. Some PCs share one built-in hub between ports |
| **Powered hub, switch on each port** | [A$35](https://www.msy.com.au/product/simplecom-7-port-usb-3-0-hub-with-individual-switches-and-power-adapter-ch375c-79546) to [A$55](https://www.bunnings.com.au/simplecom-ch375c-7-port-usb-3-0-hub-with-individual-switches-usb-a-and-usb-c_p0812053) | **Best for the bench.** Turning off the boards not in use is also a simple safety habit |
| Hub without its own power supply | Less | Avoid. It has 500 mA in total to share |
| Hub the PC can switch, port by port | [Certain ordinary models](https://github.com/mvp/uhubctl), or [US$825](https://acroname.com/usbhubs) for a lab one | Useful for automated tests. For real signing it hands the PC a way to cut boards off |
| Data switch, one board at a time | [US$425](https://acroname.com/usbhubs) for a lab one | **No.** Changing over resets the USB link, and the firmware then drops the login. Each signature would need several changeovers |
| USB isolator for each board | Chip [from US$9](https://www.analog.com/en/products/adum4165.html), more as a finished unit | Not needed. It stops electrical faults, not snooping or fake data. A 12 Mbit/s isolator won't work with version 5 at all |
| **Each board on its holder's own computer, over the network** | Nothing extra | **Best for real M-of-N.** The prototype already describes linking signers over SSH, though that hasn't been tried on separate computers |
| Our own dock: hub chip, power switch and light for each slot | Hub chips are cheap, such as the [USB2514B at US$2.35](https://www.microchipdirect.com/product/USB2514B/M2) or [CH334F](https://jlcpcb.com/partdetail/C5187527) | A nice later project for a tidy 3-slot or 4-slot cradle. It adds no security over a bought hub |

Shop prices are from search results and may have changed. Postage isn't included.

**Rules for buying a hub**

- It must support USB 2.0 high speed (480 Mbit/s). Any USB 3 hub does. Version 5's firmware [can't use a 12 Mbit/s port](../rev5-firmware/README.md#still-open).
- It should come with its own power adapter. The firmware asks for 100 mA per board, but nobody has measured what a "Large" with its screen and lights really draws.
- Each "Large" has two USB-C sockets. Only the smart-card one is needed for signing. The serial one would take a second port.

## How the PC tells the boards apart

Every board is a separate smart-card reader, and our PKCS#11 driver already gives each reader its own slot. So a hub full of boards should show up as several HSMs. That comes from reading the code. It hasn't been tried with several real boards.

| | Finding |
| --- | --- |
| How many | Windows [stops at 10 readers](https://support.microsoft.com/en-us/kb/3144446). Linux has long [stopped at 16](https://ludovicrousseau.blogspot.com/2021/03/a-lot-of-readers-connected-to-computer.html), and [newer versions raise that to 255](https://lists.infradead.org/pipermail/pcsclite-muscle/2026-May/001585.html). Both are plenty for 5 signers |
| Slot numbers | **They can change** when boards are plugged in a different order. Never use "slot 0" to mean a certain signer |
| Serial number | Each board has its own from its chip. The driver finds it in the reader's name, which is how Linux shows it. If the name has none, every board reports `0`. I expect that on Windows |
| `mldsa-ca.py` | Picks a board by serial number, and stops if several are plugged in and none is named ([PR 17](https://github.com/ziggista/hsm-lol/pull/17), after this study). With [PR 22](https://github.com/ziggista/hsm-lol/pull/22) it asks the board for its number, which should also work on Windows |

**The right name for a signer is its public identity key,** which the threshold method already has. The PC should ask each board for it and match that against the group. Ports, slot numbers and even serial numbers are only hints, because a false device can copy them.

**PKCS#11 has no "sign with these three slots" command.** OpenSSL and OpenBao could still use a group if a small program on the PC showed it as one extra slot and ran the steps with the real boards behind it. Each holder would still press `APPROVE`.

## Security

| Risk | What it means here | What helps |
| --- | --- | --- |
| **Boards overhear each other** | On USB 2.0, what the PC sends is [broadcast to every device on the hub](https://www.arxiv.org/pdf/2211.01109). A bad device beside your boards could read a PIN as you type it on the PC | Enter PINs on the box's own keypad, which has no firmware yet. Or use separate PC ports. Plug nothing else into the hub |
| Boards' answers leak | [Over 90% of the computers and hubs in one study](https://www.usenix.org/conference/usenixsecurity17/technical-sessions/presentation/su) leaked these to the port next door | The same |
| **False answers** | A bad device can answer in another's place. [14 of 29 hubs tested](https://www.usenix.org/conference/usenixsecurity23/presentation/dumitru) allowed it | Check the signer's identity key and the finished signature |
| Bad hub | It can read, change or block everything | The threshold method doesn't trust the messenger, so a bad hub should be able to stop signing but not forge. It still sees PINs |
| **Hacked PC** | It can ask every board on the hub to sign the wrong thing at once | Each box must show what it is signing on its own screen, and each needs its own `APPROVE` press |
| **One person, one desk** | One thief, one fire or one careless person gets all the signers. 2 of 3 is then little better than one HSM | Different places and different people |
| A bug in our firmware | All the boards share it | Nothing about USB helps |

**Pulling the plug in mid-signature should be harmless,** as long as the firmware forgets the unfinished signature. Saving it and carrying on later is dangerous, because using the same random values twice can reveal that board's share.

## What would have to change

**Boards: nothing.** "Large" has the memory, a screen, `APPROVE` and a serial number for each board.

| Where | Needed | For |
| --- | --- | --- |
| PC tool | Choose a board by serial number, and refuse to guess when several are plugged in. **Done for `mldsa-ca.py`** | Any use of a hub, even without threshold signing |
| PKCS#11 driver | Ask the board for its serial number instead of reading it from the reader's name | The same, mainly on Windows |
| Firmware | Commands to make a group key and to sign, with long messages sent in pieces | Threshold signing |
| Firmware | Store the share, count every signing session in storage before answering, and wipe a half-done one on unplug or reset | Threshold signing |
| Firmware | Show the signer set and what is being signed on the screen, then wait for `APPROVE` | Threshold signing |
| Firmware | PIN entry on the keypad, [now specified](../product/large-spec.md#pin-entry-on-the-box) | Keeping PINs off the hub |
| PC program | Run the steps with several boards at once, and optionally show the group as one PKCS#11 slot | Threshold signing |

Space was the biggest unknown when this was written, with about 9 KB left by my estimate. [PR 24](https://github.com/ziggista/hsm-lol/pull/24) leaves [about 100 KB](../product/large-spec.md#program-space), with RSA kept.

## Recommendation

1. **When the boards arrive,** plug them straight into the PC. Buy a powered 7-port hub with switches if you run out of ports. It is useful for testing several boards whatever happens with threshold signing.
2. **First code change, now done:** the certificate tool chooses a board by serial number ([PR 17](https://github.com/ziggista/hsm-lol/pull/17)). It avoids mistakes such as signing with the wrong board.
3. **Before any threshold firmware,** try the idea with no hardware: three emulated boards and the PC program, passing messages in 4 KB pieces.
4. **Wait before trusting it.** NIST expects the full threshold proposals in March 2027, and the method may change.
5. **For a real 2 of 3,** use three boxes, three places and three computers, not one hub.

## How this was checked

- **Measured:** the traffic table, with the PC prototype and a byte counter added to a scratch copy.
- **Read in our code:** reader and slot handling, serial numbers, the 4 KB limit, 100 mA, and dropping the login on a USB reset (`firmware` branch, commit `454111d`).
- **Read elsewhere:** hub behaviour, attack studies, reader limits and prices, linked above.
- **My judgement:** the verdicts, the Windows serial number, the space estimate, and that a hub won't slow signing.
- **Not tested:** any real board, hub, isolator, or several boards at once.
