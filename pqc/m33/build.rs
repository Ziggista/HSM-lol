use std::{env, fs, path::PathBuf};

/// The ACVP vectors as `kind, tcId (LE), expected, n x (len (LE), bytes)`,
/// which src/bin/acvp.rs walks without an allocator.
fn vectors() -> Vec<u8> {
    let path = "../tests/vectors/acvp_mldsa65.json";
    println!("cargo:rerun-if-changed={path}");
    let v: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for (kind, set, fields) in [
        (0u8, "keyGen", &["seed", "pk"][..]),
        (
            1,
            "sigGen",
            &["seed", "message", "context", "mu", "rnd", "signature"],
        ),
        (
            2,
            "sigVer",
            &["pk", "message", "context", "mu", "signature"],
        ),
    ] {
        for t in v[set].as_array().unwrap() {
            out.push(kind);
            out.extend((t["tcId"].as_u64().unwrap() as u32).to_le_bytes());
            out.push(t["testPassed"].as_bool().unwrap_or(true) as u8);
            for f in fields {
                let hex = t[*f].as_str().unwrap_or("");
                out.extend((hex.len() as u32 / 2).to_le_bytes());
                out.extend(
                    (0..hex.len() / 2)
                        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()),
                );
            }
        }
    }
    out
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    // QEMU mps2-an505 (Cortex-M33), secure aliases.
    fs::write(out.join("memory.x"),
        "MEMORY { FLASH : ORIGIN = 0x10000000, LENGTH = 4M\n RAM : ORIGIN = 0x38000000, LENGTH = 512K }\n").unwrap();
    fs::write(out.join("vectors.bin"), vectors()).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
}
