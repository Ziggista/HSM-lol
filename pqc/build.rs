fn main() {
    println!("cargo:rerun-if-changed=c");
    println!("cargo:rerun-if-changed=vendor");
    library("mldsa");
    if std::env::var_os("CARGO_FEATURE_MLKEM").is_some() {
        library("mlkem");
    }
}

fn library(name: &str) {
    cc::Build::new()
        .file(format!("c/{name}.c"))
        .include(format!("vendor/{name}-native/{name}"))
        .include("c")
        // Same optimisation in debug and release: debug stack use and speed
        // of -O0 C would not fit the device.
        .opt_level(2)
        .flag_if_supported("-ffunction-sections")
        .flag_if_supported("-Wno-unused-function")
        .compile(&format!("p2hsm_{name}"));
}
