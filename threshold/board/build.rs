//! Puts the emulated board's memory map where the linker looks.
fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    // QEMU's mps2-an500, which has more memory than the real chip.
    let map = "MEMORY { FLASH : ORIGIN = 0, LENGTH = 4M\n RAM : ORIGIN = 0x20000000, LENGTH = 4M }\n";
    std::fs::write(format!("{out}/memory.x"), map).unwrap();
    println!("cargo:rustc-link-search={out}");
    println!("cargo:rerun-if-changed=build.rs");
}
