# M-of-N signing

Several boxes hold one ML-DSA-87 key, and some of them have to agree before a certificate is signed: any 3 of 5, for example. No box and no computer ever holds the key. The certificate is an ordinary one.

**Only the ball board (family 6, STM32H7S3L8H6H) has this.** The other boards can't build it.

**Throwaway keys only, for now:**

- The method is [Rime](https://github.com/anthropics/crypto-notes) (note 000001). It is new, was written with AI, and has not been reviewed by others. There is no standard yet.
- Pending patents on a related method may cover it.
- This code has run in emulators only, never on a real box.

## Use it

Build the computer's part once with `cargo build --release` in `threshold/pc`. The rest is `tools/python/mofn-ca.py`; its `--help` lists every command.

| Step | On the computer | On the boxes |
| --- | --- | --- |
| Make the key | `mofn-ca.py make --need 3 --name "Lab root" --out root.mofn` with all 5 boxes plugged in | PIN. Compare the code on all screens and the computer, then `APPROVE` on each |
| Root certificate | `mofn-ca.py root root.mofn --cn "Lab Root" --out root.pem` with any 3 | PIN. Compare the code, then `APPROVE` on those 3 |
| Replace a lost box | `mofn-ca.py replace root.mofn` with the new box and any 3 of the old ones | PIN. Compare the code on the **new box's screen** with the other three, then `APPROVE` on all 4 |
| Sign a request | `mofn-ca.py issue root.mofn --ca root.pem --csr leaf.csr --out leaf.pem` | The same |

- **Keep copies of the `.mofn` file.** It holds no secret, but the boxes can't sign without it.
- **Replace a broken box soon.** With 3 of 5, any 3 boxes can give a new one the missing part, and the key and its certificates stay. With fewer than 3 left, the key is gone. A key that takes all its boxes, such as 5 of 5, can't replace any.
- **A replaced box still works.** If it was stolen, and not only broken, make a new key.
- **Sometimes it asks for the presses again.** That is part of the method: about 1 key in 100, and 1 signature in 40 at 3 of 5.
- All the boxes of a step have to be plugged into one computer at the same time.

Sizes: 2 to 5 boxes, and 2 or more of them sign. A box has room for parts of 8 keys.

## What a box protects against

| If | Then |
| --- | --- |
| The computer is hacked | It can't sign without the presses. It can show you a false name for what you sign, so compare the boxes' code with one worked out on a second computer: `--save-signed FILE`, then `mofn-ca.py code FILE` there |
| The computer puts its own box into a new key | The codes on the screens differ from box to box, or from the code of the boxes you meant. So compare before you press |
| The computer offers its own box as the replacement | The code on the helpers' screens differs from the new box's own. Press only when they are the same: **one box too many gets a real part of the key** |
| A message is changed on the way | The step ends, and nothing that helps a forger leaves the box |
| Fewer boxes than needed are stolen | They can't sign |
| A box is unplugged or restarts in the middle | It forgets the session. Nothing of a session is ever stored |
| One box cheats | It can stop a signature. The others don't learn which box it was |

Not covered: changing how many boxes hold a key, splitting a key that exists already, and shutting out a stolen box. Each needs a new key.

## How a box is replaced

Any 3 boxes of a 3 of 5 key hold all its pieces between them, so nothing extra is stored for this. The new box makes an ML-KEM-1024 key for this one use. Each helper locks its pieces to that key, and the new box checks every piece against the public data of the key before it stores them.

**This departs from the method as published.** Each two boxes also share a secret that hides their messages. Rime has two kinds of key: in the one used here those secrets are random and would be lost with the box, and only the other kind has a repair. So here the boxes work them out from the pieces, with the formula of that other kind. The paper's proof covers it there, and **nobody has proved it for this combination**. Keys that take all their boxes are not changed.

## How it fits

The original program keeps every attempt of a session in memory and needs 1.2 to 2.7 MB at 3 of 5. Here a box keeps 64 bytes and works the values out again in the next step, and the computer sends the long lists a second time. The box checks them against a hash before anything depends on them. So nothing goes to the outside memory.

Measured on an emulated Cortex-M7, 3 of 5, one box:

| | Making a key | Signing |
| --- | --- | --- |
| Fixed memory (main SRAM) | 79 KB, shared by both | |
| Stack at its deepest | 34 KB | 78 KB |
| Instructions | 1.2 billion | 2.7 billion |
| At the board's 400 MHz, **estimated** | 3 to 5 s | 7 s or more |

With the whole firmware around it, a box that signs uses 101 KB of its 160 KB stack. The board's own program, with RSA, both cards and the serial commands, grows from 657 KB to 841 KB (of 1 MB), and 17 KB of its memory for variables is left.

The emulator counts instructions and not time, so the seconds are a guess until a real chip has run it. They leave out that the program runs from the outside memory, which the firmware drives at 50 MHz, so it may well be slower.

## Folders

| | |
| --- | --- |
| `src/` | One box's side, without the firmware around it. `sign.rs`, `keygen.rs` and `repair.rs` begin with what goes over the wire |
| `tables/` | Numbers for each size, made by `cargo run --release --bin tables -- ../tables` in `pc/` |
| `pc/host/` | The computer's side, and the tests |
| `pc/vendor/` | Rime's own library and what it needs, unchanged but for left-out tests |
| `board/` | Runs one box's part on an emulated Cortex-M7 and measures it: `board/run.sh "3 5"` |
| [`firmware/.../threshold.rs`](../firmware/src/protocol/sc_hsm/commands/threshold.rs) | The commands: `80 54 70` to `80 54 76` |

## How it is tested

- **Against the original, byte for byte.** For all ten sizes, every message of every box equals the one of Rime's library for the same random bytes, in key making and in signing with the same secrets.
- **A replaced box.** What a helper sends equals the library's, byte for byte. For all sizes that allow it, the new box gets the lost one's pieces and signs.
- **With something changed.** One bit is changed at hundreds of places in what the computer sends. No such change gave a signature or a usable key. Also tried: a person who says no, a step left out or repeated, another box, and a full store.
- **Whole boxes.** `stm32h7/tests/test_threshold.py` runs five emulated ball boards with the full firmware and `mofn-ca.py`, then replaces one of them by a sixth. The certificates are checked with the `cryptography` package, which knows nothing of M-of-N.

```sh
(cd threshold/pc && cargo test --release)
(cd stm32h7 && python3 -m pytest tests/test_threshold.py)
```

## Licences

This code is under the MIT licence, like the rest. It follows Rime's library, and `pc/vendor/` holds copies of it: MIT or CC0-1.0, at your choice ([MIT](pc/vendor/LICENSE-MIT), [CC0](pc/vendor/LICENSE-CC0)).
