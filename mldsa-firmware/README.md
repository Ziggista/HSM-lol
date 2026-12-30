# ML-DSA firmware for the DIY HSM

As of 30 December 2026. This adds post-quantum certificate keys (ML-DSA-65) and 2-of-3 backup to [pico2hsm](https://github.com/mcarey42/pico2hsm).

**The complete firmware compiles and passes its tests on a PC, for both the 4 MB Pico 2 and the 2 MB RP2354A. It also boots in an RP2350 emulator, where two emulated devices split a backup key, restored it and signed certificates. Nothing has run on a real board.**

## What works so far

| Part | State | How it was checked |
| --- | --- | --- |
| ML-DSA-65 keys and signatures from a stored 32-byte seed | Tested | All 175 NIST test cases used pass: 25 key generation, 120 signing, 30 verification |
| 2-of-3 split of the backup key (any T-of-N up to 8) | Tested | Every combination of enough shares restores the key, for T from 2 to 5 and N up to 6; damaged, repeated and mixed-up shares are refused |
| Both of the above on the RP2350's processor type | Tested in an emulator | A Cortex-M33 emulator gives the same key and signature as a PC. Signing needs about 20 KB of stack; the firmware has 96 KB |
| Certificate tool, `mldsa-ca.py` | Tested against the emulated devices | Every command ran. The root and leaf certificates verify with OpenSSL 4.1.1. Its connection to a real USB reader is untested |
| Complete pico2hsm firmware with these changes | Tested on a PC | 598 firmware tests pass at both flash sizes, plus the 169 integration tests at 2 MB. They include splitting the backup key and restoring a key onto a second simulated device |
| 2 MB layout for the RP2354A | Builds and passes its tests | The firmware takes 540 KB of the 856 KB available |
| Whole firmware on an emulated RP2350 | Works, at both flash sizes | See "What the emulator showed" below |

Two of pico2hsm's own tests assumed a larger board (one loads 100 keys, the other expects no leftover space), so I made them depend on the board's size. A third used the number now given to ML-DSA as its example of an unknown key type, so I changed that number.

## What the emulator showed

I ran the bench images in [rp2350sim](https://github.com/akhenakh/rp2350sim), using throwaway keys and the real `mldsa-ca.py`, once as a Pico 2 pair and once as an RP2354A pair. All of these steps worked:

1. Device A booted from its partition table, created its storage, and was initialised.
2. A split its backup key 2-of-3, made an ML-DSA key, signed a root certificate and exported an encrypted backup.
3. After a power cycle, A still had its key and signed again.
4. Device B refused the backup before it had the shares. With shares 1 and 3 it restored the backup key, refused a damaged backup, and accepted the good one.
5. After its own power cycle, B signed a leaf certificate that verifies against A's root.

Signing without a PIN was refused. The two images for provisioned chips also boot, and refuse to initialise on an unprovisioned chip, as they should.

**It found one bug, now fixed.** The tool sent the SO-PIN in the wrong form, so every split or restore would have failed and used up an SO-PIN attempt.

**What it can't show:** real speed, power use, electrical USB behaviour, a real computer's smart-card software, random number quality (the emulator's is predictable), real fuses or the real boot ROM. I also had to change the emulator: I added a smart-card reader, made it follow the image's boot information, gave each device its own random seed, and corrected its USB start-up timing.

The changes and test script are in [emulator](emulator/). To repeat the run, apply the patch to rp2350sim commit `1587281`, build `./cmd/hsmsim` with Go 1.27, and see the top of `e2e.py` for the folders it needs.

## How it works

- **Only the seed is stored,** encrypted like pico2hsm's other keys. The full key is rebuilt for each signature and then wiped.
- **Every signature is checked before it leaves the device,** so a glitch during signing can't leak the key through a bad signature.
- **Backup has two layers.** Each key leaves the device only encrypted under the device's backup key (the DKEK). The device creates the DKEK and hands it out as shares, each one once.
- **An interrupted split leaves nothing behind.** The new DKEK takes effect only after the last share has been handed out.
- **Long messages** are hashed on the PC and only the hash is sent. In that mode the device can't tell what it's signing.

## Limits to know about

- **The PC that collects the shares sees all of them.** Do the split on a clean, offline computer, then move each file to a different place.
- **OpenSC and `pkcs11-tool` can't use these keys.** Use `mldsa-ca.py`. The command numbers are this project's own, because no standard ones exist for this card type yet.
- **Real signing speed is unknown.** The emulator doesn't measure it.
- **Side-channel leakage is untested,** and none of this has been audited. Use it for lab keys only.

## Does it fit the RP2354A's 2 MB?

Yes. The build succeeds with every feature included, with about 316 KB to spare for firmware growth.

- There's room for 24 keys with their certificates. A test fills the simulated storage to that limit and then replaces every item.
- Use release builds only. pico2hsm's documentation puts debug builds at about 1.3 MB, which won't fit, so do development on a 4 MB board.
- The 2 MB build reuses the Pico 2 board code. It doesn't drive the proposed board's APA102 LED, and it uses that LED's data pin (GPIO18) as an SPI clock, so the LED may flicker or show random colours.

## Try it on a Pico 2

You need [picotool](https://github.com/raspberrypi/picotool). Hold BOOTSEL while plugging the board in, then run this from the `images` folder:

```sh
picotool partition create pt_4m.json pt_4m.uf2
picotool load pt_4m.uf2
picotool reboot -u
picotool load -p 0 -x pico2-bench-only.uf2
```

| Image | For | Notes |
| --- | --- | --- |
| `pico2-bench-only.uf2` | First tests on a Pico 2 | **Throwaway keys only.** It encrypts stored keys with a fixed key that anyone can look up |
| `pico2.uf2` | A Pico 2 with its own storage key | Refuses to store keys until the chip is provisioned |
| `rp2354a-bench-only.uf2` | First tests on the custom board, with `pt_2m.json` | **Throwaway keys only,** as for the Pico 2 bench image |
| `rp2354a.uf2` | The custom board with its own storage key, with `pt_2m.json` | Refuses to store keys until the chip is provisioned |

Provisioning burns fuses in the chip and can't be undone. Leave it until the bench image works, then follow pico2hsm's `docs/PROVISIONING.md`. The images are unsigned. I made the UF2 files with a small script of my own because `picotool` isn't installed here, so if one won't load, rebuild it with pico2hsm's `build-all.sh`.

## Build it yourself

You need Rust, `arm-none-eabi-gcc` with newlib, and `picotool`.

```sh
git clone https://github.com/mcarey42/pico2hsm && cd pico2hsm
git checkout -b mldsa fb5b5ddd347e145c2380af41976de3a9ddc8d10f
git am /path/to/pico2hsm-mldsa.patch
rustup target add thumbv8m.main-none-eabihf

# 1. Tests on your PC (Linux shown)
cargo test --target x86_64-unknown-linux-gnu -p pico2hsm-pqc
cargo test --target x86_64-unknown-linux-gnu -p pico2hsm-firmware \
  --no-default-features --features pico2_4m,rsa,mldsa,applet-piv,applet-openpgp-curve25519

# 2. Compile for a Pico 2
cargo build --release -p pico2hsm-firmware \
  --no-default-features --features pico2_4m,rsa,mldsa,applet-piv,applet-openpgp-curve25519
```

For the 2 MB board, use `rp2354a_2m` in place of `pico2_4m`. For a bench image, add `insecure-dev-keystore` to the features. To make images to flash, follow pico2hsm's README. Its `build-all.sh` now includes ML-DSA.

## First session with a board

Initialise the device as pico2hsm's documentation describes, without DKEK shares. The tool asks for the SO-PIN as 16 hex digits. Then:

```sh
python3 mldsa-ca.py split --threshold 2 --shares 3      # share1.bin to share3.bin
python3 mldsa-ca.py keygen --key 1 --pub root.pub
python3 mldsa-ca.py root --key 1 --cn "Lab Root" --out root.pem
python3 mldsa-ca.py backup --key 1 --out key1.wrapped
```

On the second board:

```sh
python3 mldsa-ca.py restore share1.bin share3.bin
python3 mldsa-ca.py import --key 1 key1.wrapped
python3 mldsa-ca.py issue --key 1 --ca root.pem --csr leaf.csr --out leaf.pem
openssl verify -CAfile root.pem leaf.pem                # OpenSSL 3.5 or later
```

Run the tool from `tools/python` in the patched pico2hsm folder, because it uses pico2hsm's own USB code. It needs `pyscard`, and `cryptography` 47 or later.

## Files

- [pico2hsm-mldsa.patch](pico2hsm-mldsa.patch): every change, including the tests and a copy of the [mldsa-native](https://github.com/pq-code-package/mldsa-native) library.
- [images](images/): the firmware images, their checksums and the two flash layouts.
- [emulator](emulator/): the changes to rp2350sim, a flash image builder and the two-device test.
- [mldsa-ca.py](mldsa-ca.py): the certificate and backup tool, also in the patch.

## What's left

1. Boot the bench image on a Pico 2.
2. On two real boards: split, back up, restore and sign. Measure signing time and memory use.
