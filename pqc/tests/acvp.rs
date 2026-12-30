//! NIST ACVP vectors for ML-DSA-65: key generation from a seed, signing
//! from a seed (pure and external µ, deterministic and hedged), verifying.

use pico2hsm_pqc::mldsa::{public_key, sign, verify, Message, PK_LEN, SIG_LEN};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/acvp_mldsa65.json")).unwrap()
}

fn hex(t: &Value, name: &str) -> Vec<u8> {
    let s = t[name].as_str().unwrap_or("");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn with_message<R>(t: &Value, f: impl FnOnce(Message<'_>) -> R) -> R {
    if t["mu"].is_string() {
        f(Message::ExternalMu(&hex(t, "mu").try_into().unwrap()))
    } else {
        let (msg, ctx) = (hex(t, "message"), hex(t, "context"));
        f(Message::Pure {
            msg: &msg,
            ctx: &ctx,
        })
    }
}

#[test]
fn key_generation() {
    let v = vectors();
    let tests = v["keyGen"].as_array().unwrap();
    assert_eq!(tests.len(), 25);
    for t in tests {
        let mut pk = [0; PK_LEN];
        public_key(&hex(t, "seed").try_into().unwrap(), &mut pk).unwrap();
        assert_eq!(pk[..], hex(t, "pk"), "tcId {}", t["tcId"]);
    }
}

#[test]
fn signing() {
    let v = vectors();
    let tests = v["sigGen"].as_array().unwrap();
    assert_eq!(tests.len(), 120);
    for t in tests {
        let rnd = if t["rnd"].is_string() {
            hex(t, "rnd")
        } else {
            vec![0; 32]
        };
        let mut sig = [0; SIG_LEN];
        let seed = hex(t, "seed").try_into().unwrap();
        with_message(t, |m| sign(&seed, m, &rnd.try_into().unwrap(), &mut sig)).unwrap();
        assert_eq!(sig[..], hex(t, "signature"), "tcId {}", t["tcId"]);
    }
}

#[test]
fn verifying() {
    let v = vectors();
    let tests = v["sigVer"].as_array().unwrap();
    assert_eq!(tests.len(), 30);
    for t in tests {
        let (pk, sig) = (
            hex(t, "pk").try_into().unwrap(),
            hex(t, "signature").try_into().unwrap(),
        );
        let ok = with_message(t, |m| verify(&pk, m, &sig));
        assert_eq!(ok, t["testPassed"].as_bool().unwrap(), "tcId {}", t["tcId"]);
    }
}
