# Storage tracking: health of the three memory chips

The ball board (family 6) records how worn its three memory chips are, what lies in which sector, and what went wrong where. **[Storage tracking](https://github.com/Ziggista/HSM-lol/blob/main/product/storage-tracking.md)** is the full documentation: how to use it, what the signs mean, the limits, and the format. This page is for people who work on the code.

**It has never run on a real chip.** The emulated boards have no real wear.

## Code

| Where | What |
| --- | --- |
| `firmware/src/storage/wear.rs` | What the drivers count, in RAM |
| `firmware/src/storage/health_log.rs` | Pages, maps and the round that writes them |
| `firmware/src/port/run_outside.rs` | When a round runs: after the daily check |
| `firmware/src/cli/status.rs` | `HL` |
| `tools/python/hsm_health.py` | Reads the records, gives advice, plans an install |
| `tools/python/hsm-flash.py` | The command line |

When the format changes, raise its version, and change the published page with it.

Nothing vouches for these records. So no code may use them to decide which copy is right, where to write, or whether a key works.

## Names in `--json`

The JSON uses the names of the **OCP Datacenter NVMe SSD Specification 2.8**, "SMART / Health Information Extended" (log page C0h), from the Open Compute Project under its open licence (OWFa 1.0). The critical warning bits, percentage used and spare are those of NVMe's own SMART log (02h).

It was written for SSDs. This is how far it fits these chips:

| OCP or NVMe field | Here |
| --- | --- |
| Physical Media Units Written | Yes, in bytes |
| Bad User NAND Blocks | Sectors that failed an erase or a write |
| User Data Erase Counts (maximum, minimum), NAND Avg Erase Count | Yes, for each sector |
| Percent Free Blocks, Available Spare | Places of the key store that are left over |
| Percentage Used | By the most worn sector |
| Uncorrectable Read Error Count | Content that didn't match its hash, and 3 wrong bits on the backups |
| Soft ECC Error Count | Backups only. The flash doesn't say what it corrects |
| XOR Recovery Count | Places mended from another chip: the same purpose, another method |
| Power Cycles, Power On Hours | Yes, without starts of under a few minutes |
| Critical Warning | Bits 0 (spare), 2 (unreliable), 3 (can't be written) |
| Physical Media Units Read, temperature, capacitor, PCIe and shutdown fields | No: these chips can't tell, or have none |

What SMART has no field for, and these chips need: the time an erase takes, and the map of each sector. On NOR flash like the W25Q512JV, erasing gets slower long before anything fails. The M95P32's erase time hardly changes with age, so there the corrected bits are the sign.

## Tests

| What | Where |
| --- | --- |
| Power cut at every write, lost, new and locked chips, damage, full rings | `cargo test -p pico2hsm-firmware ... health_log` |
| The tool | `tools/python/tests/test_hsm_flash.py` |
| Firmware and tool together on an emulated board | `stm32h7/tests/test_health.py` |
| The real drivers: erase time, corrected bits | `test_health_records` in `stm32h7/tests/test_whole.py` |
