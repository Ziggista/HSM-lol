# Two-letter commands on the serial port

A certificate authority with nothing but a terminal program: make keys, a root and sub CAs, sign certificates and revocation lists, back up and restore.

**It has never run on a real board.** It is tested on a PC and on an emulated Cortex-M33. See [What was tested](#what-was-tested).

## Connect

Any terminal program at **115200 baud, 8N1, no flow control**. On Linux: `tio /dev/ttyUSB0`. Press ENTER for the prompt, and type `HE` for the list.

A command is two letters, in capitals or not, then its details. What you leave out is asked for. Put a name with spaces in `"`. Ctrl-C stops a command.

Each ends with `OK`, or with `NO:` and the reason. The prompt says who is logged in: `>`, `user>`, `officer>` or `user+officer>`. With `W72` in front, the user typed [the W72's PIN](#keys-in-the-w72).

Four things never happen on the terminal:

- **PINs** are typed on the box's keys.
- **Approvals** are presses of `APPROVE`, after the screen says what it is for. Before a certificate is signed it shows the first 16 characters of its name, the CA's key, the last day and the start of the new key's code. Trust the screen, not the terminal: the PC shows the terminal's text and could change it.
- **Paper shares** are shown on the box's screen and typed on its keys.
- **Keys** leave only encrypted, as a backup.

## The PC and the terminal take turns

The first command here that changes something, or a login, takes the box from the PC. The PC is refused with `6985` until `LO`, or until nothing was typed for 10 minutes. Neither side ever gets the other's login.

`HE ST CK LG LK VW XC HL WS` need no login and leave the PC alone.

## Commands

### The box

| Command | What it does | Login |
| --- | --- | --- |
| `HE` | List the commands | |
| `ST` | Serial number, self-tests, clock, PINs, backup key | |
| `CK 2027-01-31 13:05` | Set the clock, in UTC. Without a time: show it | Officer to set |
| `LG 20` | The newest 20 entries of the log | |
| `SU 5` | Set up a new box with both PINs. 5 wrong user PINs in a row block it. **On a box in use it wipes keys, certificates and PINs** | Asks for the PIN |
| `LI USER`, `LI OFFICER` | Log in. Both can be logged in together | |
| `LO` | Log out, and let the PC in again | |
| `CP USER`, `CP OFFICER` | Change a PIN | Asks for the PIN |
| `NP` | New user PIN, after a blocked or forgotten one | Officer |
| `FU`, `WZ` | Only say where firmware updates and the full wipe are: over USB, and with the ZEROISE switch | |

### Keys and backups

| Command | What it does | Login |
| --- | --- | --- |
| `LK` | List keys and their certificates | |
| `GK 1 ML-DSA-87` | Make key 1. Kinds: `ML-DSA-87`, `ML-DSA-65`, `ML-KEM-1024`, `ML-KEM-768` | User |
| `DK 1 DELETE` | Delete key 1 and its certificate for good | User |
| `KP 1 OFF` | Key 1 no longer needs the `APPROVE` press. `ON` is how each key starts | Officer |
| `SP 3 2 PAPER` | Make the backup key and split it: 3 shares, any 2 restore. Once per box | Officer |
| `SP 3 2 FILES` | The same, each share encrypted for its holder's share key, which you paste | Officer |
| `BK 1` | Print key 1's encrypted backup | User |
| `RS PAPER`, `RS FILES` | Put the backup key back from its shares | Officer |
| `IK 1` | Bring key 1 in from its backup, after `RS`. Paste the backup | User |

### Keys in the W72

Only on the ball board, and never run on a real one. With DIP switch 7 on, the user PIN is the W72's own: [how it works](STM32H7.md#the-w72-and-switch-7).

| Command | What it does | Login |
| --- | --- | --- |
| `WS` | The W72's power, PIN, tie to this box, debug port and firmware | |
| `WP` | Tie a new W72 to this box, once. Lock the W72 first | Officer |
| `NP`, switch 7 on | Give the W72 a PIN, or a new one | Officer |
| `GK 2`, switch 7 on | Make key 2 in the W72. Always ML-DSA-87. **It has no backup** | User |

`MR`, `IC`, `IS`, `SR`, `RL` and `DK` work with such a key as with any other, while switch 7 is on. `RC` and `BK` refuse it: a root belongs in the main chip, and there is nothing to back up.

### Certificates

| Command | What it does | Login |
| --- | --- | --- |
| `RC 1 "CN=Lab root,O=Home" 3650 1` | Root certificate for key 1: 3650 days, one level of CAs below it (`0` to `9`, or `ANY`). Then asks for two web addresses, or `NONE` | User |
| `MR 2 "CN=Lab sub CA"` | Certificate request for key 2 | User |
| `SR 1 1825 0` | Sign a sub CA's request with CA key 1. Paste the request | User |
| `IC` | Import this box's certificate from its CA. Paste it. Again with the same certificate: change its web addresses | User |
| `IS 2 SERVER 90` | Sign a request with CA key 2. For `SERVER`, `USER`, `MAIL`, `CODE` or `ANY` | User |
| `VW 1`, `VW LAST`, `VW ISSUED`, `VW PASTE` | Show key 1's certificate, the last thing printed, the list of issued ones, or anything you paste | |
| `XC 1`, `XC LAST` | Print key 1's certificate, or the last thing again | |
| `DC 1` | Delete key 1's certificate. The key stays | User |
| `RV 2 4F3A KEY` | Revoke the certificate of CA key 2 whose serial number starts with `4F3A`. Reasons: `UNKNOWN KEY CA MOVED REPLACED CLOSED` | User |
| `RV 2 CRL` | Read this CA's older list back into the register | User |
| `RL 2 30` | Sign the revocation list; the next one is due in 30 days | User |

The two web addresses go into each certificate that the CA signs: where its revocation list is, and where its own certificate is.

### Storage health

| Command | What it does | Login |
| --- | --- | --- |
| `HL` | State of the key store's copies, the secure chip and the backup lock. On the ball board also [how worn the memory chips are](STORAGE_HEALTH.md) | |
| `RP` | Check every copy, and mend what differs | Either |
| `OD` | Open a refused key store, to read only | Officer |
| `AS ACCEPT` | Accept an older key store, after `OD`. What changed since is lost | Officer |
| `FS WIPE` | Start an empty key store. Wipes keys, certificates and the user PIN; the officer's PIN stays | Officer |

## From a new box to a server certificate

On the offline root box:

```text
SU 5
CK 2027-01-31 13:05          after LI OFFICER
SP 3 2 PAPER                 write each share down from the screen
LI USER
GK 1 ML-DSA-87
BK 1                         save the block
RC 1 "CN=Lab root" 7300 1
SR 1 3650 0                  paste the sub CA's request, save the certificate
LO
```

On the sub CA's box, set up the same way:

```text
GK 1 ML-DSA-87
MR 1 "CN=Lab sub CA"         take this block to the root
IC                           paste what the root signed
IS 1 SERVER 90               paste the server's request
RL 1 30                      publish this list, even when it is empty
```

**Before you sign, compare the key code.** The box prints one for each request, and it is on the screen of the box that made it.

## Text blocks and the PC tool

Everything that goes in or out is a text block between `-----BEGIN` and `-----END` lines. Certificates, requests and lists are standard PEM, which OpenSSL 3.5 or later reads. Three blocks are our own:

| Block | What | Same as the file of |
| --- | --- | --- |
| `HSM SHARE KEY` | Public key that a share is encrypted for | `NAME.pub` of `mldsa-ca.py holder-key` |
| `HSM SHARE` | Encrypted share | `mldsa-ca.py split` |
| `HSM KEY BACKUP` | Encrypted key | `mldsa-ca.py backup` |

`mldsa-ca.py` takes such text, saved from the terminal, wherever it takes the file. `mldsa-ca.py text FILE` prints a file as the block to paste. It refuses plain shares and key files: those never go over this port.

The box accepts up to 4 KB of typing while it is busy. A paste that loses a character is refused as damaged, and you can paste it again.

## Limits

- **Only ML-DSA keys sign here.** RSA and P-384 keys are listed, and the PC tools use them. The box does check requests from some older kinds of key, and says so when it can't.
- **6 stored certificates and 144 issued ones** in the register. An entry leaves 60 days after its certificate has ended. When the register is full, `IS` and `SR` are refused.
- **About 80 revoked certificates fit on a list.**
- **The log keeps the newest 240 to 360 entries.** It is not signed.
- **No clock battery, no lasting time.** Without one, `CK` is needed after each power-up before anything can be signed. The PIN holder sets the clock, so its time is only as good as they are.
- **A key with the press turned off** shows nothing on the screen when the PC uses it, and that use isn't in the log.
- **`SU` also wipes the register.** Keep the last revocation list: `RV 1 CRL` reads it back in.
- **No firmware update and no full wipe** over this port.
- In `approved-mode` builds shares are always encrypted for a holder, never on paper.

## On a board

Feature `serial-cli` of `pico2hsm-firmware`, which also needs `mldsa` and the code in `firmware/src/port/`. A board then has to:

1. hand each received byte to `port::serial::received`, and call `port::serial::damaged` after a framing or overrun error;
2. send what `port::serial::next_to_send` gives, and wait in `port::serial::to_send` when there is nothing;
3. have the keys and screen of a PIN pad;
4. give `Chip::utc` and `Chip::set_utc`, if it has a clock with a battery. Otherwise the time runs on from `CK` until power is lost.

`terminal()` in `stm32u5/emu/src/main.rs` is an example. **The family 5a firmware (`stm32u5/app`) doesn't do this yet**, so its port stays silent. The family 6 ball board's does (`stm32h7/app/src/serial.rs`), with its battery clock.

On the build for "Large" it adds 77 KB of flash (628,396 bytes instead of 550,972, of 842,752) and 45 KB of RAM, measured on 2027-01-01.

## What was tested

| Part | PC tests | Emulated board | Real board |
| --- | --- | --- | --- |
| Commands, from setting up to a revoked certificate | Yes | Yes | No |
| Certificates, requests and lists | Yes | Yes, checked by OpenSSL's library and its `x509` and `crl` tools | No |
| The PC and the terminal taking turns | No | Yes | No |
| Shares on paper, to a second box | Yes | Yes. No share in the terminal's text | No |
| Encrypted shares and backups with `mldsa-ca.py` | Yes | Yes, both ways | No |
| `HL`, `RP`, `OD`, `AS`, `FS` | Yes, with a made-up store | `HL`, `RP`, `FS` | No |
| Serial port at 115200 baud | No | Yes, a stand-in at that speed | No |
| Keys in the W72 | Yes, up to a revocation list | `WS`, `WP`, `NP`, `GK` and `MR` on the [model of the ball board](STM32H7.md#what-was-tested-where) | No |
| Clock with a battery, secure chip | No | `CK`, `SU`, `LI` and `HL` on the [model of the ball board](STM32H7.md#what-was-tested-where) | No |

```sh
cargo test -p pico2hsm-firmware --lib --no-default-features --features stm32u5a5,serial-cli,rsa --target x86_64-unknown-linux-gnu cli::
cd stm32u5 && cargo build --release -p emu
python3 ../tools/sign-firmware.py target/thumbv8m.main-none-eabihf/release/emu
python3 -m pytest tests/test_cli.py
```
