# Sealed pages: prototype

This is the code behind the [design](../sealed-pages.md). It runs one signer of the [threshold prototype](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-up144y/threshold-mldsa) with its large memory blocks sealed, on a PC. **Experimental, for throwaway keys only.**

```sh
./run.sh
```

It needs Linux on x86-64 and Rust. The last part also needs `qemu-system-arm` and `rustup target add thumbv7em-none-eabihf`, and is skipped without QEMU. A first run takes about two minutes. The last full output is in [results.txt](results.txt).

| Path | What it is |
| --- | --- |
| `vault/` | The sealing code, for chip and PC, with 10 tests. `Vault` seals and opens pages. `Window` keeps some of them open inside the chip |
| `harness/` | Runs the real signer over a vault. The PC's memory unit catches each touch of a closed page, which the family 6 chip can't do |
| `m7/` | The vault on an emulated Cortex-M7, with pages asked for by the code, as on the chip |
| `signer.patch` | Lets the signer make its random blocks one at a time. Answers don't change |
| `run.sh` | Fetches the threshold prototype from its branch, builds, tests, attacks |

`run.sh` takes other sizes, such as `./run.sh "131 5 5 0"`: suite (131 for ML-DSA-87, 129 for ML-DSA-65), signers needed, signers in all, and attempts (0 for the usual number).
