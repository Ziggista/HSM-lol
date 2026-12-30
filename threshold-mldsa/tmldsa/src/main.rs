//! Threshold ML-DSA for the lab: T of N holders sign together, no computer ever holds the key, and the signature is an
//! ordinary ML-DSA one. This program adds storage, approvals and transport to the rime crate, which does the
//! cryptography. Experimental: throwaway keys only.
mod coordinator;
mod signer;
mod store;
mod wire;

use rime::{Digest, Form, Options, Parties, Party, Suite};
use sha2::{Digest as _, Sha256};
use std::process::ExitCode;
use store::Store;
use zeroize::Zeroizing;

const USAGE: &str = "tmldsa: threshold ML-DSA, experimental, for throwaway keys only

Each holder, on their own computer or in their own folder:
  tmldsa init    --dir DIR --id FILE [--seed BACKUP]    make a signer; FILE is its public identity to hand out
  tmldsa group   --dir DIR --threshold T --name NAME [--level 65|87] [--small] ID...
                                                        agree on the group; all holders list the same files in order
  tmldsa serve   --dir DIR [--keygen]                   answer the coordinator on DIR/sock
  tmldsa approve --dir DIR --signers 1,3 [--tries N] FILE   agree to sign FILE with these signers
  tmldsa withdraw --dir DIR --signers 1,3 FILE          take that back
  tmldsa adopt   --dir DIR --key KEYFILE --gid HEX      take a key from its file, after a restore or a crash

The coordinator, which needs no secret:
  tmldsa keygen  --dir DIR --out KEYFILE SOCKET...      make the key with all signers (DIR is any holder's folder)
  tmldsa sign    --key KEYFILE --gid HEX --out SIG [--tries N] FILE SOCKET...
  tmldsa public  --key KEYFILE --gid HEX [--raw FILE]   print the public key as PEM
  tmldsa show    --key KEYFILE                          print the key's name and group
  tmldsa verify  --key KEYFILE --gid HEX --sig SIG FILE
";

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Result<Vec<u8>, String> {
    let digits = s.bytes().map(|c| (c as char).to_digit(16)).collect::<Option<Vec<u32>>>();
    match digits {
        Some(d) if d.len() % 2 == 0 => Ok(d.chunks(2).map(|x| (x[0] * 16 + x[1]) as u8).collect()),
        _ => Err(format!("{s} is not hexadecimal")),
    }
}
/// The first bytes of a name, for logs. Holders compare whole names.
pub(crate) fn short(b: &[u8]) -> String {
    hex(&b[..8])
}
/// Fresh secret bytes from the operating system.
pub(crate) fn fresh<const N: usize>() -> Result<Zeroizing<[u8; N]>, String> {
    let mut out = Zeroizing::new([0; N]);
    getrandom::fill(&mut out[..]).map_err(|e| format!("no random bytes: {e}"))?;
    Ok(out)
}
/// The numbers of a set of parties.
pub(crate) fn names(set: Parties) -> String {
    (1..=16).filter(|i| set >> (i - 1) & 1 == 1).map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}
fn parse_set(s: &str) -> Result<Parties, String> {
    let mut set: Parties = 0;
    for x in s.split(',') {
        let i: u32 = x.trim().parse().map_err(|_| format!("{s} is not a list such as 1,3"))?;
        if !(1..=16).contains(&i) || set >> (i - 1) & 1 == 1 {
            return Err(format!("{s} is not a list of different signers"));
        }
        set |= 1 << (i - 1);
    }
    Ok(set)
}
/// The length of an identity key (ML-DSA-87).
const IDENTITY: usize = 2592;
/// The place of an identity key in a description.
pub(crate) fn place(description: &[u8], own: &[u8]) -> Result<Party, String> {
    let n = usize::from(rime::description_row(description).map_err(signer::why)?.parties());
    let keys = &description[description.len() - n * IDENTITY..];
    let at = keys.chunks(IDENTITY).position(|k| k == own);
    at.map(|i| i as Party + 1).ok_or("this signer is not in the group".into())
}

/// The command line: options with a value, flags, and the rest.
struct Args {
    options: Vec<(String, String)>,
    flags: Vec<String>,
    rest: Vec<String>,
}
impl Args {
    fn read(all: &[String], valued: &[&str], flags: &[&str]) -> Result<Self, String> {
        let mut out = Self { options: Vec::new(), flags: Vec::new(), rest: Vec::new() };
        let mut it = all.iter();
        while let Some(x) = it.next() {
            if valued.contains(&x.as_str()) {
                let value = it.next().ok_or(format!("{x} needs a value"))?;
                out.options.push((x.clone(), value.clone()));
            } else if flags.contains(&x.as_str()) {
                out.flags.push(x.clone());
            } else if x.starts_with("--") {
                return Err(format!("unknown option {x}\n\n{USAGE}"));
            } else {
                out.rest.push(x.clone());
            }
        }
        Ok(out)
    }
    fn maybe(&self, name: &str) -> Option<&str> {
        self.options.iter().find(|x| x.0 == name).map(|x| x.1.as_str())
    }
    fn get(&self, name: &str) -> Result<&str, String> {
        self.maybe(name).ok_or(format!("{name} is missing\n\n{USAGE}"))
    }
    fn number(&self, name: &str, default: u32) -> Result<u32, String> {
        match self.maybe(name) {
            None => Ok(default),
            Some(x) => x.parse().ok().filter(|x| *x > 0).ok_or(format!("{name} needs a number above 0")),
        }
    }
    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|x| x == name)
    }
    /// The one file that is left.
    fn file(&self) -> Result<Vec<u8>, String> {
        match &self.rest[..] {
            [path] => read(path),
            _ => Err(format!("name one file\n\n{USAGE}")),
        }
    }
}
fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}
fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}
/// Sessions that an approval allows unless the holder says otherwise. A session fails once in 256 times in the usual
/// form and about once in ten in the small one.
fn default_tries(form: Form) -> u32 {
    if form == Form::Masked { 3 } else { 10 }
}

