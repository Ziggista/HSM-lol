# DIY post-quantum HSM and PKI lab

A home-built hardware security module on the RP2350/RP2354A, with ML-DSA-65 certificate keys and 2-of-3 backup, plus a YubiKey and PKI lab guide. The [product specification](product/product-spec.md) has the status of each part.

**Lab use only.** The boards have never been built, the firmware has never run on real hardware, and nothing here is audited or certified.

## What's here

| Path | Contents |
| --- | --- |
| [site/](site/) | The project's front page: a plain-English introduction and a directory, [published here](https://ziggista.github.io/HSM-lol/) |
| [workflows/](workflows/) | **Start here to use it.** draw.io drawings of every job: unlock, sign, offline root, OpenBao or Vault, ML-KEM, sub CA ceremony (with a rehearsal you can run), backup, wipe |
| [diagrams/](diagrams/) | For board versions 3 to 5. Block schematics, and a diagram with commands for each process: root CA, intermediate CA, PKCS#11, backup, updates |
| [yubikeys-and-lab-hsm.md](yubikeys-and-lab-hsm.md) | Choosing YubiKeys and an HSM for the lab |
| [diy-pqc-hsm.md](diy-pqc-hsm.md) | Overview of building your own |
| [product/](product/) | Specification, security policy, provisioning, recovery and [storage tracking](product/storage-tracking.md) |
| [review/](review/) | Independent design review |
| [hsm-board-build-plan.md](hsm-board-build-plan.md) | Ordering, assembly and testing |
| [hsm-board-v3/](hsm-board-v3/) | Board version 3. Factory files finished, not ordered |
| [hsm-board-v4/](hsm-board-v4/) | Board version 4: version 3 plus an NXP MCX W72 that signs ML-DSA itself. **Still being changed.** No decision yet between versions 3 and 4 |
| [hsm-board-v6/](hsm-board-v6/) | Board family 6, on ST's STM32H7S3 with 8 MB of outside memory. Drawn, with factory files. **Not ordered, built or tested**, and no firmware for it yet |
| [hsm-board-v6/ball/](hsm-board-v6/ball/) | Family 6 with the ball-grid version of the same chip: 32 MB of faster outside memory. Drawn, with factory files and firmware that has run on an emulated board. **Not ordered, built or tested.** See [how it runs](hsm-board-v6/ball/how-it-runs.md) |
| [hsm-board-v7/](hsm-board-v7/) | Version 7, research only: chips that would keep all memory inside, with stock and prices. **No chip chosen** |
| [hsm-board/](hsm-board/), [hsm-board-v2/](hsm-board-v2/) | Versions 1 and 2, superseded and kept for reference |
| [hsm-case/](hsm-case/) | 3D-printed case for version 3. Version 4's is in its own folder |
| [hsm-tools/](hsm-tools/) | Scripts that made board version 3, and [check_boards.py](hsm-tools/check_boards.py), which checks every board |
| [mldsa-firmware/](mldsa-firmware/) | Firmware images, patch, certificate tool and emulator changes |
| [firmware-picker/](firmware-picker/) | Web page to choose and download ready-built firmware for board versions 3 and 5, [published here](https://ziggista.github.io/HSM-lol/firmware-picker/) |
| [containers/](containers/) | Two emulated HSMs in Docker, one as a CA and one for other software through PKCS#11. No hardware needed |
| [openbao/](openbao/) | Patch for OpenBao, a CA server, to use the HSM's ML-DSA-87 and ML-KEM-1024 keys |
| [w72-firmware/](w72-firmware/) | How version 4's W72 firmware works. A README only; the code is on a branch, below |
| [bitcoin-multisig/](bitcoin-multisig/) | Plan and first test for Bitcoin multisig signing (PSBT), as a separate firmware build |
| [usb-multi-signing/](usb-multi-signing/) | Thought experiment: several boards on one USB hub for M-of-N signing. Nothing built |
| [pqc-chips-at-distributors.md](pqc-chips-at-distributors.md) | Survey of post-quantum chips you can buy |

## Code on other branches

| Branch | Contents |
| --- | --- |
| [`firmware`](https://github.com/Ziggista/HSM-lol/tree/firmware) | The firmware's full source, on top of pico2hsm's own history |
| [`claude/project-thread-cez963`](https://github.com/Ziggista/HSM-lol/tree/claude/project-thread-cez963) | Firmware for version 4's W72, in `w72/`. Built on `firmware`, not merged |
| [`claude/project-thread-2lz14o`](https://github.com/Ziggista/HSM-lol/tree/claude/project-thread-2lz14o) | Bitcoin PSBT checks, in `wallet/`. Built on `firmware`, not merged |
| [`claude/project-thread-up144y`](https://github.com/Ziggista/HSM-lol/tree/claude/project-thread-up144y/threshold-mldsa) | `threshold-mldsa/`, an experimental PC prototype where several people share one ML-DSA key. Built on `main`, not merged, so links to that folder don't work on `main` yet |

`firmware` and the two branches built on it share no history with `main`, so never merge them into it.

## Committing

Several people or Claude threads can work at once. Each has its own clone and uses [tools/hsm-git](tools/hsm-git), which takes in everyone's commits, checks for secrets, commits and passes the result on:

```sh
tools/hsm-git status
tools/hsm-git save board -m "Move U7 clear of the crystal" hsm-board-v3
tools/hsm-git firmware firmware ~/pico2hsm mldsa
```

## Never commit

Private keys, firmware signing keys, key shares, wrapped key backups, flash dumps or real PINs. The tool refuses the obvious ones, but it can't recognise everything. The PINs in the guides (`123456`, `12345678`) are samples.

## Licences

This project's own work is under the [MIT License](LICENSE): the firmware changes, board and case designs, scripts and documents, on every branch. Anyone may use, change, make and sell it if they keep the notice, and it comes with no warranty.

The boards, firmware and emulator changes build on other people's work, which keeps its own licences. See [THIRD-PARTY.md](THIRD-PARTY.md), and pass those notices on with any copy, firmware image or board. A version 4 board loaded with NXP's enclave firmware also carries NXP's own terms, which aren't open source.
