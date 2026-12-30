# 3. Set up a board

[Back to the index](README.md). **Not tried on real hardware.** Exact commands for the permanent steps are in the [provisioning checklist](../product/provisioning-procedure.md) and the guides it names. Follow those on the day, not this page alone.

## A board's life

```mermaid
flowchart TD
    A["Blank<br/>straight from the factory"] -->|"load the bench build"| B["Bench board<br/>throwaway keys only"]
    B -->|"burn fuses,<br/>turn on secure boot"| C["Locked<br/>for good"]:::perm
    C -->|"INITIALIZE:<br/>set both PINs"| D["Initialised, no keys"]
    D -->|"check status,<br/>split the backup key"| E["In use<br/>make keys, sign, update"]
    E -->|"INITIALIZE again<br/>erases every CA key"| D
    E -->|"INITIALIZE,<br/>then destroy"| F["Retired"]:::perm
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

For learning, you can stop at **Bench**. It works like the real thing, but anyone can look up the key that protects its storage.

## Lock a version 3 board

Practise on the board you've named as the one to risk. Orange steps burn fuses and can't be undone.

```mermaid
flowchart TD
    A["Check for shorts, then 3.3 V and 1.1 V"]:::person --> B["Read the chip revision<br/>it must be A4"]
    B --> C["Load the bench build<br/>test memory, lights, button, SE052F"]
    C --> D{"All pass?"}
    D -->|"no"| D1["Repair, or keep as a bench board"]
    D -->|"yes"| E["On an offline computer:<br/>make this board's two signing keys,<br/>sign the firmware and flash layout"]:::person
    E --> S1["Stage 1: burn the prints of both keys"]:::perm
    S1 --> S2["Stage 2: burn the storage secret"]:::perm
    S2 --> S2b["Format the store, then INITIALIZE<br/>with temporary PINs.<br/>This ties the SE052F to this board"]:::perm
    S2b --> G{"status says<br/>'guards the PINs and keys'?"}
    G -->|"no"| STOP["Stop. The chip is<br/>probably badly soldered"]
    G -->|"yes"| S3["Stages 3 and 4: close the spare key slots,<br/>lock the storage secret"]:::perm
    S3 --> S5["Stage 5: signed firmware, then secure boot on.<br/>Point of no return"]:::perm
    S5 --> S6["Stages 6 to 8: trim boot options,<br/>glitch detector, production mode"]:::perm
    S6 --> T["Make a test key, sign, verify, delete it"]
    T --> S9["Turn the debug port off"]:::perm
    S9 --> I["INITIALIZE again<br/>so it leaves with no keys"]
    I --> U["Try the update command,<br/>then close and seal the case"]:::person
    U --> H["Hand over the board<br/>and both signing keys"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

- **Test boards share one test key.** Such a board stays a test board for good, so never give one away.
- **Boards for other people** need a release built with `require-secure-chip`. It refuses to set up a board whose SE052F doesn't answer.

## Lock a version 5 board

**No tool does this yet, on purpose.** Each step has to be tried on spare chips first. The order matters: locking changes the storage key, so PINs come last.

```mermaid
flowchart TD
    A["Turn TrustZone on"] --> B["Load our loader, built with your own key,<br/>and the signed firmware"]
    B --> C["Test everything while the chip is open"]:::person
    C --> D["Set the secure area,<br/>hide and write-protect the loader,<br/>fix the start address"]
    D --> E["Close the debug port, RDP = 0xCC"]:::perm
    E --> F["Restart and check the four lock flags"]
    F --> G["INITIALIZE and set the PINs"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

Details: [docs/STM32U5.md](https://github.com/ziggista/hsm-lol/blob/claude/project-thread-2ddy5e/docs/STM32U5.md).

## Set your PINs (INITIALIZE)

Do this on every board, bench boards included. **It erases every CA key on the board.**

```mermaid
sequenceDiagram
    actor You
    participant PC as Computer
    participant M as Main chip
    participant S as SE052F
    You->>PC: sc-hsm-tool --initialize
    PC->>You: asks for the SO-PIN and user PIN
    PC->>M: INITIALIZE
    M->>M: erase old keys, make a new storage secret
    M->>S: seal the secret behind the user PIN
    M->>S: seal it again behind the SO-PIN
    M-->>PC: done
    You->>PC: mldsa-ca.py status
    PC-->>You: "guards the PINs and keys"
```

```sh
sc-hsm-tool --initialize          # leave out --dkek-shares, and set no PUK
python3 mldsa-ca.py status        # expect: secure chip: guards the PINs and keys
```

| PIN | Format | Wrong tries allowed | Used for |
| --- | --- | --- | --- |
| User PIN | Use 6 to 16 characters | 3, unless you choose another number | Making keys, signing, backups |
| SO-PIN | 16 hex digits | 5 | Splitting and restoring the backup key, turning a key's press off, updates |

Write the SO-PIN down and keep it away from the board. There is no PUK.

**What `status` can say about the secure chip**

| Message | What to do |
| --- | --- |
| guards the PINs and keys | Carry on |
| found, but not in use | INITIALIZE to put it to use |
| NONE FOUND | Stop. The board works, but with less protection |
| NOT ANSWERING | Unplug and retry once. If it repeats, restore your keys onto another board |

Run `mldsa-ca.py` from `tools/python` in the firmware source. It needs `pyscard`, and `cryptography` 47 or later.

**Next:** [split the backup key](4-back-up-and-restore.md) before you make any CA key.
