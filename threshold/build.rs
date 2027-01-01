//! Says whether the target has the four-byte instructions of ARMv7E-M.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(dsp)");
    if std::env::var("TARGET")
        .unwrap_or_default()
        .starts_with("thumbv7em-")
    {
        println!("cargo:rustc-cfg=dsp");
    }
}
