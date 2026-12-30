# 1. Hardware

[Back to the index](README.md). These are block schematics. The full circuits are the `schematic.pdf` files: [version 3](../hsm-board-v3/schematic.pdf), [version 4](../hsm-board-v4/schematic.pdf), [version 5](../hsm-board-v5/schematic.pdf).

## The whole system

```mermaid
flowchart TB
    subgraph PC["Your computer"]
        T["mldsa-ca.py"]
        O["OpenSSL, OpenBao, OpenSC"]
        D["PKCS#11 driver"]
        R["pcscd<br/>smart card service"]
        O --> D --> R
        T --> R
    end
    subgraph HSM["HSM board, in a sealed case"]
        M["Main chip<br/>firmware, signing, key store"]
        S["SE052F<br/>checks PINs, holds a storage secret"]:::chip
        F["Two M95P08 memory chips<br/>copies A and B"]
        B["APPROVE button<br/>green and red lights"]:::person
        M --- S
        M --- F
        M --- B
    end
    R <-->|"USB-C, smart card (CCID)"| M
    U(["You"]):::person -->|"PIN, typed on the computer"| PC
    U -->|"one press for each signature"| B
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

- **The private key stays on the board.** It leaves only as an encrypted backup.
- **The board has no screen in normal use,** so APPROVE means "sign what my computer just sent". Trust the computer you plug it into.
- **The SE052F is the only certified part.** The board as a whole isn't certified.

## Board version 3 (RP2354A)

The furthest along: its firmware release is built and tested in an emulator. 63.8 × 34 mm, two layers.

```mermaid
flowchart TB
    J1["J1: USB-C"] -->|"5 V"| F1["F1: 500 mA fuse"] --> U2["U2: AP2112K<br/>3.3 V regulator"]
    J1 <-->|"USB data"| U5["U5: USBLC6<br/>static protection"]
    U5 <--> MCU
    U2 -->|"3.3 V"| MCU
    Y1["Y1: 12 MHz crystal<br/>L1: 1.1 V core supply"] --- MCU
    subgraph MCU["U14: RP2354A main chip"]
        CPU["Two Cortex-M33 cores<br/>520 KB memory"]
        FL["2 MB flash inside:<br/>firmware, working key copy"]
        OTP["Fuses: storage secret,<br/>boot key prints"]:::secret
    end
    MCU <-->|"SPI1<br/>GPIO12-15"| U3["U3: M95P08<br/>copy A"]
    MCU <-->|"SPI0<br/>GPIO4-7"| U4["U4: M95P08<br/>copy B"]
    MCU <-->|"I2C0 GPIO20, 21<br/>reset GPIO22"| U6["U6: SE052F"]:::chip
    MCU <-.->|"I2C1 GPIO26, 27<br/>28, 29"| U7["U7: TPM position<br/>empty"]
    MCU <-->|"GPIO16 button<br/>GPIO17, 18 lights"| UI["SW3: APPROVE<br/>D1 green, D2 red"]:::person
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

- U2 also feeds U3, U4, U6 and the lights.
- **Not drawn:** the boot button (`USBDEV1`), the reset button (`RESET1`) and the debug header (J2, not fitted). All are inside the case.
- The full pin map is in the [version 3 README](../hsm-board-v3/README.md#pin-map).

## Board version 4 (version 3 plus a signing chip)

Everything in version 3 stays, except the empty TPM position. The board is 4 mm deeper. Only the new parts are drawn in detail.

```mermaid
flowchart TB
    V3["All of version 3<br/>except the TPM position"] --- MCU["U14: RP2354A"]
    MCU <-->|"SPI1: GPIO24 to 27<br/>encrypted link"| W["U8: NXP MCX W72"]
    MCU -->|"GPIO23 boot select<br/>GPIO29 reset"| W
    W -->|"GPIO28 ready"| MCU
    subgraph W72["Inside U8"]
        E["EdgeLock enclave<br/>makes ML-DSA keys<br/>and signs with them"]:::secret
    end
    W --- W72
    CASE["CASE hole<br/>for a case switch"] --> W
    MCU -->|"GPIO2, 3, 8 to 11"| SCR["J5: optional screen"]
    SW4["SW4 NEXT, optional"]:::person -->|"GPIO19"| MCU
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

**A key made in the W72 can't be backed up.** Use it for an intermediate CA that the root can replace, never for a root. Details: [version 4 README](../hsm-board-v4/README.md).

## Board version 5 (STM32U5A5)

The newest design. More memory, faster USB, and the W72 is gone. 63.8 × 38 mm, four layers. Its firmware builds, but USB and the chip-specific parts are untested.

```mermaid
flowchart TB
    J1["J1: USB-C"] -->|"5 V"| F1["F1: 500 mA fuse"] --> U2["U2: AP2112K<br/>3.3 V regulator"]
    J1 <-->|"USB data<br/>480 Mbit/s"| U5["U5: USBLC6<br/>static protection"]
    U5 <-->|"PA11, PA12"| MCU
    U2 -->|"3.3 V"| MCU
    Y1["Y1: 16 MHz crystal<br/>L1: core supply, VDD11"] --- MCU
    subgraph MCU["U1: STM32U5A5RJT6Q main chip"]
        CPU["One Cortex-M33 core<br/>160 MHz, 2.5 MB memory"]
        FL["4 MB flash inside:<br/>loader, firmware, copy C"]
        HK["Hidden per-chip key<br/>no code can read it"]:::secret
    end
    MCU <-->|"SPI2<br/>PB10, PC2, PC3, PC0"| U3["U3: M95P08<br/>copy A"]
    MCU <-->|"SPI3<br/>PC10-12, PD2"| U4["U4: M95P08<br/>copy B"]
    MCU <-->|"I2C2 PB13, PB14<br/>reset PC6"| U6["U6: SE052F"]:::chip
    MCU <-->|"PC1 button<br/>PA2, PA3 lights"| UI["SW3: APPROVE<br/>D1 green, D2 red"]:::person
    TP["CASE hole<br/>for a case switch"] -->|"PC13<br/>tamper input"| MCU
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

- U2 also feeds U3, U4, U6 and the lights.
- **Not drawn:** the boot button (SW1, on PH3), which works only until the chip is locked, the debug holes (J2), and the optional screen (J5) and NEXT button (SW4), which have no firmware for this board yet.
- The full pin map is in the [version 5 README](../hsm-board-v5/README.md#pin-map).

## The versions side by side

| | Version 3 | Version 4 | Version 5 |
| --- | --- | --- | --- |
| Main chip | RP2354A | RP2354A | STM32U5A5RJT6Q |
| Memory | 520 KB | 520 KB | 2.5 MB |
| Copies of the key store | 3 | 3 | 3 |
| SE052F | Yes | Yes | Yes |
| ML-DSA key locked inside a chip | No | Yes, in the W72, with no backup | No |
| Who checks the firmware's signature | The chip's boot ROM, against fuses | The same | Our own loader, in locked pages |
| Case-open detection | No | Hole only, no switch yet | Input on the main chip |
| State | Factory files done, release firmware tested in an emulator | Drawn, not ready to order | Drawn, not ready to order |
