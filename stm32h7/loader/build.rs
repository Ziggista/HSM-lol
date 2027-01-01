//! Memory map, and the public keys images may be signed with:
//! `HSM_BOOT_KEYS`, one to four keys from `image.py public`, separated by commas
//! (hex: SHA-384 of an ML-DSA-87 public key); by default the public test key
//! in stm32u5/test-boot-key.hex.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=HSM_BOOT_KEYS");
    println!("cargo:rerun-if-changed=../../stm32u5/test-boot-key.hex");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let (keys, test) = match env::var("HSM_BOOT_KEYS") {
        Ok(k) => (k, false),
        Err(_) => (
            fs::read_to_string("../../stm32u5/test-boot-key.hex").unwrap(),
            true,
        ),
    };
    let keys: Vec<Vec<u8>> = keys
        .trim()
        .split(',')
        .map(|k| {
            assert_eq!(k.len(), 96, "a key is 48 bytes in hex");
            (0..48)
                .map(|i| u8::from_str_radix(&k[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        })
        .collect();
    assert!((1..=4).contains(&keys.len()));
    fs::write(
        out.join("keys.rs"),
        format!(
            "pub const KEYS: [[u8; 48]; {}] = {keys:?};\npub const TEST_KEY: bool = {test};\n",
            keys.len()
        ),
    )
    .unwrap();
    // Six of the chip's eight sectors (u5boot::outside), less 48 bytes for
    // the checksum that `image.py loader` adds.  The stack grows
    // down to where memory ends, so that an overflow stops the chip: main
    // memory starts later with 192 KB of code memory.  What is used here is
    // there with and without (`hw_h7::locks::Options::memory`).
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x08000000, LENGTH = 48K - 48\n  RAM : ORIGIN = 0x24040000, LENGTH = 96K\n}\n_stack_start = 0x24040000;\n_stack_end = 0x24020000;\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
