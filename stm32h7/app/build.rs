//! Memory map, and the public keys images may be signed with:
//! `HSM_BOOT_KEYS`, one to four keys from `image.py public`, separated by commas
//! (hex: SHA-384 of an ML-DSA-87 public key); by default the public test key
//! in stm32u5/test-boot-key.hex.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=HSM_BOOT_KEYS");
    println!("cargo:rerun-if-changed=../../stm32u5/test-boot-key.hex");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let keys = match env::var("HSM_BOOT_KEYS") {
        Ok(k) => k,
        Err(_) => fs::read_to_string("../../stm32u5/test-boot-key.hex").unwrap(),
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
        format!("pub const KEYS: [[u8; 48]; {}] = {keys:?};\n", keys.len()),
    )
    .unwrap();
    // The loader puts the image, with 1024 bytes of header in front, at the
    // start of the working memory.  Inside the chip: the stack at the bottom
    // of main memory, where an overflow runs into nothing and stops the
    // chip, then the variables.  Needs no option byte changed: 456 KB is how
    // the chip comes.
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x90000400, LENGTH = 1023K\n  RAM : ORIGIN = 0x24028000, LENGTH = 296K\n}\n_stack_start = 0x24028000;\n_stack_end = 0x24000000;\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=-Tdefmt.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
