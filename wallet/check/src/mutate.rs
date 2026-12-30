//! Damaged input: never a panic, and whatever is still accepted must mean
//! the same to rust-bitcoin.

use crate::*;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// The PSBT with only the records our result depends on: the transaction and
/// the earlier transactions.  The others are ignored or only say where to look,
/// so damage there may stop rust-bitcoin without mattering to us.
fn used_records(raw: &[u8]) -> Vec<u8> {
    fn var(b: &[u8], at: &mut usize) -> Vec<u8> {
        let (n, skip) = match b[*at] {
            0xFD => (u16::from_le_bytes([b[*at + 1], b[*at + 2]]).into(), 3),
            0xFE => (
                u32::from_le_bytes(b[*at + 1..*at + 5].try_into().unwrap()) as usize,
                5,
            ),
            n => (n.into(), 1),
        };
        let whole = b[*at..*at + skip + n].to_vec();
        *at += skip + n;
        whole
    }
    let (mut at, mut out) = (5, raw[..5].to_vec());
    while at < raw.len() {
        let key = var(raw, &mut at);
        if key == [0] {
            out.push(0);
            continue;
        }
        let value = var(raw, &mut at);
        // The global transaction and PSBT_IN_NON_WITNESS_UTXO are both type 0.
        if key == [1, 0] {
            out.extend([key, value].concat());
        }
    }
    out
}

/// What we show and sign, against rust-bitcoin's reading of the same bytes.
fn agree(raw: &[u8], policy: &w::Policy) -> bool {
    let Ok(ok) = check(raw, policy) else {
        return false;
    };
    let p = Psbt::deserialize(&used_records(raw)).expect("rust-bitcoin refuses what we accept");
    let tx = &p.unsigned_tx;
    let mut total = 0;
    let mut cache = SighashCache::new(tx);
    assert_eq!(ok.inputs(), tx.input.len());
    for (i, t) in tx.input.iter().enumerate() {
        let prev = p.inputs[i].non_witness_utxo.as_ref().unwrap();
        assert_eq!(prev.compute_txid(), t.previous_output.txid);
        let coin = &prev.output[t.previous_output.vout as usize];
        total += coin.value.to_sat();
        let s = ok.sign_input(i).unwrap();
        let wal = Wallet::new(2, 3, 1);
        let (script, _) = wal.at(s.change.into(), s.index);
        assert_eq!(script.to_p2wsh(), coin.script_pubkey);
        let h = cache.p2wsh_signature_hash(i, &script, coin.value, EcdsaSighashType::All);
        assert_eq!(h.unwrap().to_byte_array(), s.hash);
    }
    let out: u64 = tx.output.iter().map(|o| o.value.to_sat()).sum();
    assert_eq!(ok.fee(), total - out);
    assert_eq!(ok.outputs().count(), tx.output.len());
    for (ours, o) in ok.outputs().zip(&tx.output) {
        let address = bitcoin::Address::from_script(&o.script_pubkey, Network::Regtest).unwrap();
        assert_eq!(
            (ours.address.as_str(), ours.amount),
            (&*address.to_string(), o.value.to_sat())
        );
        if ours.destination == w::Destination::Change {
            // The only change address in these transactions.
            assert_eq!(o.script_pubkey, Wallet::new(2, 3, 1).at(1, 5).0.to_p2wsh());
        }
    }
    true
}

fn run(seed: u64, rounds: usize) -> usize {
    let wal = Wallet::new(2, 3, 1);
    let policy = wal.policy(0);
    let good: Vec<_> = (1..4).map(|n| wal.spend(n).serialize()).collect();
    good.iter().for_each(|g| assert!(agree(g, &policy)));
    let mut r = Rng(seed);
    let mut accepted = 0;
    for _ in 0..rounds {
        let mut b = good[r.below(3)].clone();
        for _ in 0..1 + r.below(3) {
            let at = r.below(b.len());
            match r.below(6) {
                0 => b[at] ^= 1 << r.below(8),
                1 => b[at] = [0, 1, 0xFC, 0xFD, 0xFE, 0xFF][r.below(6)],
                2 => b.truncate(at.max(1)),
                3 => {
                    b.remove(at);
                }
                4 => b.insert(at, r.below(256) as u8),
                _ => {
                    // Copy one stretch over another place.
                    let n = r.below(80).min(b.len() - at);
                    let piece = b[at..at + n].to_vec();
                    let to = r.below(b.len() - n + 1);
                    b[to..to + n].copy_from_slice(&piece);
                }
            }
            if b.len() < 2 {
                break;
            }
        }
        accepted += usize::from(agree(&b, &policy));
        // An earlier transaction by itself, in uneven pieces.
        let mut t = w::PrevTx::new(r.below(3) as u32);
        for c in b.get(9..).unwrap_or(&[]).chunks(1 + r.below(50)) {
            if t.update(c).is_err() {
                break;
            }
        }
    }
    accepted
}

macro_rules! runs { ($($name:ident $seed:expr),*) => { $(
    #[test]
    fn $name() {
        let n = run($seed, 60_000);
        println!("accepted {n} of 60000");
        assert!(n > 0, "the comparison never ran");
    }
)* } }
runs!(damaged_1 0x1234_5678_9ABC, damaged_2 77, damaged_3 0xFEED_F00D, damaged_4 990_001);
