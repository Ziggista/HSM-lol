//! The examples in BIP 174.

use pico2hsm_wallet::Psbt;

#[test]
fn bip174_examples() {
    use bitcoin::base64::{prelude::BASE64_STANDARD, Engine};
    let mut count = [0; 3];
    for line in include_str!("../vectors/bip174.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let f: Vec<_> = line.split(" | ").collect();
        let raw = BASE64_STANDARD.decode(f[2]).unwrap();
        let ok = Psbt::parse(&raw).is_ok();
        match f[0] {
            "valid" => {
                count[0] += 1;
                assert!(ok, "refused: {}", f[1]);
            }
            "invalid" => {
                count[1] += 1;
                assert!(!ok, "accepted: {}", f[1]);
            }
            // Sound in form; the examples are no P2WSH multisig wallet of
            // ours, so the checks after parsing are tested in `attacks`.
            _ => count[2] += 1,
        }
    }
    println!("{count:?}");
    assert!(count[0] > 0 && count[1] > 0);
}
