use std::{env, fs, path::PathBuf};

fn main() {
    // The image starts at page 10 (u5boot::map) with 1024 bytes of header;
    // all of SRAM1, 2, 3 and 5, which lie next to each other.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x0C014400, LENGTH = 823K\n  RAM : ORIGIN = 0x30000000, LENGTH = 2496K\n}\n",
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=-Tdefmt.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
