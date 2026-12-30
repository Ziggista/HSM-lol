//! The coordinator: it carries messages between signers and joins their answers. It holds no secret, and a false one
//! can stop a signature but not make one.
use crate::signer::{recovery_data, why};
use crate::wire::{Link, Step};
use crate::{fresh, names};
use rime::{Abort, Digest, Form, Group, Parties, Party, Relay, Session};

/// The links to the signers, in the order of their numbers.
struct Signers {
    links: Vec<Link>,
    parties: Vec<Party>,
}

impl Signers {
    /// Connects, and tests that the signers belong to this group and hold this key (64 zero bytes for none yet).
    fn open(paths: &[String], pid: &Digest, gid: &Digest) -> Result<Self, String> {
        let mut found = Vec::new();
        let mut seen = Vec::new();
        for path in paths {
            // A signer talks to one coordinator at a time, so a second link to it would only wait.
            let real = std::fs::canonicalize(path).map_err(|e| format!("{path}: {e}"))?;
            if seen.contains(&real) {
                return Err("one signer is listed twice".into());
            }
            seen.push(real);
            let mut link = Link::open(path)?;
            let hello = link.ask(Step::Hello, &[])?;
            if hello.len() != 130 || hello[2..66] != pid[..] {
                return Err(format!("{path} belongs to another group"));
            }
            if hello[66..] != gid[..] {
                return Err(format!("{path} holds another key, or none"));
            }
            found.push((u16::from_le_bytes([hello[0], hello[1]]), link));
        }
        found.sort_by_key(|x| x.0);
        if found.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("one signer is listed twice".into());
        }
        let (parties, links) = found.into_iter().unzip();
        Ok(Self { links, parties })
    }
    fn set(&self) -> Parties {
        self.parties.iter().map(|p| 1 << (p - 1)).sum()
    }
    /// One round: a request to each signer, then the reply of each.
    fn round(&mut self, step: Step, requests: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, String> {
        for (link, request) in self.links.iter_mut().zip(requests) {
            link.send(step, request)?;
        }
        // All replies are read before the first refusal is reported, so none is left over for the next round.
        let replies: Vec<_> = self.links.iter_mut().map(Link::receive).collect();
        replies.into_iter().collect()
    }
    fn same(&mut self, step: Step, request: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        self.round(step, &vec![request.to_vec(); self.links.len()])
    }
}

/// One run of key generation. It gives the confirmed data, which are public.
fn run(signers: &mut Signers, description: &[u8]) -> Result<Vec<u8>, String> {
    let mut relay = Relay::new(description).map_err(why)?;
    let mut messages = signers.same(Step::KeygenStart, &[])?;
    for _ in 0..4 {
        let replies = relay.round(&messages).map_err(why)?;
        messages = signers.round(Step::KeygenReply, &replies)?;
    }
    let data = relay.finish(&messages).map_err(why)?;
    let acks = signers.same(Step::KeygenFinish, &data)?;
    let confirmed = rime::confirm(description, &data, &acks).map_err(why)?;
    signers.same(Step::KeygenConfirm, &confirmed)?;
    Ok(confirmed)
}

/// Key generation among all parties of a group.
pub fn keygen(description: &[u8], paths: &[String]) -> Result<Vec<u8>, String> {
    let n = rime::description_row(description).map_err(why)?.parties();
    if paths.len() != usize::from(n) {
        return Err(format!("key generation needs all {n} signers"));
    }
    let mut signers = Signers::open(paths, &rime::description_id(description), &[0; 64])?;
    loop {
        match run(&mut signers, description) {
            // About one honest run in a hundred ends with a share that the protocol does not accept.
            Err(e) if e.ends_with("KeyCheck") => println!("no key from this run; trying again"),
            other => return other,
        }
    }
}

/// One session. None means that no attempt passed every signer's test, which happens now and then.
fn session(signers: &mut Signers, g: &Group, message: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let handles = signers.same(Step::Offer, &[])?;
    let salts = handles.iter().map(|_| Ok(*fresh::<32>()?)).collect::<Result<Vec<_>, String>>()?;
    let (mut s, requests) = Session::begin(g, signers.set(), &handles, &salts).map_err(why)?;
    let values = signers.round(Step::Commit, &requests)?;
    s.committed(g, &values).map_err(why)?;
    let values = signers.round(Step::Reveal, &s.reveal(b"", message).map_err(why)?)?;
    let requests = match s.revealed(g, &values) {
        Ok(requests) => requests,
        Err(Abort::Nobody) => return Ok(None),
        Err(e) => return Err(why(e)),
    };
    if g.row().form() == Form::Masked {
        let values = signers.round(Step::Sign, &requests)?;
        return s.signed(g, &values).map_err(why);
    }
    let values = signers.round(Step::Flag, &requests)?;
    match s.flagged(g, &values).map_err(why)? {
        None => Ok(None),
        Some(requests) => {
            let values = signers.round(Step::Respond, &requests)?;
            s.responded(g, &values).map_err(why)
        }
    }
}

/// A signature by the signers at the given sockets, under a key file whose name the caller has checked.
pub fn sign(g: &Group, paths: &[String], message: &[u8], tries: u32) -> Result<Vec<u8>, String> {
    let t = g.row().threshold();
    if paths.len() != usize::from(t) {
        return Err(format!("this key needs exactly {t} signers, not {}", paths.len()));
    }
    let mut signers = Signers::open(paths, g.description_id(), g.gid())?;
    for n in 1..=tries {
        if let Some(signature) = session(&mut signers, g, message)? {
            println!("signed by {} in {n} session(s)", names(signers.set()));
            return Ok(signature);
        }
    }
    Err(format!("no signature in {tries} sessions; if this repeats, try other signers"))
}

/// The group of a key file, if it has the name that the holders published.
pub fn group(confirmed: &[u8], gid: &[u8]) -> Result<Group, String> {
    let g = rime::check_confirmed(crate::signer::description_in(confirmed)?, confirmed).map_err(why)?;
    recovery_data(confirmed)?;
    if g.gid()[..] == *gid { Ok(g) } else { Err("the key file has another key name".into()) }
}
