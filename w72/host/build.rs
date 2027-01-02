fn main() {
    for dir in ["../src", "../vendor", "c"] {
        println!("cargo:rerun-if-changed={dir}");
    }
    cc::Build::new()
        .files([
            "../src/bench.c",
            "../src/device.c",
            "../src/enclave.c",
            "c/shim.c",
        ])
        .includes(["c", "../src", "../vendor/sss"])
        .define("MCXW727A_cm33_core0_SERIES", None)
        .define("SSS_CONFIG_FILE", "\"fsl_sss_config_elemu.h\"")
        .define("SSCP_CONFIG_FILE", "\"fsl_sscp_config_elemu.h\"")
        .define("CONFIG_MCUX_SECURE_SUBSYSTEM_SESSION_ID", "1u")
        .std("c11")
        .extra_warnings(true)
        .warnings_into_errors(true)
        .compile("w72");
}
