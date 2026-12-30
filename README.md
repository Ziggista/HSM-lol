# DIY post-quantum HSM and PKI lab

A home-built hardware security module on the RP2350/RP2354A, with ML-DSA-65 certificate keys and 2-of-3 backup, plus a YubiKey and PKI lab guide.

**Lab use only.** The boards have never been built, the firmware has never run on real hardware, and nothing here is audited or certified.

## What's here

| Path | Contents |
| --- | --- |
| [yubikeys-and-lab-hsm.md](yubikeys-and-lab-hsm.md) | Choosing YubiKeys and an HSM for the lab |
| [diy-pqc-hsm.md](diy-pqc-hsm.md) | Overview of building your own |
| [product/](product/) | Specification, security policy, provisioning and recovery |
| [review/](review/) | Independent design review |
| [hsm-board-build-plan.md](hsm-board-build-plan.md) | Ordering, assembly and testing |
| [hsm-board-v3/](hsm-board-v3/) | Current board. [Version 2](hsm-board-v2/) and [version 1](hsm-board/) are kept for reference |
| [hsm-case/](hsm-case/) | 3D-printed case |
| [mldsa-firmware/](mldsa-firmware/) | Firmware patch, images, certificate tool and emulator changes |

The firmware's full source, with pico2hsm's own history underneath, goes on the separate `firmware` branch. It shares no history with `main`, so never merge the two.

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

The boards, firmware and emulator changes build on other people's work. See [THIRD-PARTY.md](THIRD-PARTY.md). No licence has been chosen yet for this project's own files.
