# Desk check of the boot and fuse code

30 December 2026. Every fuse row, flag bit, block item and ROM call this project added, compared by reading with two official sources:

- **SDK**: the RP2350 register and constant headers in pico-sdk (`otp_data.h`, `otp.h`, `picobin.h`, `picoboot_constants.h`, `bootrom_constants.h`).
- **ROM**: the boot ROM's own source, `pico-bootrom-rp2350` (`varm_blocks.c`, `varm_flash_boot.c`, `varm_boot_path.c`, `varm_launch_image.c`).

The datasheet PDF itself could not be opened where this was done, so it was not used. None of this has run on a chip.

| Code | Value | Source | Result |
|---|---|---|---|
| `boot_keys.rs` `BOOT_FLAGS0` | row 0x48, 3 copies, majority | SDK `OTP_DATA_BOOT_FLAGS0_ROW` | matches |
| `SECURE_PARTITION_TABLE` | bit 9 | SDK `..._SECURE_PARTITION_TABLE_LSB` | matches (a first draft had 7, which is `SINGLE_FLASH_BINARY`) |
| `BOOT_FLAGS1` | row 0x4B, 3 copies, majority | SDK `OTP_DATA_BOOT_FLAGS1_ROW`; ROM reads it with `rbit3` | matches |
| valid and invalid keys | bits 0-3 and 8-11; invalid wins | SDK; ROM `flags & ~(flags >> 8)` | matches |
| `BOOTKEY0`, `BOOTKEY1` | rows 0x80 and 0x90, 16 ECC rows, low byte first | SDK; ROM compares each row with two hash bytes read little-endian | matches |
| fingerprint | SHA-256 of the 64 key bytes in the signature item | ROM `s_varm_crit_is_signing_key_match` | matches; also equal to `picotool`'s on a sealed image |
| secure boot flag | `OTP.CRITICAL` bit 0 | SDK `otp.h` | matches |
| block markers and items | `FFFFDED3`, `AB123579`, last item `FF`, signature `09`, size 33 words, type in the top byte | SDK `picobin.h`; ROM parser | matches; checked on a sealed image |
| fuse write | `otp_access`, flag 0x10000 (write), no ECC, 4 bytes | SDK `OTP_CMD_WRITE_BITS` | matches |
| `image_version.rs` rollback rows | 0x4E and 0x51, `DEFAULT_BOOT_VERSION0/1`, 3 copies each | SDK | matches |
| `image_def.rs` VERSION item | count in the top byte, size `2 + (1 + n + 1) / 2` = 4 words for 2 rows, version then rows as 16-bit values | ROM `varm_blocks.c`; `picotool info` reads back version 1 and both rows | matches |
| highest rollback version | 47 | ROM refuses `version >= rows * 24` | matches |
| who burns it | the ROM, when it starts the image with secure boot on; it also sets `ROLLBACK_REQUIRED` (bit 11 of BOOT_FLAGS0) | ROM `varm_launch_image.c` | as documented |
| an image with no rollback version, once `ROLLBACK_REQUIRED` is set | refused for good | ROM `varm_blocks.c` rejects the block, `varm_launch_image.c` checks again before launch | as documented; the default release is such an image |
| `update_mode.rs` flags | 0x0002 BOOTSEL, 0x0100 no return; delay 10 ms, no GPIO, no interface disabled | SDK `picoboot_constants.h` | matches; the ROM itself uses the same two flags |

## What follows for provisioning

- **The flash layout's signature is not enforced**, because `SECURE_PARTITION_TABLE` is off. The ROM then accepts any well-formed table. What stops a new one is that the production layout makes the space outside the slots read-only to BOOTSEL. That is one of the tests a locked board must pass (`RELEASES_PER_BOARD.md`).
- **Fuse page 1 must stay writable to Secure code** for the rollback version and for retiring a key. Its bootloader field can be read-only.
- **The default release burns none of these.** `rollback` and `retire-boot-key` are build features, both off.

## What the emulator can't show

| Not modelled | So this needs a board |
|---|---|
| Boot signature checks | Unsigned and wrongly signed images are refused |
| Rollback fuses burned by the ROM | A lower version is refused, and an image with none |
| BOOTSEL itself: what USB may read and write | The layout can't be replaced, the stores can't be read, RAM reads back as zero after update mode. The emulator runs our wipe up to the ROM call and finds all 520 KB zero |
| Permanent page locks and key-protected pages | Pages 1, 2 and 4 behave as provisioned |
| The SE052F: a software model of it stands in | The first checks in [SECURE_CHIP.md](SECURE_CHIP.md) |
| Glitch detector, debug lock, power supply | Stages 7 and 9 |
| The noise source: its output is predictable | Health tests pass on real noise, cold and warm |
| Real speed, stack depth under real interrupts | Signing time; free stack |
| Electrical behaviour of USB, SPI, button and lights | Storage check while USB is in use, 10 MHz SPI, contact bounce |
| A PC's smart-card software | Whether it waits 30 seconds for a press |
