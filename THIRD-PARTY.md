# Third-party work in this repository

Keep these notices with any copy you pass on, including firmware images and boards.

| Work | Where it's used | Licence |
| --- | --- | --- |
| [pico2hsm](https://github.com/mcarey42/pico2hsm), commit `fb5b5dd`, © 2024-2026 Mark Carey | `mldsa-firmware/` (patch, images, certificate tool), `containers/firmware/`, `firmware-picker/images/` and the `firmware` branch | [MIT](licenses/pico2hsm-MIT.txt) |
| Libraries built into pico2hsm | The same firmware images | [pico2hsm's own list](licenses/pico2hsm-third-party-notices.md), [BSD notices](licenses/rust-bsd-crates.txt) |
| [mldsa-native](https://github.com/pq-code-package/mldsa-native) | Copied inside `mldsa-firmware/pico2hsm-mldsa.patch`, built into the images | [Apache-2.0, ISC or MIT](licenses/mldsa-native.txt) |
| [RP2354A v1.1](https://github.com/jenschr/RP2354A), commit `c6c1781`, © 2026 Jens Chr Brynildsen | `hsm-board/`, `hsm-board-v2/`, `hsm-board-v3/`, `hsm-board-v4/`, `hsm-board-v5/`, `hsm-board-v5a/` | MIT, in each folder's `LICENSE` |
| [rp2350sim](https://github.com/akhenakh/rp2350sim), commit `1587281` | `mldsa-firmware/emulator/rp2350sim-smartcard.patch`, `containers/emulator/rp2350sim-container.patch` | [Apache-2.0](licenses/rp2350sim-Apache-2.0.txt) |
| [OpenBao](https://github.com/openbao/openbao) 2.7.4 and its [go-kms-wrapping](https://github.com/openbao/go-kms-wrapping) `kms/pkcs11` 2.3.0 | `openbao/patches/`. The patches are changes to MPL files, so they are under the MPL too, not this project's MIT License | [MPL-2.0](licenses/openbao-MPL-2.0.txt) |
| PKCS#11 3.2 header from [pkcs11-headers](https://github.com/latchset/pkcs11-headers) | Inside `openbao/patches/go-kms-wrapping.patch` | Public domain |
| `gauss` and `rime` from [crypto-notes](https://github.com/anthropics/crypto-notes), commit `a9d52cd`, © 2026 Anthropic PBC | `hsm-board-v6/sealed-pages/signer.patch` holds changes to them, with some of their lines. The rest is fetched from the branch below | MIT or CC0-1.0, your choice. Texts beside the code on that branch |

## Only on other branches

`main` doesn't contain these. Each licence sits beside the code on its branch. If a branch is merged, move its row to the table above.

| Work | Where it's used | Licence |
| --- | --- | --- |
| Rime and five crates beside it (`ct`, `gauss`, `kem`, `mldsa`, `harness`) from [crypto-notes](https://github.com/anthropics/crypto-notes), commit `a9d52cd`, © 2026 Anthropic PBC. Unchanged | `threshold-mldsa/vendor/` on `claude/project-thread-up144y` | [MIT](https://github.com/Ziggista/HSM-lol/blob/claude/project-thread-up144y/threshold-mldsa/vendor/LICENSE-MIT) or [CC0-1.0](https://github.com/Ziggista/HSM-lol/blob/claude/project-thread-up144y/threshold-mldsa/vendor/LICENSE-CC0), your choice. Its test vectors from others keep their own licences |
| Nine header files from NXP's [mcux-secure-subsystem](https://github.com/nxp-mcuxpresso/mcux-secure-subsystem), commit `85d75f3`, © 2018-2026 NXP | `w72/vendor/sss/` on `claude/project-thread-cez963`, for tests on a PC | [BSD-3-Clause](https://github.com/Ziggista/HSM-lol/blob/claude/project-thread-cez963/w72/vendor/sss/LICENSE) |
| Test vectors from [BIP 174](https://github.com/bitcoin/bips/blob/master/bip-0174.mediawiki) | `wallet/check/vectors/bip174.txt` on `claude/project-thread-2lz14o` | BSD-2-Clause, as marked in the file |

## Fetched or consulted, not in this repository

| Work | How it's used | Licence |
| --- | --- | --- |
| NXP's enclave firmware for the W72, `KW47_A2_1_SDKFW4_0.h`, from mcux-secure-subsystem | `w72/fetch.sh` downloads it, and a W72 image built with it contains it | **NXP's own licence, not an open one** (NXP Online Code Hosting Software License, v1.4). Read [its text](https://github.com/nxp-mcuxpresso/mcux-secure-subsystem/blob/85d75f331839b7b4436167e8d0897b1f15caac5b/firmware/LICENSE) before giving anyone an image or a board loaded with it |
| NXP's drivers and device files, and Arm's CMSIS headers | `w72/fetch.sh` downloads them, and W72 images are built from them | Mostly BSD-3-Clause, according to that script. Not checked file by file: do that before passing on an image |
| [NXP Plug & Trust nano package](https://github.com/NXPPlugNTrust/nano-package) | The SE052F driver on the `firmware` branch takes command numbers and NXP's published default link keys from it. No source file is copied | Apache-2.0, per that branch's `THIRD_PARTY_NOTICES.md` |

## Test vectors

The firmware patch also carries a trimmed set of ML-DSA test vectors from NIST's ACVP project. The `firmware` branch has ACVP vectors for its random generator too.
