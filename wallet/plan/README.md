# Bitcoin multisig signing with PSBT: shelved

**Ziggista shelved this on 30 December 2026.** No further work is planned, and it goes into no firmware release. All the code and a copy of this page are on the branch [claude/project-thread-2lz14o](https://github.com/Ziggista/HSM-lol/tree/claude/project-thread-2lz14o/wallet).

**Where it stands:** emulated boards signed 2-of-3 and 3-of-5 payments that confirmed on a private Bitcoin test network. No real board, real screen, public network or the Sparrow program itself has been tried. Nobody independent has reviewed it, so no real coins.

## Summary

- **Each board is one signer** in a Bitcoin multisig wallet. 2-of-3 is the target, up to 3-of-5. Ziggista chose PSBT; the numbers are a recommendation they haven't confirmed.
- **It needs a screen.** Without one, a hacked PC can swap the transaction, and pressing APPROVE proves nothing. The version 4 design now has one as an optional part, on the same board size. Ziggista hasn't approved it, and nothing is built or ordered.
- **It works from the PC too.** A small tool passes PSBT files between Bitcoin Core and the boards.
- **CA keys stay the main job.** The wallet is a separate firmware build. Use separate boards for CA keys and wallet keys.

## Why a screen

A PSBT comes from the PC, and the PC is the thing we don't trust. The board must work out for itself where the money goes and show it.

**A 1.14 inch colour screen and a second button, as an optional fit on version 4.** The [board's README](https://github.com/Ziggista/HSM-lol/blob/main/pki-lab/hsm-board-v4/README.md) has the final pin map and fitting steps.

| | |
| --- | --- |
| Part | [EastRising ER-TFT1.14-2](https://www.buydisplay.com/1-14-inch-color-135x240-ips-tft-lcd-display-panel-st7789-connector-type-fpc), 240 × 135, ST7789 controller, plug-in ribbon |
| Adds, for 5 / 20 / 50 boards | About A$45 / 135 / 310 at JLCPCB, A$40 / 150 / 325 at PCBWay, panels included. The panels' shipping is extra |
| Size | 31 × 17.6 × 1.6 mm |
| Why this one | pico2hsm already has a driver and layout for this controller and size, for another board. A 62-character address fits on three lines of 24 |
| Place on the board | Flat over the lower left, 5.8 to 36.8 mm from the left edge. It covers the holes 3.3, VIN and 19 to 23, so do the power-up checks before fitting it |

Pins:

| GPIO | Use |
| --- | --- |
| 8, 9, 10, 11 | Screen data/command, chip select, clock, data. Driven by the chip's PIO block, because SPI1 is already shared by storage copy A and the W72 |
| 2 | Backlight, through a transistor. Low is on. 15 mA typical, 20 mA at most |
| 3 | Screen reset, active low |
| 19 | Second button, NEXT, to ground |
| 0, 1 | Unchanged: bench log, and free |

Other choices I looked at:

| Option | Verdict |
| --- | --- |
| 0.91 inch OLED, 128 × 32 | Two pins only, but a full address leaves one line for everything else |
| 0.96 inch OLED, 128 × 64 | Works. Needs a new driver, and its text is smaller |
| No screen, check on the PC | No. It's the PC we're guarding against |
| No screen, only ever pay addresses approved earlier | Not enough. You can't check an address when you approve it either |

## What the board checks before signing

If any check fails, it refuses and signs nothing.

1. **It knows this wallet.** The wallet (M, N and every signer's public key) was registered on this board earlier, and this board's own key is in it.
2. **Every coin being spent belongs to that wallet.** The board rebuilds each address from the registered keys.
3. **The amounts are real.** The PSBT must include each earlier transaction in full, and its hash must match. [BIP 174](https://github.com/bitcoin/bips/blob/master/bip-0174.mediawiki) describes how false amounts can otherwise trick a signer into paying a huge fee.
4. **Change really comes back.** An output counts as change only if the board can rebuild its address from the registered keys. Anything else is shown as a payment.
5. **The signature covers everything.** Only the standard "sign all" type is allowed.
6. **It understands every output.** An unknown output type is refused.

Then it shows each payment's full address and amount, the fee, the total leaving the wallet, and any lock time. NEXT moves through the pages. On the last page, APPROVE signs the whole transaction and NEXT refuses it. APPROVE does nothing on the pages before. Each page waits 60 seconds.

A press counts only after the page has been drawn, and only if the button was up before.

### Registering a wallet

This step matters as much as signing. [Attacks on other hardware wallets](https://blog.bitbox.swiss/en/how-nearly-all-personal-hardware-wallet-multisig-setups-are-insecure/) worked by swapping in the attacker's key while the wallet was being set up.

- Each board confirms its own key is in the set, then shows the wallet's size and a 32-character check code made from all the keys.
- **If all N boards show the same code, no outside key can be in the wallet**, because each of the N places is taken by a board that recognised itself.
- If a signer isn't one of our boards, compare full public keys on the screens instead.
- The board can show its own public key and any receiving address on request.

## What runs where

| Board | PC |
| --- | --- |
| Makes and keeps the wallet key | Watches the blockchain and balances |
| Checks and shows the transaction | Builds the PSBT |
| Signs after PIN and APPROVE | Passes the PSBT between signers, combines and sends it |

The PC tool, `tools/python/psbt-tool.py` on the branch, moves a PSBT file to the board and back.

| Wallet software | How it would work | Status |
| --- | --- | --- |
| [Sparrow](https://sparrowwallet.com/) | Paste the descriptor the tool prints, save the PSBT, sign it with the tool, load it back | Its library reads our descriptor and our signatures, and we read its files. The program itself: not tried |
| [Bitcoin Core](https://github.com/bitcoin/bitcoin/blob/master/doc/multisig-tutorial.md) | Import the descriptor the tool prints, make the PSBT there, sign it with the tool | **Works**, version 32.2 on regtest |
| Bitcoin Core's plug-in for hardware signers | Its [description](https://github.com/bitcoin/bitcoin/blob/master/doc/external-signer.md) covers single-key wallets | Not for multisig |

Check 3 needs the earlier transactions. From its source, Sparrow includes them for a watch-only signer. If a PSBT lacks them, the tool can get them from your own node, which is safe because the board checks their hashes.

## What the firmware had before this work

Checked in the source at commit `85c3283`.

| Piece | Status |
| --- | --- |
| secp256k1 signing | **Works.** Bitcoin also needs signatures in "low S" form; all 190 were |
| BIP32 key derivation | **The maths works** and matches the rust-bitcoin library |
| The existing derivation command (`60`) | **Can't be used.** It hands the derived private key to the PC. It also needs a kind of key that no command can create |
| Making, storing and backing up a wallet key | Written in [step 2](#step-2-what-was-built) |
| Reading PSBTs, addresses, wallet registration | Written in [step 1](#step-1-what-was-built) |
| Schnorr signatures | Missing, and not needed. This plan uses P2WSH multisig (BIP 48 path `m/48'/1'/0'/2'`, sorted keys), which uses ECDSA |
| Screen | A driver existed for two other boards. By rule it showed only fixed text; the wallet pages are the one exception |

**Rules for wallet keys, all in place:**

- They sign only checked PSBTs. Every other command that uses a key refuses them. Otherwise a hacked PC could skip the screen.
- They can't be read out through derivation, and the need for a button press can't be turned off.

**Room:**

| | Measured | Meaning |
| --- | --- | --- |
| PSBT, 1 input | 0.9 KB for 2-of-3, 1.3 KB for 3-of-5 | Fits one 4 KB message |
| PSBT, 20 inputs | 11 KB for 2-of-3, 15 KB for 3-of-5 | Must be sent in pieces |
| Memory | 300 KB of 520 KB is in fixed use with the wallet, 258 KB without | Fits, with the 32 KB PSBT buffer |
| Working memory (stack) | At most 63 KB of 96 KB, in the emulator | Fits |
| Program | 693 KB of an 856 KB slot, 618 KB without the wallet | Fits |

The test PSBTs had small earlier transactions. Real ones can be far larger, so the board should hash those as they arrive and not store them.

## Backup

Two things need backing up, and the second is easy to forget.

1. **The wallet key.** The board makes it from 32 random bytes in the standard BIP 39 form, and it uses the existing encrypted backup and 2-of-3 shares. BIP 39 means that if our boards ever become unusable, the 24 words can be recovered offline from the backup and typed into another make of wallet.
2. **The wallet description**, with every signer's public key. It can't spend anything, but it shows all your balances. **Without it, losing one board of a 2-of-3 wallet can lock the coins for good,** because the lost board's public key is needed too. Keep a copy with every board and every backup.

Keep the signers apart:

- Each board gets its own backup key and shares. If two boards' backups can be opened from one place, 2-of-3 protects nothing.
- If a board is lost or stolen, move the coins to a new wallet soon.
- Three boards with the same firmware share the same bugs. For real money, make at least one signer a different brand.

## Keeping it out of the approved-only build

- The build option `wallet` holds all of it. The build stops with an error if `wallet` and `approved-mode` are both on.
- The approved-only release already leaves out secp256k1 and BIP32, and stays as it is.
- Wallet boards get a separate image with its own name. A CA board never runs the code that reads PSBTs.

## Steps

| Step | Contents | Done when |
| --- | --- | --- |
| 0. Can it work? | Firmware crypto against Bitcoin Core's script checker | **Done**, below |
| 1. PSBT code | Reader, checks, addresses, wallet registration, as a separate library | **Done on a PC**, below |
| 2. Firmware | Commands, wallet keys, backup, screen pages, `wallet` build | **Done in the emulator and on a PC**, below |
| 3. Test network | PC tool with Bitcoin Core on regtest, then Sparrow | **Done on regtest** with emulated boards, below. The Sparrow program not tried |
| 4. Real boards (shelved) | Version 4 with the screen, on a public test network | Two real boards sign a payment, and a lost board is recovered |
| 5. Real coins | Not planned | Needs an independent review first |

Steps 1 to 3 need no hardware. Test builds refuse mainnet keys and paths.

## Step 0: what was tested

[feasibility/](feasibility/) signs test transactions with the firmware's unchanged code, for 2-of-3 and 3-of-5 with 1 to 20 inputs. The results are in [results.txt](feasibility/results.txt).

- All 10 finished transactions were accepted by Bitcoin Core's script checker (the `bitcoinconsensus` library).
- The two controls failed as they should: one signature too few, and an address changed after signing.
- **Not covered:** a running Bitcoin node, Sparrow, the PSBT checks above, the emulator or a real board.

To repeat it, put a checkout of the `firmware` branch at `../pico2hsm` and run `cargo run --release`.

## Step 1: what was built

The library is the `wallet` folder on the branch [claude/project-thread-2lz14o](https://github.com/Ziggista/HSM-lol/tree/claude/project-thread-2lz14o/wallet). It does every check listed above and never sees a private key.

| Test, on a PC | Result |
| --- | --- |
| Signed 2-of-2 to 5-of-5 transactions, up to 32 inputs | Accepted by Bitcoin Core's script checker |
| Attacks: swapped keys, false change, false amounts, other people's coins, odd signature types | All refused, or shown as a payment |
| The 30 valid and invalid examples in BIP 174 | All read or refused as it says |
| 240,000 damaged PSBTs | No crash. Where one was still accepted, addresses, amounts, fee and hashes matched rust-bitcoin's |

The tests found one bug, now fixed: a public key form that Bitcoin doesn't allow was accepted when registering a wallet.

- **Limits:** 32 inputs and 16 outputs.
- **Refused for now:** taproot, older wallet types, and `OP_RETURN` outputs.
- **Change far ahead:** change to an address more than 1,000 places past the coins being spent is shown and not hidden, because wallet software might never find it.

## Step 2: what was built

It is on the same branch, as the firmware option `wallet`. It isn't in any release.

| Test | Where | Result |
| --- | --- | --- |
| Three boards sign 2-of-3 | Emulator, full firmware | Accepted by Bitcoin Core's script checker |
| Five boards, three of them sign 3-of-5 with 32 inputs | Emulator, full firmware | Accepted by Bitcoin Core's script checker |
| Pages on the screen | Emulator, read from the screen's pins | Every page was shown. The six kinds I looked at were readable |
| NEXT on the last page, APPROVE on an early page | Emulator | Refused; ignored |
| Swapped keys, false change, false amounts, missing earlier transaction, missing presses, no PIN | PC, the firmware's command code | Refused, or shown as a payment |
| Backup restored to another board | PC | Same wallet key |
| The backup's 24 words in other Bitcoin software | PC | Same account key |
| Every other command, tried with a wallet key | PC | Refused |
| The approved-only build | PC | Its tests still pass, without any wallet code |

- **One bug found by the emulator, now fixed:** the board hung while starting its screen. A real chip may not have hung, but the code no longer depends on it.
- **Time:** in the emulator, signing takes about 2 seconds for 2 inputs and 7 seconds for 32, button presses included. The emulator isn't exact, so a real board will differ.
- **Not covered in this step:** a real board, a real screen and any independent review. The attacks ran on the firmware's code on a PC, not in the emulator.
- **To check on the first real screen:** the picture may need turning by 180°, and may sit a pixel or two off. Both are constants in `firmware/src/board/v4_screen.rs`.

The PC keeps a 32-byte proof for each board after the wallet is registered. With it, the wallet opens again without repeating the pages. A proof works only for that wallet and that board.

Wallet boards take the version 4 parts with the screen, and hold no CA keys. To repeat the tests, see `wallet/README.md` on the branch. The changes to the emulator, its last results and [pictures of the pages](emulator/pages.png) are in [emulator/](emulator/).

## Step 3: what was built

`psbt-tool.py` makes a wallet key, puts the signers' keys together, registers the wallet on each board, shows a receiving address and signs a PSBT file. `psbt-tool.py --help` explains each step.

`regtest.py` tests it with Bitcoin Core 32.2, built from its official source, and emulated boards. It ran as 2-of-3 with three boards and as 3-of-5 with five:

| Test | Result |
| --- | --- |
| Every board's screen shows the same check code | Same picture on each |
| Receiving address on the board, in Bitcoin Core and from Sparrow's library | The same |
| Payment signed by one board after the other | Confirmed |
| Payment signed separately, then combined, with the earlier transactions fetched from the node | Confirmed |
| Payment whose PSBT Sparrow's library rewrote before each signature | Confirmed. The library accepted the signatures |
| NEXT on the last page | Not signed |
| A backup and 2 of 3 shares, turned into the 24 words | Same wallet key |

**Found on the way:** Bitcoin Core 32 writes PSBT version 2 unless told otherwise. The board reads only version 0, so the tool translates. The board still checks and shows everything itself.

## Picking it up again

1. Merge the `firmware` branch first. The branch here started from its commit `85c3283` and has merged it up to `674b413`. Later fixes, such as `8840425` and `cc15b8c`, are missing.
2. Decide on the screen and second button. They are an optional part of the version 4 design that Ziggista hasn't approved, and signing doesn't work without them.
3. Then step 4: two real boards on a public test network. On the first real screen, check the picture's direction and position (`firmware/src/board/v4_screen.rs`).
4. PC software must wait while somebody reads the pages, up to 60 seconds each.