fn init(a: &Args) -> Result<(), String> {
    let store = Store::at(a.get("--dir")?);
    let id = a.get("--id")?;
    let seed = match a.maybe("--seed") {
        None => fresh::<32>()?,
        Some(path) => {
            let bytes = Zeroizing::new(read(path)?);
            Zeroizing::new(<[u8; 32]>::try_from(&bytes[..]).map_err(|_| "a seed has 32 bytes")?)
        }
    };
    let key = rime::identity_key(&seed).map_err(signer::why)?;
    store.create()?;
    store.write("seed", &seed[..])?;
    write(id, &key)?;
    println!("identity {}\n  read this out to the other holders when you hand them {id}", hex(&Sha256::digest(&key)));
    Ok(())
}

fn make_group(a: &Args) -> Result<(), String> {
    let store = Store::at(a.get("--dir")?);
    if store.has("runs") || store.has("gid") {
        return Err("this signer has already started on a key; make a new signer for another group".into());
    }
    let suite = match (a.maybe("--level").unwrap_or("65"), a.flag("--small")) {
        ("65", false) => Suite::Masked65,
        ("65", true) => Suite::Flags65,
        ("87", false) => Suite::Masked87,
        ("87", true) => Suite::Flags87,
        _ => return Err("--level is 65 or 87".into()),
    };
    let t = u8::try_from(a.number("--threshold", 0)?).unwrap_or(0);
    let keys = a.rest.iter().map(|x| read(x)).collect::<Result<Vec<_>, _>>()?;
    if keys.iter().any(|k| k.len() != IDENTITY || k.iter().all(|x| *x == 0)) {
        return Err("one of the files is not an identity".into());
    }
    // Bound sessions: a signer whose state is copied is protected by one sound co-signer.
    let options = Options { bound: true, wanted: false, attempts: 0 };
    let description = rime::describe_with(suite, options, t, a.get("--name")?.as_bytes(), &keys);
    let row = rime::description_row(&description)
        .map_err(|_| format!("{t} of {} is not a group that this scheme serves (2 of 2 to 5 of 5)", keys.len()))?;
    let own = place(&description, &rime::identity_key(&*store.seed()?).map_err(signer::why)?)?;
    store.write("group", &description)?;
    println!("you are party {own} of a {} of {} group", row.threshold(), row.parties());
    for (i, k) in keys.iter().enumerate() {
        println!("  party {}: identity {}", i + 1, hex(&Sha256::digest(k)));
    }
    println!("group name: {}\n  every holder must see the same one", hex(&rime::description_id(&description)));
    Ok(())
}

fn approve(a: &Args, withdraw: bool) -> Result<(), String> {
    let store = Store::at(a.get("--dir")?);
    let (signers, message) = (parse_set(a.get("--signers")?)?, a.file()?);
    if message.len() > wire::MAX_MESSAGE {
        return Err(format!("a message has at most {} bytes", wire::MAX_MESSAGE));
    }
    let description = store.read("group")?;
    let row = rime::description_row(&description).map_err(signer::why)?;
    let own = place(&description, &rime::identity_key(&*store.seed()?).map_err(signer::why)?)?;
    let gid: Digest = store.read("gid")?.try_into().map_err(|_| "the key name is damaged")?;
    if withdraw {
        let was = store.withdraw(&gid, signers, &message);
        println!("{}", if was { "withdrawn" } else { "there was no such approval" });
        return Ok(());
    }
    if signers.count_ones() != u32::from(row.threshold()) || signers >> row.parties() != 0 {
        return Err(format!("name {} signers from 1 to {}", row.threshold(), row.parties()));
    }
    if signers >> (own - 1) & 1 == 0 {
        return Err(format!("you are party {own}, which is not in that list"));
    }
    store.approve(&gid, signers, &message, a.number("--tries", default_tries(row.form()))?)?;
    println!("party {own} agrees to sign SHA-256 {} with signers {}", hex(&Sha256::digest(&message)), names(signers));
    Ok(())
}

