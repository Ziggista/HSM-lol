# pico2hsm-wallet

Reads a Bitcoin PSBT and decides whether this device may sign it, as one signer of a P2WSH multisig wallet (2-of-2 up to 5-of-5). **Test networks only, never tried on a real board, and not independently reviewed.**

The crate never sees a private key. It returns what to show on the screen and, once the user has approved that, the hashes to sign. `src/lib.rs` lists the steps, and `src/session.rs` takes them one message at a time.

The firmware uses it in builds with the `wallet` feature, which need the version 4 board with its screen and can't be combined with `approved-mode`. The commands are listed in `firmware/src/protocol/sc_hsm/commands/wallet.rs`. Wallet boards should hold no CA keys.

Limits: 32 inputs, 16 outputs, 64 records in one PSBT map. Refused on purpose: taproot and P2SH wallets, signature types other than SIGHASH_ALL, relative time locks, outputs without an address (`OP_RETURN` too), and PSBT version 2.

## Tests

`check/` is a separate crate, so that rust-bitcoin stays out of the firmware's dependencies.

```sh
cd wallet/check
cargo test --target x86_64-unknown-linux-gnu
```

- Signed transactions pass Bitcoin Core's script checker.
- Each attack in `src/attacks.rs` is refused or shown.
- The examples in BIP 174 are read or refused as it says.
- 240,000 damaged PSBTs cause no panic. For each one still accepted, addresses, amounts, fee and hashes match rust-bitcoin's.
- The firmware's own command code, with a stand-in for the screen, buttons and flash, signs 2-of-3 and 3-of-5 and refuses the attacks in `src/device.rs`. A backup's 24 words give the same account key in rust-bitcoin.

### Whole boards in an emulator

These run the real firmware image: both cores, USB, storage, the screen's pins and both buttons. They are skipped unless asked for.

1. Take [rp2350sim](https://github.com/akhenakh/rp2350sim) at commit `1587281`, apply `mldsa-firmware/emulator/rp2350sim-smartcard.patch` and then `bitcoin-multisig/emulator/rp2350sim-screen.patch` (both in `pki-lab` on the `main` branch), and build `./cmd/hsmsim`.
2. Build and lay out a test image, from the top folder:

```sh
cargo build --release -p pico2hsm-firmware --bin pico2hsm --target thumbv8m.main-none-eabihf \
    --no-default-features --features rp2354a_raid,mldsa,insecure-dev-keystore,wallet
ELF=target/thumbv8m.main-none-eabihf/release/pico2hsm
python3 tools/sign-firmware.py $ELF && python3 tools/sign-firmware.py $ELF --flat wallet.bin
python3 mkflash.py boards/pt_2m.json wallet.bin board.flash 2097152   # from mldsa-firmware/emulator
```

3. Run the tests. `OUT` gets a picture of every page.

```sh
cd wallet/check
HSMSIM=/path/hsmsim FLASH=/path/board.flash OUT=/path/out \
    cargo test --target x86_64-unknown-linux-gnu emulated -- --ignored --nocapture --test-threads 1
```
