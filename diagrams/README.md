# HSM diagrams and process guides

As of 30 December 2026. Block diagrams of the HSM, and one diagram with its commands for each job you do with it. The diagrams draw themselves on GitHub.

**No board has been built, and no firmware has run on a real chip.** The board diagrams come from the design files. The processes were tested on a PC and in an emulator by earlier work, except the steps marked "not tried".

For these pages, I ran the `mldsa-ca.py` and OpenSSL commands on pages 4 to 6 as written, with OpenSSL 3.5, against a small stand-in for the board. That checks the commands and the certificates, not the firmware. I didn't rerun the PKCS#11 commands on page 7 or OpenSC's commands: they follow the driver's own guide and test script.

## Pages

| Page | What it shows |
| --- | --- |
| [1. Hardware](1-hardware.md) | The whole system, and block schematics of board versions 3, 4 and 5 |
| [2. Firmware and keys](2-firmware-and-keys.md) | Firmware blocks, start-up, what happens in one signature, how keys are protected |
| [3. Set up a board](3-set-up-a-board.md) | From a blank board to one that's ready for keys |
| [4. Back up and restore](4-back-up-and-restore.md) | The 2-of-3 split, backup files, restoring, what to do when something is lost |
| [5. Act as a root CA](5-root-ca.md) | Make the root, sign an intermediate, publish its revocation list |
| [6. Act as an intermediate CA](6-intermediate-ca.md) | Get certified, issue, revoke, renew, replace |
| [7. Use it through PKCS#11](7-pkcs11.md) | OpenSSL, OpenBao and OpenSC |
| [8. Look after it](8-look-after-it.md) | PINs, health checks, firmware updates, a leaked signing key, retiring a board |

## The whole job in one picture

```mermaid
flowchart TD
    A["Set up two boards<br/>page 3"] --> B["Split the backup key 2-of-3<br/>on each board, page 4"]
    B --> C["Root board, offline<br/>make the root key and certificate<br/>page 5"]
    B --> D["Issuing board<br/>make the intermediate key and request<br/>page 6"]
    C --> E["Back up both keys<br/>and practise a restore, page 4"]
    D --> E
    E --> F["Root signs the intermediate<br/>page 5"]
    F --> G["Lock the root board away"]
    F --> H["Intermediate issues certificates<br/>by hand, page 6<br/>or through PKCS#11, page 7"]
    H --> I["Revoke, renew, publish lists<br/>page 6"]
    G -->|"when the root's list is due"| J["Root signs a new revocation list<br/>page 5"]
```

## Colours

```mermaid
flowchart LR
    S["Secret:<br/>never let it out"]:::secret
    C["Certified chip"]:::chip
    P["A person does this"]:::person
    X["Can't be undone"]:::perm
    N["Everything else"]
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

## Which board and which firmware

| | Version 3 | Version 4 | Version 5 |
| --- | --- | --- | --- |
| Main chip | RP2354A | RP2354A | STM32U5A5 |
| Firmware | The `firmware` branch, which has the tested release | The same, plus the W72 code on [its own branch](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-pv8ydh) | [Its own branch](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-2ddy5e) |
| Pages 4 to 7 apply? | Yes | Yes | Yes for root and intermediate keys. It has no W72, and its branch doesn't have the PKCS#11 driver yet |
| Set-up and updates | Page 3 and page 8 | As version 3, plus pairing the W72 | Different: see the version 5 parts of those pages |

## Not drawn here

- **Bitcoin multisig:** shelved. It's on [its own branch](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-2lz14o).
- **Threshold ML-DSA,** where several people share one signing key: a PC prototype that doesn't run on the HSM. It's on [its own branch](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-up144y/threshold-mldsa).
- **Smart card login (PIV) and OpenPGP:** the firmware includes both, but this project hasn't written or tried a process for them.
