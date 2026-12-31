use std::{env, fs, path::PathBuf};

/// The ACVP vectors as `set, kind, tcId (LE), expected, n x (len (LE),
/// bytes)`, which src/bin/acvp.rs walks without an allocator.
fn vectors() -> Vec<u8> {
    let mldsa = [
        ("keyGen", &["seed", "pk"][..]),
        (
            "sigGen",
            &["seed", "message", "context", "mu", "rnd", "signature"],
        ),
        ("sigVer", &["pk", "message", "context", "mu", "signature"]),
    ];
    let mlkem = [
        ("keyGen", &["d", "z", "ek"][..]),
        ("encap", &["ek", "m", "c", "k"]),
        ("decap", &["d", "z", "c", "k"]),
        ("ekCheck", &["ek"]),
    ];
    let mut out = Vec::new();
    for (set, name, kinds) in [
        (0u8, "mldsa65", &mldsa[..]),
        (1, "mldsa87", &mldsa),
        (2, "mlkem768", &mlkem),
        (3, "mlkem1024", &mlkem),
    ] {
        let path = format!("../tests/vectors/acvp_{name}.json");
        println!("cargo:rerun-if-changed={path}");
        let v: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for (kind, (list, fields)) in kinds.iter().enumerate() {
            for t in v[*list].as_array().unwrap() {
                out.extend([set, kind as u8]);
                out.extend((t["tcId"].as_u64().unwrap() as u32).to_le_bytes());
                out.push(t["testPassed"].as_bool().unwrap_or(true) as u8);
                for f in *fields {
                    let hex = t[*f].as_str().unwrap_or("");
                    out.extend((hex.len() as u32 / 2).to_le_bytes());
                    out.extend(
                        (0..hex.len() / 2)
                            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()),
                    );
                }
            }
        }
    }
    out
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    // QEMU mps2-an505 (Cortex-M33), secure aliases.
    fs::write(out.join("memory.x"),
        "MEMORY { FLASH : ORIGIN = 0x10000000, LENGTH = 8M\n RAM : ORIGIN = 0x38000000, LENGTH = 512K }\n").unwrap();
    fs::write(out.join("vectors.bin"), vectors()).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
}
