use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../test-boot-key.hex");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let k = fs::read_to_string("../test-boot-key.hex").unwrap();
    let k: Vec<u8> = (0..112)
        .map(|i| u8::from_str_radix(&k[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    fs::write(
        out.join("keys.rs"),
        format!("const KEYS: [[u8; 112]; 1] = [{k:?}];\n"),
    )
    .unwrap();
    // QEMU's mps2-an505.  As much RAM as the STM32U5A5 has.
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x10000000, LENGTH = 4M\n  RAM : ORIGIN = 0x38000000, LENGTH = 2496K\n}\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=-Tdefmt.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
