/* QEMU's mps2-an500. Its 16 MB of PSRAM at 0x60000000 (used by address) stands for the family 6 memory chip. */
MEMORY
{
  FLASH : ORIGIN = 0x00000000, LENGTH = 4M
  RAM : ORIGIN = 0x20000000, LENGTH = 4M
}