fn adopt(a: &Args) -> Result<(), String> {
    let store = Store::at(a.get("--dir")?);
    let confirmed = read(a.get("--key")?)?;
    let gid = unhex(a.get("--gid")?)?;
    let g = coordinator::group(&confirmed, &gid)?;
    if store.has("gid") {
        return Err("this signer already has a key".into());
    }
    let _lock = store.lock()?;
    let description = signer::description_in(&confirmed)?;
    if store.has("group") && store.read("group")? != description {
        return Err("the key belongs to another group".into());
    }
    let share = rime::Signer::recover(&*store.seed()?, description, signer::recovery_data(&confirmed)?);
    let share = share.map_err(|_| "this signer's seed holds no share of that key")?;
    store.write("group", description)?;
    store.write("key", &confirmed)?;
    store.write("gid", g.gid())?;
    println!("party {} holds its share of key {} again", share.party(), short(g.gid()));
    Ok(())
}

fn keygen(a: &Args) -> Result<(), String> {
    let description = Store::at(a.get("--dir")?).read("group")?;
    let out = a.get("--out")?;
    let confirmed = coordinator::keygen(&description, &a.rest)?;
    write(out, &confirmed)?;
    show(&confirmed)
}
fn show(confirmed: &[u8]) -> Result<(), String> {
    let description = signer::description_in(confirmed)?;
    let g = rime::check_confirmed(description, confirmed).map_err(signer::why)?;
    let row = g.row();
    println!("{} of {}, ML-DSA-{}", row.threshold(), row.parties(), row.options().0.set());
    println!("group name: {}\nkey name: {}", hex(g.description_id()), hex(g.gid()));
    Ok(())
}
fn known(a: &Args) -> Result<rime::Group, String> {
    coordinator::group(&read(a.get("--key")?)?, &unhex(a.get("--gid")?)?)
}
fn sign(a: &Args) -> Result<(), String> {
    let g = known(a)?;
    let (file, sockets) = a.rest.split_first().ok_or("name the file to sign and the signers' sockets")?;
    let tries = a.number("--tries", default_tries(g.row().form()))?;
    let signature = coordinator::sign(&g, sockets, &read(file)?, tries)?;
    write(a.get("--out")?, &signature)
}

fn base64(b: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for x in b.chunks(3) {
        let v = (0..3).fold(0u32, |v, i| v << 8 | u32::from(*x.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(if i <= x.len() { SET[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}
/// The key as RFC 9881 writes it.
fn pem(g: &rime::Group) -> String {
    let pk = g.public_key();
    let last = if g.row().options().0.set() == 87 { 0x13 } else { 0x12 };
    let mut bits = vec![0x30, 0x0b, 6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 3, last, 3, 0x82];
    bits.extend(((pk.len() + 1) as u16).to_be_bytes());
    bits.push(0);
    bits.extend(pk);
    let mut der = vec![0x30, 0x82];
    der.extend((bits.len() as u16).to_be_bytes());
    der.extend(bits);
    let text = base64(&der);
    let lines: Vec<_> = text.as_bytes().chunks(64).map(|x| std::str::from_utf8(x).unwrap()).collect();
    format!("-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n", lines.join("\n"))
}
fn public(a: &Args) -> Result<(), String> {
    let g = known(a)?;
    if let Some(path) = a.maybe("--raw") {
        write(path, g.public_key())?;
    }
    print!("{}", pem(&g));
    Ok(())
}
fn verify(a: &Args) -> Result<(), String> {
    let g = known(a)?;
    let set = if g.row().options().0.set() == 87 { mldsa::Set::MlDsa87 } else { mldsa::Set::MlDsa65 };
    if !mldsa::verify(set, g.public_key(), b"", &a.file()?, &read(a.get("--sig")?)?) {
        return Err("the signature is NOT valid".into());
    }
    println!("the signature is valid");
    Ok(())
}

fn run(all: &[String]) -> Result<(), String> {
    let (command, rest) = all.split_first().ok_or(USAGE)?;
    let with = |valued: &[&str], flags: &[&str]| Args::read(rest, valued, flags);
    match command.as_str() {
        "init" => init(&with(&["--dir", "--id", "--seed"], &[])?),
        "group" => make_group(&with(&["--dir", "--threshold", "--name", "--level"], &["--small"])?),
        "serve" => {
            let a = with(&["--dir"], &["--keygen"])?;
            signer::Holder::new(Store::at(a.get("--dir")?), a.flag("--keygen"))?.serve()
        }
        "approve" => approve(&with(&["--dir", "--signers", "--tries"], &[])?, false),
        "withdraw" => approve(&with(&["--dir", "--signers"], &[])?, true),
        "adopt" => adopt(&with(&["--dir", "--key", "--gid"], &[])?),
        "keygen" => keygen(&with(&["--dir", "--out"], &[])?),
        "sign" => sign(&with(&["--key", "--gid", "--out", "--tries"], &[])?),
        "public" => public(&with(&["--key", "--gid", "--raw"], &[])?),
        "show" => show(&read(with(&["--key"], &[])?.get("--key")?)?),
        "verify" => verify(&with(&["--key", "--gid", "--sig"], &[])?),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let all: Vec<String> = std::env::args().skip(1).collect();
    match run(&all) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
