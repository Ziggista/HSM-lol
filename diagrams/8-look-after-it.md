# 8. Look after it

[Back to the index](README.md). In these pages, `mldsa-ca.py` is short for `python3 mldsa-ca.py`. The [recovery runbook](../product/recovery-runbook.md) has the full list of faults.

## What to do when

```mermaid
flowchart LR
    M["Every 30 days"] --> M1["New issuing revocation list, page 6"]
    H["Twice a year"] --> H1["New root revocation list, page 5<br/>storage check on every board"]
    Y["Once a year"] --> Y1["Each holder checks their share<br/>practise one full restore, page 4"]
    E["Before each expiry"] --> E1["Renew the intermediate, page 6"]
```

## Check a board's health

```mermaid
flowchart TD
    A["Plug it in: damaged copies<br/>are repaired at start-up"] --> B["status"]
    B --> C{"Self-tests passed,<br/>secure chip guards the keys?"}
    C -->|"no"| X["Unplug and try once more.<br/>If it repeats, restore onto<br/>another board, page 4"]
    C -->|"yes"| D["health --check"]
    D --> E{"Both memory chips in use,<br/>nothing beyond repair?"}
    E -->|"yes"| F["Done. Put it away"]
    E -->|"no"| G["Back up every key now.<br/>If it repeats, replace the board"]
```

```sh
mldsa-ca.py status                # no PIN needed
mldsa-ca.py health --check        # user PIN; checks and repairs every copy
```

## PINs

```mermaid
flowchart TD
    A["Plugged in,<br/>not logged in"] --> B{"Right PIN?"}
    B -->|"yes"| C["Logged in<br/>until you unplug it or<br/>the program ends"]
    B -->|"no"| D{"Tries left?"}
    D -->|"yes, one fewer"| A
    D -->|"no"| E["Blocked<br/>keys are safe but can't be used"]
    E --> F["Set a new user PIN<br/>with the SO-PIN"]:::person
    F --> A
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

- **Change a PIN you know:** `pkcs11-tool --change-pin`, with OpenSC's driver. Each change uses up a little of the SE052F for good, so change it only when you need to.
- **Forgot the user PIN:** the SO-PIN sets a new one. **Our tools have no command for this yet.** The board supports it, as `00 2C 02 81` with the new PIN after an SO-PIN login. That needs a small addition to `mldsa-ca.py`.
- **Forgot the SO-PIN:** your keys still sign. Back them up while the user PIN works, then restore onto a fresh board.
- **Forgot both:** restore onto a fresh board from your backup.

## Update the firmware (versions 3 and 4)

Keys and PINs stay. **The update command works in the emulator only, and hasn't been tried on a locked board.** Back up first.

```mermaid
sequenceDiagram
    actor You
    participant OL as Offline computer
    participant PC as Computer
    participant B as Board
    You->>OL: check the release's checksums
    You->>OL: sign-release.py sign, with your board key
    OL-->>You: signed image
    You->>PC: update-mode, then the SO-PIN
    PC->>B: restart into update mode
    You->>B: press APPROVE
    B->>B: wipe all memory, then restart as a USB boot device
    You->>PC: picotool load
    PC->>B: signed image
    B->>B: boot ROM checks the signature
    alt signed with this board's key
        B-->>PC: starts the new firmware
    else any other image
        B-->>PC: stays in boot mode, so load the last good image
    end
    You->>PC: status
```

```sh
tools/sign-release.py sign --release RELEASE_FOLDER --board board.json --key key0.pem --out signed
mldsa-ca.py update-mode
picotool load -x signed/pico2hsm-NAME-key0.uf2
mldsa-ca.py status
```

**Never load a `rollback` build just to try it.** The board then refuses every normal release for good.

## Update the firmware (version 5)

```mermaid
flowchart TD
    A["Run the new release<br/>on an open board first"]:::person --> B["Sign it with the board's key<br/>image.py make"]
    B --> C["Log in with the SO-PIN and<br/>send the image in pieces"]
    C --> D["Press APPROVE"]:::person
    D --> E["Firmware checks the hash<br/>and restarts"]
    E --> F{"Loader: right key,<br/>version not older?"}
    F -->|"yes"| G["Installs it.<br/>The old one is gone"]:::perm
    F -->|"no"| H["Ignores it and starts<br/>the firmware it has"]
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

A signed release that doesn't work makes a locked version 5 board useless, so the first step matters. `mldsa-ca.py` can't send the image yet: `image.py split` prints the raw commands.

## A firmware signing key is lost or leaked (versions 3 and 4)

This is the key that signs firmware for one board, not a CA key.

```mermaid
flowchart TD
    A{"What happened?"}
    A -->|"working key lost"| B["Sign with the spare from now on"]
    A -->|"both lost"| C["The board keeps working<br/>but can never be updated.<br/>Plan to replace it"]
    A -->|"one leaked"| D["Sign the current release with the other key<br/>and install it. It must be built<br/>with retire-boot-key"]
    D --> E["boot-keys: the other key<br/>signed what's running?"]
    E -->|"yes"| F["retire-boot-key 0<br/>SO-PIN and a press"]:::perm
    F --> G["One key left, with no spare"]
    A -->|"both leaked"| H["Retire the board"]
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

## Retire a board

```mermaid
flowchart TB
    A["Keys needed elsewhere?<br/>Restore them there and test"]:::person --> B["INITIALIZE<br/>erases all keys, copies and PINs"]:::perm --> C["Destroy the board"]:::perm --> D["Destroy its signing keys"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

INITIALIZE erases CA keys only. PIV and OpenPGP keys, if you made any, have resets of their own.
