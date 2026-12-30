// Feasibility check: the unmodified pico2hsm key-derivation and ECDSA code signs
// P2WSH sortedmulti PSBTs; Bitcoin Core's own script checker judges the result.
use bitcoin::{*, bip32::*, hashes::Hash, psbt::Psbt, secp256k1::{Secp256k1, ecdsa::Signature}, sighash::*, absolute, transaction};
use pico2hsm_firmware::crypto::{kdf, asymmetric};
use pico2hsm_core::key::{KeyMaterial, KeyType, KeyId};
use std::str::FromStr; use std::collections::BTreeMap;
struct R(u64);
impl rand_core::RngCore for R { fn next_u32(&mut self)->u32{self.next_u64() as u32} fn next_u64(&mut self)->u64{self.0=self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);self.0}
 fn fill_bytes(&mut self,d:&mut [u8]){for b in d{*b=self.next_u64() as u8}} fn try_fill_bytes(&mut self,d:&mut [u8])->Result<(),rand_core::Error>{self.fill_bytes(d);Ok(())}}
impl rand_core::CryptoRng for R{}
fn master(seed:&[u8])->KeyMaterial{let (k,c)=kdf::slip10_master_key(seed,kdf::Slip10Curve::Secp256k1).unwrap();
 let mut raw=heapless::Vec::new(); raw.extend_from_slice(&k).unwrap(); raw.extend_from_slice(&c).unwrap();
 KeyMaterial{key_type:KeyType::Bip32Master,key_id:KeyId(1),raw}}
