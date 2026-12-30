fn main() {
    println!("cargo:rerun-if-changed=c");
    println!("cargo:rerun-if-changed=vendor");
    let mut b = cc::Build::new();
    b.file("vendor/mldsa-native/mldsa/mldsa_native.c")
        .include("vendor/mldsa-native/mldsa")
        .include("c")
        .define("MLD_CONFIG_FILE", "\"mldsa_config.h\"")
        // Same optimisation in debug and release: debug stack use and speed
        // of -O0 C would not fit the device.
        .opt_level(2)
        .flag_if_supported("-ffunction-sections")
        .flag_if_supported("-Wno-unused-function");
    b.compile("p2hsm_mldsa65");
}
