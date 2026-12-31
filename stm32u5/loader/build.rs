//! Memory map, and the public keys images may be signed with:
//! `HSM_BOOT_KEYS`, one to four keys from `image.py public`, separated by commas
//! (hex: P-256 key x || y, then SHA-384 of an ML-DSA-87 key); by default the public test key in stm32u5/test-boot-key.hex.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=HSM_BOOT_KEYS");
    println!("cargo:rerun-if-changed=../test-boot-key.hex");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let (keys, test) = match env::var("HSM_BOOT_KEYS") {
        Ok(k) => (k, false),
        Err(_) => (fs::read_to_string("../test-boot-key.hex").unwrap(), true),
    };
    let keys: Vec<Vec<u8>> = keys
        .trim()
        .split(',')
        .map(|k| {
            assert_eq!(k.len(), 224, "a key is 112 bytes in hex");
            (0..112)
                .map(|i| u8::from_str_radix(&k[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        })
        .collect();
    assert!((1..=4).contains(&keys.len()));
    fs::write(
        out.join("keys.rs"),
        format!(
            "pub const KEYS: [[u8; 112]; {}] = {keys:?};\npub const TEST_KEY: bool = {test};\n",
            keys.len()
        ),
    )
    .unwrap();
    // The first 64 KiB of flash; the first of the four RAM blocks.
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x0C000000, LENGTH = 64K\n  RAM : ORIGIN = 0x30000000, LENGTH = 256K\n}\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
