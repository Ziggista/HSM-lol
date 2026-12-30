# 2. Firmware and keys

[Back to the index](README.md). Drawn from the source on the [`firmware` branch](https://github.com/ziggista/hsm-lol/tree/firmware) (commit `84df4bc`) for version 3. Differences on version 5 are noted.

## Firmware blocks

```mermaid
flowchart TB
    USB["USB: smart card reader (CCID)"] --> DIS["Command dispatcher"]
    DIS --> SC["SC-HSM applet<br/>CA keys, backup, status"]
    DIS --> PIV["PIV applet"]
    DIS --> PGP["OpenPGP applet"]
    SC --> GATE
    PIV --> GATE
    PGP --> GATE
    subgraph GATE["Checks before a key is used"]
        PIN["PIN verified"] --> POL["Key policy<br/>and use counter"] --> PRE["APPROVE pressed"]:::person
    end
    GATE --> CRY["Cryptography<br/>ML-DSA-65, ECDSA, RSA, AES<br/>random generator, self-tests"]
    PIN <--> CHIP["Secure chip driver<br/>SE052F"]:::chip
    CRY <--> KS["Key store<br/>encrypts, journals, detects rollback"]
    KS --> MIR["Three-copy layer<br/>finds and repairs damage"]
    MIR --> C1["Main chip's flash"]
    MIR --> C2["Chip A"]
    MIR --> C3["Chip B"]
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

- **Only the SC-HSM applet's PINs and keys use the SE052F.** PIV and OpenPGP have their own PINs, which the main chip checks.
- **Version 3 and 4:** one processor core runs USB and flash writes, and the other runs commands and cryptography. **Version 5** has one core for everything.

## Start-up

On versions 3 and 4, the chip itself checks the firmware's signature. On version 5, our loader does.

```mermaid
flowchart TD
    P["Power on"] --> Q{"Which board?"}
    Q -->|"3 or 4"| R["Boot ROM checks the signature<br/>against the key prints in the fuses"]
    Q -->|"5"| L["Our loader checks the locks,<br/>the signature and the version,<br/>then hides itself"]
    R -->|"bad"| RB["Stays in USB boot mode<br/>until a good image is loaded"]
    L -->|"bad"| LB["Red light blinks 1 to 4 times<br/>and nothing starts"]
    R -->|"good"| T1["First self-tests:<br/>hashes, AES, random generator"]
    L -->|"good"| T1
    T1 -->|"fail"| F1["Red blinking, restart,<br/>never appears on USB"]
    T1 -->|"pass"| K["Work out the storage key,<br/>open the key store,<br/>repair damaged copies"]
    K --> T2["Second self-tests:<br/>signatures, ML-DSA,<br/>the firmware's own signature"]
    T2 -->|"fail"| F2["Every command refused<br/>until a restart passes"]
    T2 -->|"pass"| OK["Ready for commands"]
```

The boot ROM checks signatures only after set-up has turned secure boot on ([page 3](3-set-up-a-board.md)). Before that, a board runs any firmware.

## One signature, from start to finish

This is what happens each time the CA signs, on a board whose SE052F is in use. PKCS#11 takes the same path.

```mermaid
sequenceDiagram
    actor You
    participant PC as Computer
    participant M as Main chip
    participant S as SE052F
    You->>PC: type the user PIN
    PC->>M: VERIFY with the PIN
    M->>M: turn the PIN into a 16-byte key,<br/>using the fuse secret
    M->>S: try that key (encrypted link)
    alt wrong PIN
        S-->>M: refused, attempts left
        M-->>PC: wrong PIN, 2 attempts left
    else right PIN
        S-->>M: storage secret
        M-->>PC: logged in
    end
    PC->>M: sign this certificate, with key 2
    M->>M: open the key, check its policy
    M-->>You: green light blinks
    You->>M: press APPROVE (within 30 seconds)
    M->>M: rebuild the full key, sign,<br/>verify the signature, wipe the key
    M-->>PC: signature, 3,309 bytes
    PC->>PC: put it in the certificate
```

The login lasts until you unplug the board, or the program ends or logs out. Each further signature needs only another press.

## What protects a key

Read this from the bottom up: a thief needs everything below a box to open it.

```mermaid
flowchart BT
    FUSE["Storage secret in the fuses<br/>64 random bytes, one per board<br/>version 5: hidden chip key"]:::secret
    PIN["Your PIN or SO-PIN"]:::person
    FUSE --> SMK["Storage master key<br/>worked out at each start,<br/>in memory only"]:::secret
    FUSE --> PK["PIN key<br/>16 bytes"]
    PIN --> PK
    PK --> SE["SE052F compares it<br/>and counts attempts"]:::chip
    SE --> SS["Second storage secret<br/>in memory only while logged in"]:::secret
    SS --> IN["Inner layer: encrypts CA keys<br/>and the backup key"]
    SMK --> OUT["Outer layer: encrypts<br/>every object in the store"]
    IN --> OUT
    OUT --> COP["Three identical copies:<br/>main chip, chip A, chip B"]
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef chip fill:#cdebd0,stroke:#207030,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

| If someone has | Can they use your keys? |
| --- | --- |
| The memory chips, or a copy of them | No |
| All the flash and the fuse secret | No, they also need the PIN, and the SE052F counts attempts |
| The board and the user PIN | **Yes** |
| A backup file alone | No |
| A backup file and two shares, with those holders' key files and passphrases | **Yes** |
| Control of the computer while you're logged in | One signature for each press you give. **Unlimited** for a key whose press is turned off |

## The three copies

```mermaid
flowchart TD
    W["At start-up, on request,<br/>or when a read fails"] --> A{"Main chip's copy<br/>matches its checksum?"}
    A -->|"yes"| B["Rewrite any outside copy<br/>that differs"]
    A -->|"no"| C{"An outside copy<br/>is good?"}
    C -->|"yes"| D["Restore the main chip's copy from it"]
    C -->|"no"| E{"Bit-by-bit vote of<br/>all three matches?"}
    E -->|"yes"| D
    E -->|"no"| F["Report the loss.<br/>Restore from your backup, page 4"]
```

The main chip's own copy wins while it's readable. So nobody can bring back a deleted key by rewriting an outside chip, and the PIN counters are never stored there.

**Three copies aren't a backup.** All are locked to that one main chip and SE052F.

## Where things sit in flash

| Version 3 and 4, 2 MB | Contents | Readable over USB in boot mode, once locked? |
| --- | --- | --- |
| 0 to 8 KB | Flash layout | Yes, but not changeable |
| 8 to 864 KB | Firmware | Yes. An update writes here |
| 864 to 896 KB | Store identity and SO-PIN block | No |
| 896 to 960 KB | PIN counters | No |
| 960 to 1,008 KB | RSA keys made ahead of time | No |
| 1,008 to 1,024 KB | Checksums of the working copy | No |
| 1,028 to 2,048 KB | Key store, working copy | No |

| Version 5, 4 MB | Contents |
| --- | --- |
| Pages 0 to 7 | Loader: never writable, hidden after start-up |
| Pages 8 and 9 | Lowest firmware version accepted: hidden after start-up |
| Pages 10 to 112 | Installed firmware |
| Pages 113 to 215 | A new firmware image waiting to be checked |
| Pages 216 to 255 | Counters, identity, RSA keys made ahead of time, checksums |
| Pages 257 to 511 | Key store, copy C |
