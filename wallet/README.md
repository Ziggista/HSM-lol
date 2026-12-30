# pico2hsm-wallet

Reads a Bitcoin PSBT and decides whether this device may sign it, as one signer of a P2WSH multisig wallet (2-of-2 up to 5-of-5). **Test networks only. Not part of any firmware build yet, and not independently reviewed.**

The crate never sees a private key. It returns what to show on the screen and, once the user has approved that, the hashes to sign. `src/lib.rs` lists the steps.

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
