# Version 3 in the RP2350 simulator

| Script | What it does |
|---|---|
| `start.py` | Starts ready-made images from `tools/modules.py build`: each reports its modules, answers or refuses each card, makes an ML-DSA-87 key and signs before and after a restart |
| `e2e.py` | The real `mldsa-ca.py` with two boards: split, backup, restore, certificates and revocation, then every other post-quantum key used on both |

Both need `hsmsim`: [rp2350sim](https://github.com/akhenakh/rp2350sim) commit
`1587281` with `pki-lab/mldsa-firmware/emulator/rp2350sim-smartcard.patch` from
the `main` branch, built with `GOWORK=off go build ./cmd/hsmsim`.

```sh
SRC=$PWD HSMSIM=/path/hsmsim python3 tests/emulator/start.py IMAGES results.json
cp /path/hsmsim tests/emulator/     # not in git
SRC=$PWD EMU=$PWD/tests/emulator REL=FOLDER_OF_A_RELEASE_IMAGE CHIP=none python3 tests/emulator/e2e.py raid
```
