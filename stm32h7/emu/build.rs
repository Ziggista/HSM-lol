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
        format!("static KEYS: [[u8; 48]; 1] = [{k:?}];\n"),
    )
    .unwrap();
    // QEMU's mps2-an500.  The firmware runs where the loader has copied it,
    // after 1024 bytes of header, and has as much fast memory as on the
    // board (../app/build.rs): a stack of 160 KB with nothing below it, and
    // the variables above.
    fs::write(
        out.join("memory.x"),
        "MEMORY {\n  FLASH : ORIGIN = 0x60000400, LENGTH = 1023K\n  RAM : ORIGIN = 0x20028000, LENGTH = 296K\n}\n_stack_start = 0x20028000;\n_stack_end = 0x20000000;\nINCLUDE inside.x\n",
    )
    .unwrap();
    // `../inside.py` cuts the linked program into pieces.  It needs to know
    // what the linker put where, and gives these names their values.
    let names = [
        "layout",
        "functions",
        "base",
        "work",
        "work_len",
        "vectors",
        "fault",
    ];
    let names = names.map(|n| format!("PROVIDE(__inside_{n} = 0);\n"));
    let keep = "EXTERN(inside_start inside_isr inside_fault inside_enter inside_leave);\n";
    fs::write(out.join("inside.x"), names.concat() + keep).unwrap();
    println!(
        "cargo:rustc-link-arg=-Map={}",
        out.join("inside.map").display()
    );
    println!(
        "cargo:rustc-link-arg=--reproduce={}",
        out.join("inside.tar").display()
    );
    println!("cargo:rustc-link-arg=--emit-relocs");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=-Tdefmt.x");
    println!("cargo:rustc-link-arg=--nmagic");
}
