//! NIST ACVP vectors.
//!
//! ML-DSA-65 and ML-DSA-87: key generation from a seed, signing from a seed
//! (pure and external µ, deterministic and hedged), verifying.  ML-KEM-768
//! and ML-KEM-1024: key generation, encapsulation, decapsulation (damaged
//! ciphertexts too), and the check of an encapsulation key.

use pico2hsm_pqc::{mldsa, mlkem};
use serde_json::Value;

fn tests<'a>(v: &'a Value, name: &str, count: usize) -> &'a Vec<Value> {
    let tests = v[name].as_array().unwrap();
    assert_eq!(tests.len(), count, "{name}");
    tests
}

fn hex(t: &Value, name: &str) -> Vec<u8> {
    let s = t[name].as_str().unwrap_or("");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn with_message<R>(t: &Value, f: impl FnOnce(mldsa::Message<'_>) -> R) -> R {
    if t["mu"].is_string() {
        f(mldsa::Message::ExternalMu(
            &hex(t, "mu").try_into().unwrap(),
        ))
    } else {
        let (msg, ctx) = (hex(t, "message"), hex(t, "context"));
        f(mldsa::Message::Pure {
            msg: &msg,
            ctx: &ctx,
        })
    }
}

fn mldsa(set: mldsa::Set, json: &str) {
    let v = serde_json::from_str(json).unwrap();
    for t in tests(&v, "keyGen", 25) {
        let mut pk = vec![0; set.pk_len()];
        mldsa::public_key(set, &hex(t, "seed").try_into().unwrap(), &mut pk).unwrap();
        assert_eq!(pk, hex(t, "pk"), "tcId {}", t["tcId"]);
    }
    for t in tests(&v, "sigGen", 120) {
        let rnd = if t["rnd"].is_string() {
            hex(t, "rnd")
        } else {
            vec![0; 32]
        };
        let mut sig = vec![0; set.sig_len()];
        let seed = hex(t, "seed").try_into().unwrap();
        with_message(t, |m| {
            mldsa::sign(set, &seed, m, &rnd.try_into().unwrap(), &mut sig)
        })
        .unwrap();
        assert_eq!(sig, hex(t, "signature"), "tcId {}", t["tcId"]);
    }
    for t in tests(&v, "sigVer", 30) {
        let (pk, sig) = (hex(t, "pk"), hex(t, "signature"));
        let ok = with_message(t, |m| mldsa::verify(set, &pk, m, &sig));
        assert_eq!(ok, t["testPassed"].as_bool().unwrap(), "tcId {}", t["tcId"]);
    }
}

#[test]
fn ml_dsa_65() {
    mldsa(
        mldsa::Set::MlDsa65,
        include_str!("vectors/acvp_mldsa65.json"),
    );
}

#[test]
fn ml_dsa_87() {
    mldsa(
        mldsa::Set::MlDsa87,
        include_str!("vectors/acvp_mldsa87.json"),
    );
}

fn mlkem(set: mlkem::Set, json: &str) {
    let v = serde_json::from_str(json).unwrap();
    let seed = |t: &Value| [hex(t, "d"), hex(t, "z")].concat().try_into().unwrap();
    for t in tests(&v, "keyGen", 25) {
        let mut ek = vec![0; set.ek_len()];
        mlkem::public_key(set, &seed(t), &mut ek).unwrap();
        assert_eq!(ek, hex(t, "ek"), "tcId {}", t["tcId"]);
    }
    for t in tests(&v, "encap", 25) {
        let mut ct = vec![0; set.ct_len()];
        let m = hex(t, "m").try_into().unwrap();
        let k = mlkem::encapsulate(set, &hex(t, "ek"), &m, &mut ct).unwrap();
        assert_eq!(ct, hex(t, "c"), "tcId {}", t["tcId"]);
        assert_eq!(k[..], hex(t, "k"), "tcId {}", t["tcId"]);
    }
    for t in tests(&v, "decap", 20) {
        let k = mlkem::decapsulate(set, &seed(t), &hex(t, "c")).unwrap();
        assert_eq!(k[..], hex(t, "k"), "tcId {}", t["tcId"]);
    }
    for t in tests(&v, "ekCheck", 10) {
        let ok = mlkem::check_public_key(set, &hex(t, "ek")).is_ok();
        assert_eq!(ok, t["testPassed"].as_bool().unwrap(), "tcId {}", t["tcId"]);
    }
}

#[test]
fn ml_kem_768() {
    mlkem(
        mlkem::Set::MlKem768,
        include_str!("vectors/acvp_mlkem768.json"),
    );
}

#[test]
fn ml_kem_1024() {
    mlkem(
        mlkem::Set::MlKem1024,
        include_str!("vectors/acvp_mlkem1024.json"),
    );
}