fn script(m:usize,mut ks:Vec<PublicKey>)->ScriptBuf{ks.sort_by_key(|k|k.inner.serialize());let mut b=script::Builder::new().push_int(m as i64);for k in &ks{b=b.push_key(k)} b.push_int(ks.len() as i64).push_opcode(opcodes::all::OP_CHECKMULTISIG).into_script()}
fn main(){ let secp=Secp256k1::new(); let acct=DerivationPath::from_str("m/48'/1'/0'/2'").unwrap(); let mut highs=0; let mut sigs=0;
 for (m,n) in [(2usize,3usize),(3,5)] { for inputs in [1usize,2,5,10,20] {
  let seeds:Vec<[u8;64]>=(0..n).map(|i|[i as u8+1;64]).collect();
  let lib:Vec<Xpriv>=seeds.iter().map(|s|Xpriv::new_master(Network::Regtest,s).unwrap()).collect();
  let xp:Vec<Xpub>=lib.iter().map(|x|Xpub::from_priv(&secp,&x.derive_priv(&secp,&acct).unwrap())).collect();
  let at=|c:u32,i:u32|->(ScriptBuf,Vec<(PublicKey,KeySource)>){let v:Vec<_>=xp.iter().zip(&lib).map(|(x,l)|{let t=[ChildNumber::Normal{index:c},ChildNumber::Normal{index:i}];
    (PublicKey::new(x.derive_pub(&secp,&t).unwrap().public_key),(l.fingerprint(&secp),acct.extend(t)))}).collect(); (script(m,v.iter().map(|p|p.0).collect()),v)};
  let mut prevs=vec![]; let mut txin=vec![];
  for i in 0..inputs {let (ws,_)=at(0,i as u32);
   let prev=Transaction{version:transaction::Version::TWO,lock_time:absolute::LockTime::ZERO,input:vec![TxIn{previous_output:OutPoint::new(Txid::hash(&[i as u8]),0),..Default::default()}],
     output:vec![TxOut{value:Amount::from_sat(100_000),script_pubkey:ws.to_p2wsh()},TxOut{value:Amount::from_sat(5_000),script_pubkey:ws.to_p2wsh()}]};
   txin.push(TxIn{previous_output:OutPoint::new(prev.compute_txid(),0),sequence:Sequence::ENABLE_RBF_NO_LOCKTIME,..Default::default()}); prevs.push((prev,ws));}
  let (cw,ck)=at(1,0); let total=100_000*inputs as u64;
  let tx=Transaction{version:transaction::Version::TWO,lock_time:absolute::LockTime::ZERO,input:txin,output:vec![TxOut{value:Amount::from_sat(60_000),script_pubkey:ScriptBuf::from_hex(&("0020".to_owned()+&"ab".repeat(32))).unwrap()},TxOut{value:Amount::from_sat(total-61_000),script_pubkey:cw.to_p2wsh()}]};
  let mut p=Psbt::from_unsigned_tx(tx).unwrap(); let kd=|v:&[(PublicKey,KeySource)]|->BTreeMap<_,_>{v.iter().map(|(k,s)|(k.inner,s.clone())).collect()};
  for i in 0..inputs{let (_,ks)=at(0,i as u32);p.inputs[i].witness_utxo=Some(prevs[i].0.output[0].clone());p.inputs[i].non_witness_utxo=Some(prevs[i].0.clone());p.inputs[i].witness_script=Some(prevs[i].1.clone());p.inputs[i].bip32_derivation=kd(&ks);}
  p.outputs[1].witness_script=Some(cw.clone());p.outputs[1].bip32_derivation=kd(&ck);
  let full=p.serialize().len(); let mut q=p.clone(); for i in q.inputs.iter_mut(){i.non_witness_utxo=None} let slim=q.serialize().len();
  // the first m devices sign with FIRMWARE code only
  let un=p.unsigned_tx.clone(); let mut cache=SighashCache::new(&un); let mut done:Vec<BTreeMap<PublicKey,ecdsa::Signature>>=vec![BTreeMap::new();inputs];
  for d in 0..m {let ms=master(&seeds[d]); for i in 0..inputs{
    let path=[0x80000000+48,0x80000001,0x80000000,0x80000002,0,i as u32]; let child=kdf::bip32_derive(&ms,&path).unwrap();
    let want=lib[d].derive_priv(&secp,&acct.extend([ChildNumber::Normal{index:0},ChildNumber::Normal{index:i as u32}])).unwrap();
    assert_eq!(&child.raw[..32],&want.private_key.secret_bytes()[..],"derivation differs from rust-bitcoin");
    let h=cache.p2wsh_signature_hash(i,&prevs[i].1,Amount::from_sat(100_000),EcdsaSighashType::All).unwrap();
    let s=asymmetric::ecdsa_sign(KeyType::EcPrivateK256,&child.raw[..32],h.as_byte_array(),&mut R(7)).unwrap();
    let sig=Signature::from_der(&s).unwrap(); let mut low=sig; low.normalize_s(); sigs+=1; if low!=sig{highs+=1}
    done[i].insert(PublicKey::new(want.to_keypair(&secp).public_key()),ecdsa::Signature{signature:sig,sighash_type:EcdsaSighashType::All});}}
  let mut fin=un.clone();
  for i in 0..inputs{let mut w=Witness::new();w.push([]);let sc=&prevs[i].1;for ins in sc.instructions(){if let Ok(script::Instruction::PushBytes(b))=ins{if b.len()==33{let k=PublicKey::from_slice(b.as_bytes()).unwrap();if let Some(s)=done[i].get(&k){w.push(s.to_vec())}}}}w.push(sc.as_bytes());fin.input[i].witness=w;}
  let ok=(0..inputs).all(|i|prevs[i].0.output[0].script_pubkey.verify(i,Amount::from_sat(100_000),&consensus::serialize(&fin)).is_ok());
  // controls: one signature short, and an output amount changed after signing
  let mut short=fin.clone(); {let v:Vec<Vec<u8>>=short.input[0].witness.to_vec();let mut w=Witness::new();for (j,x) in v.iter().enumerate(){if j==1{w.push([])}else{w.push(x)}}short.input[0].witness=w;}
  let mut swap=fin.clone(); swap.output[0].script_pubkey=cw.to_p2wsh();
  let bad=|t:&Transaction|prevs[0].0.output[0].script_pubkey.verify(0,Amount::from_sat(100_000),&consensus::serialize(t)).is_err();
  println!("{m}-of-{n} inputs={inputs:2} psbt={full} without_prev_tx={slim} accepted={ok} one_short_refused={} swapped_output_refused={}",bad(&short),bad(&swap));
 }} println!("signatures={sigs} high_S={highs}"); }
