use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../../stm32u5/test-boot-key.hex");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let k = fs::read_to_string("../../stm32u5/test-boot-key.hex").unwrap();
    let k: Vec<u8> = (0..48)
        .map(|i| u8::from_str_radix(&k[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    fs::write(
        out.join("keys.rs"),
        format!("const KEYS: [[u8; 48]; 1] = [{k:?}];\n"),
    )
    .unwrap();
    // QEMU's mps2-an500, with as much room as on the board.
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x00000000, LENGTH = 48K\n  RAM : ORIGIN = 0x20000000, LENGTH = 128K\n}\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
