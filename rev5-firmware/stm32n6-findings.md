# STM32N6 findings (not used)

Board version 5 was first planned on ST's STM32N6. On 30 December 2026 Ziggista chose the **STM32U5G7** instead, so the N6-only work stopped before any N6 code was written. This page keeps what was learned, in case the N6 comes up again. Everything here was read in ST's documents (UM3234 rev 5, UM3451 rev 1, RM0486 rev 4, ES0620 rev 5, AN6088, advisory SA0054). Nothing was run.

## Starting up

- The N6 has no program flash, only 376 words of fuses. Its boot ROM loads a signed first-stage loader from an outside flash chip into RAM. The loader must check the main firmware itself.
- Two loader copies sit at 0 and 0x40000 in the flash, so a loader must stay under 256 KB. The ROM reads one data line, command 0x0B, 24-bit addresses, on XSPIM port 2 only.
- The signature is ECDSA P-256 or P-384. Fuses 160 to 167 hold a hash of a table of eight public keys. Using a higher key number retires the lower ones.
- Encryption of the loader is optional (AES key in fuses 364 to 367).

## Rollback

- The loader's version is compared with a fuse counter (fuses 20 and 21) that the ROM burns by itself, but only once the chip is locked. Plan for at most 32 versions.
- Nothing on the chip stops someone putting an older copy of the outside *storage* back. Without a battery, only the SE052F could have held the counters.

## Fuses

- Chips ship open. Locking means burning fuse 18 to 0x1FFF and bit 20 of fuse 124 together, then a power cycle. It can't be undone.
- ES0620 2.2.17: the debug and unlock registers can be written once after each cold reset, so power-cycle after provisioning.

## Storage key

- A factory 256-bit secret feeds the SAES engine and can't be read. It is only protected once the chip is locked.
- The memory encryption engine gives secrecy only. It doesn't detect changes (AN6088). ST's STM32CubeN6 up to 1.2.0 used an all-zero key there (SA0054).

## Traps in the silicon

- Revision Z has several boot faults that later revisions fix (ES0620 2.2.8 to 2.2.14). Ask for revision B or X.
- A reset from the reset pin can hang the chip on Z and B (2.2.18).
- The N645 and N647 have no SAES, PKA or MCE. Only the N655 and N657 suit an HSM.

## Rust

- The `embassy` project's main branch supports the N6, including high-speed USB, RNG, SAES and the outside-flash port. The release on crates.io at the time (embassy-stm32 0.6.0) didn't have the USB part. There was no fuse driver.
- The N6 has one core and the version 4 firmware uses two, so the program structure would have had to change. That also holds for the U5G7, and that work carries over.

## Memory

- 4.2 MB of RAM would have held 3-of-5 threshold ML-DSA signing in its full mode (2,703 KiB).
