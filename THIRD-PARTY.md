# Third-party work in this repository

Keep these notices with any copy you pass on, including firmware images and boards.

| Work | Where it's used | Licence |
| --- | --- | --- |
| [pico2hsm](https://github.com/mcarey42/pico2hsm), commit `fb5b5dd`, © 2024-2026 Mark Carey | `mldsa-firmware/` (patch, images, certificate tool) and the `firmware` branch | [MIT](licenses/pico2hsm-MIT.txt) |
| Libraries built into pico2hsm | The same firmware images | [pico2hsm's own list](licenses/pico2hsm-third-party-notices.md) |
| [mldsa-native](https://github.com/pq-code-package/mldsa-native) | Copied inside `mldsa-firmware/pico2hsm-mldsa.patch`, built into the images | [Apache-2.0, ISC or MIT](licenses/mldsa-native.txt) |
| [RP2354A v1.1](https://github.com/jenschr/RP2354A), commit `c6c1781`, © 2026 Jens Chr Brynildsen | `hsm-board/`, `hsm-board-v2/`, `hsm-board-v3/` | MIT, in each folder's `LICENSE` |
| [rp2350sim](https://github.com/akhenakh/rp2350sim), commit `1587281` | `mldsa-firmware/emulator/rp2350sim-smartcard.patch` | [Apache-2.0](licenses/rp2350sim-Apache-2.0.txt) |

The firmware patch also carries a trimmed set of ML-DSA test vectors from NIST's ACVP project.
