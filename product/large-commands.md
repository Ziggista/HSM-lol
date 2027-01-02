# "Large" HSM: are the two-letter commands complete?

31 December 2026, for board version 5 rev C. This checks feature F7 of the [specification](large-spec.md) against everything a certificate authority (CA) has to do. Firmware read: branch `firmware` at `ee88c77`.

## Answer

1. **None of the two-letter commands is built.** The firmware doesn't read the `SERIAL USB` port at all. Its only serial output is a one-way debug log on the `PC` port.
2. **The work behind most of them does exist,** driven from a PC by `mldsa-ca.py`. The box holds the keys, takes PINs and signs. The PC builds the certificates.
3. **That PC route has now run from start to finish,** on two emulated "Large" boxes, on 31 December 2026. [What ran](#the-end-to-end-run). **Nothing has run on a real box.**
4. **Yes, commands are missing.** The draft has 15. Two should go, and 12 are needed before the box can do CA work by itself. [The list](#commands-to-add)

"By itself" still means a laptop or terminal on the serial port, because the box's own keys type only `0` to `F`. The laptop would only show text and store files.

## Coverage of the draft list

The last column is about the job, done through the PC tool. No two-letter command has ever run.

| Command | Step | What exists today | Job run in the emulator? |
| --- | --- | --- | --- |
| `HE` | Help | Nothing | No |
| `ST` | Power-up and self-check | Self-tests, storage health, secure chip state and serial number are all in the firmware. `mldsa-ca.py status` and `health` show them | Yes, separately |
| `LI` | Log in | Built, with the PIN typed on the box | **Yes, in the full run** |
| `LO` | Log out | No command. A login ends on unplugging, or when a program selects the HSM again | No |
| `LK` | List keys | In the firmware. OpenSC and our PKCS#11 driver use it, `mldsa-ca.py` doesn't. The list itself has numbers only. Our driver keeps the names in small files on the box | Yes, separately |
| `GK` | Make a key | Built | **Yes, in the full run** |
| `MR` | Make a certificate request | The box signs. **The PC builds the request** | **Yes, in the full run** |
| `SR` | Sign a sub CA's request | The box signs. **The PC checks the request and builds the certificate** | **Yes, in the full run** |
| `IC` / `XC` | Import and export a certificate | Certificates are files on the PC. **The box can't hold an ML-DSA one:** a stored file is limited to 1,024 bytes, and an ML-DSA-87 CA certificate is about 7,500 | No |
| `PC` | Print a certificate | Nothing, and rev C has no port for a printer | No |
| `LG` | Show the log | **Nothing. The box keeps no record of what it did** | No |
| `BK` | Back up with shares | Built: a 2-of-3 split, then one encrypted file for each key. The shares go to the PC, encrypted for their holders | **Yes, in the full run** |
| `RS` | Restore with shares | Built, the same way | **Yes, in the full run** |
| `WZ` | Wipe | Replaced on rev C by DIP switch 5 and a 10 second hold. It doesn't wipe the W72 yet | **Yes, with the switch, in the full run** |

**Other routes**

- **PKCS#11** with OpenSSL or OpenBao has run a small CA in the emulator, including RSA and P-384 keys through OpenSC. `mldsa-ca.py` makes only post-quantum keys.
- **PIV and OpenPGP** are for logins, mail and signing. Neither makes or issues certificates, so they fill none of these gaps.

## The end-to-end run

Earlier tests covered these steps in separate pieces: issuing and revoking on version 3's firmware, and PIN entry, one root certificate, backups and the wipe on version 5's or "Large"'s. **I found no earlier run that joined them.** [`large-end-to-end.py`](large-end-to-end.py) does, in about 50 seconds. All of it passed:

1. Set up two boxes, typing the PINs on their emulated keys.
2. Split the first box's backup key 2-of-3, make an ML-DSA-87 root, and back it up.
3. Make an issuing CA key and request on the second box. Sign it with the first.
4. Issue a server certificate, then revoke it.
5. Wipe the first box with the switch. Every memory read back blank and the key was gone.
6. Restore from two shares and the backup file, and sign again. The new certificate verifies under the original root.
7. Search everything that crossed the link. No PIN was in it.

**Not shown by this run:** USB, the SE052F, the W72, the real clock, flash and noise source, or RSA and P-384 keys. Every press of `APPROVE` was simulated.

## Commands to add

All proposed. Names can change.

### Needed for CA work on the box alone

| Command | Does | Why the draft isn't enough | Behind it today |
| --- | --- | --- | --- |
| `SU` | Set up a new or wiped box: both PINs | `LI` needs PINs that nothing sets | Built |
| `CP` | Change a PIN | Missing | Built |
| `NP` | New user PIN after a blocked or forgotten one | Missing. Needs the security officer | Built |
| `CK` | Show and set the clock | **Every certificate needs dates.** With a wrong clock they are all wrong | Not built (F11) |
| `RC` | Make a root certificate | `MR` makes a request and `SR` signs a sub CA. **Nothing makes the root that signs them** | PC builds it |
| `VW` | View a request or certificate: names, dates, fingerprint | You must see what you approve | Not built |
| `IS` | Issue a server or user certificate | `SR` is for sub CAs only | PC builds it |
| `RV` | Mark a certificate as revoked | Missing | PC builds it |
| `RL` | Sign and export the revocation list | Missing. It has to be renewed even when nothing changes | PC builds it |
| `SP` | Split the backup key into shares, once per box | `BK` mixes this with backing up each key | Built |
| `IK` | Import one encrypted key after `RS` | `RS` brings back only the backup key, not the CA keys | Built |
| `DK` | Delete one key | The draft can only wipe everything | Built. PKCS#11 programs use it |

### Useful, can wait

| Command | Does |
| --- | --- |
| `KP` | Turn the `APPROVE` press on or off for one key |
| `DC` | Delete a stored certificate |
| `FU` | Load signed firmware |

### Take out

- **`WZ`:** the switch does it, and a wipe that can't be typed is safer.
- **`PC`:** rev C's serial port is a USB device, like a printer, so the two can't be joined directly. `XC` sends the same text to the laptop, which can print it.

That leaves 13 of the draft's commands, plus 12, so **25 in all**, and 28 with the three that can wait.

## Unclear in the draft, with my suggestion

| Question | Suggestion |
| --- | --- |
| Which PIN does `LI` ask for? Splitting, restoring and `NP` need the security officer's | `LI` asks which role, user or officer. The commands table should name the role for each |
| What does `BK` do? | `SP` splits once. `BK` then exports one key, encrypted. `RS` takes shares, `IK` takes the key back |
| Where do shares go? The review says only the box's screen. The firmware sends them to the PC, encrypted for each holder | Offer both. A plain share is 56 bytes, so 112 characters, or two screens, and the `0` to `F` keys can type it back. The approved-only firmware refuses plain shares, so it would need the encrypted kind |
| May a backup file cross the serial port? The review says no keys do | Yes, if encrypted. It is useless without two shares. For an ML-DSA key it is only 90 bytes |
| Which chip does `GK` use? | It asks: main chip, SE052F or W72, and says when a key will have no backup. Only the main chip works today |
| Is `ST` allowed without a PIN? | Yes. It should also show the serial number, the clock and the firmware version |
| What does `LG` keep? | Time, port, command, key number, result and certificate fingerprint. Never a PIN or a share |

## What has to be built first

1. **Reading the serial port,** with `HE`, `ST`, `LK`, `CK`, `LI`, `LO` and `SU`. Nothing here signs anything, so it is the safe place to start.
2. **Building certificates on the box:** `RC`, `MR`, `SR`, `VW` and `XC`. This is the largest piece. The screen can then show the names being signed, which it can't today.
3. **Room for certificates and the log** on the 64 MB flash (F8): `IC` and `LG`.
4. **Backups over serial:** `SP`, `BK`, `RS`, `IK`, `DK`, and the PIN commands.
5. **Issuing and revoking:** `IS`, `RV` and `RL`. The box then has to remember what it issued.

**Program space needs watching.** 284 KB is free today, but only about 100 KB once threshold signing is in. I haven't measured how much the certificate code needs.

Until this is built, `mldsa-ca.py` on an offline laptop does every CA step above except the log.
