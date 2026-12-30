//! A signer: one holder's process, which stands for one board. It answers one coordinator at a time, trusts nothing
//! that the coordinator says, and signs only what its own holder has approved.
//!
//! All secret state of a session lives in one connection. Each step takes the state that the step before it left, so
//! no nonce can answer twice, and a dropped connection drops the state.
use crate::store::Store;
use crate::wire::{self, MAX_MESSAGE, Step};
use crate::{fresh, hex, names, short};
use rime::{Abort, Committed, Digest, Flagged, KeyGen, Next, Offer, Revealed, Signer};
use sha2::{Digest as _, Sha256};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

/// Starts of key generation on one description. Each one that a cheater ends early gives it another draw of the key.
const MAX_RUNS: u64 = 16;
/// Sessions of one key at one signer, so that five signers stay below the 2^64 of the proof.
const MAX_SESSIONS: u64 = 1 << 61;

pub(crate) fn why(e: Abort) -> String {
    match e {
        Abort::KeyCheck => "KeyCheck".into(),
        Abort::Party(j) => format!("a value of party {j} fails a test"),
        e => format!("the request fails a test ({e:?})"),
    }
}

/// Where a connection stands.
enum State {
    Idle,
    Keygen(Box<KeyGen>),
    Certified,
    /// The recovery data that this signer has stored and acknowledged.
    Acknowledged(Vec<u8>),
    Offered(Offer),
    Committed(Box<Committed>),
    Revealed(Box<Revealed>),
    Flagged(Box<Flagged>),
}

/// One holder's signer.
pub struct Holder {
    store: Store,
    signer: Option<Box<Signer>>,
    /// Whether the holder has asked for a new key.
    keygen: bool,
}

/// The recovery data at the head of confirmed data, whose form rime::check_confirmed has tested.
pub fn recovery_data(confirmed: &[u8]) -> Result<&[u8], String> {
    let len = confirmed.get(11..15).ok_or("the key file is too short")?;
    let len = u32::from_le_bytes(len.try_into().unwrap()) as usize;
    confirmed.get(15..15 + len).ok_or("the key file is too short".into())
}
/// The group description at the head of recovery data.
pub fn description_in(confirmed: &[u8]) -> Result<&[u8], String> {
    let data = recovery_data(confirmed)?;
    let len = data.get(..4).ok_or("the key file is too short")?;
    let len = u32::from_le_bytes(len.try_into().unwrap()) as usize;
    data.get(4..4 + len).ok_or("the key file is too short".into())
}

/// The signer of a folder with a confirmed key.
pub fn load(store: &Store) -> Result<Box<Signer>, String> {
    let (description, confirmed) = (store.read("group")?, store.read("key")?);
    let g = rime::check_confirmed(&description, &confirmed).map_err(why)?;
    if store.read("gid")? != g.gid()[..] {
        return Err("the key file is not the one that this signer confirmed".into());
    }
    Signer::recover(&*store.seed()?, &description, recovery_data(&confirmed)?).map(Box::new).map_err(why)
}

impl Holder {
    pub fn new(store: Store, keygen: bool) -> Result<Self, String> {
        let signer = if store.has("gid") { Some(load(&store)?) } else { None };
        match (&signer, keygen) {
            (Some(_), true) => return Err("this signer already has a key; make a new one in a new folder".into()),
            (None, false) => return Err("this signer has no key yet; add --keygen to take part in making one".into()),
            _ => {}
        }
        Ok(Self { store, signer, keygen })
    }

    fn keyed(&self) -> Result<&Signer, String> {
        self.signer.as_deref().ok_or("this signer has no key".into())
    }
    /// The party's number, the name of the description and the name of the key, or 64 zero bytes.
    fn hello(&self) -> Result<Vec<u8>, String> {
        let description = self.store.read("group")?;
        let own = rime::identity_key(&*self.store.seed()?).map_err(why)?;
        let gid: Digest = self.signer.as_ref().map_or([0; 64], |s| *s.group().gid());
        let mut out = crate::place(&description, &own)?.to_le_bytes().to_vec();
        out.extend_from_slice(&rime::description_id(&description));
        out.extend_from_slice(&gid);
        Ok(out)
    }

    fn start(&self) -> Result<(State, Vec<u8>), String> {
        if !self.keygen || self.signer.is_some() {
            return Err("this holder is not making a key".into());
        }
        let (seed, description) = (self.store.seed()?, self.store.read("group")?);
        let own = crate::place(&description, &rime::identity_key(&seed).map_err(why)?)?;
        // The count goes up before the run draws anything, and never comes down.
        let run = self.store.count("runs", MAX_RUNS)?;
        println!("key generation, run {run} of at most {MAX_RUNS}");
        let (run, message) = KeyGen::start_at(own, &seed, &description, &*fresh::<32>()?).map_err(why)?;
        Ok((State::Keygen(Box::new(run)), message))
    }
    /// Recovers the share from the data that all parties certified, stores the data and only then acknowledges them.
    fn finish(&self, data: Vec<u8>) -> Result<(State, Vec<u8>), String> {
        let description = self.store.read("group")?;
        let signer = Signer::recover(&*self.store.seed()?, &description, &data).map_err(why)?;
        self.store.write("unconfirmed", &data)?;
        let ack = signer.acknowledge(&*fresh::<32>()?).map_err(why)?;
        Ok((State::Acknowledged(data), ack))
    }
    /// Takes the key into use once every party has acknowledged it.
    fn confirm(&mut self, data: &[u8], confirmed: &[u8]) -> Result<(State, Vec<u8>), String> {
        let g = rime::check_confirmed(&self.store.read("group")?, confirmed).map_err(why)?;
        if recovery_data(confirmed)? != data {
            return Err("the key file is not the one that this signer acknowledged".into());
        }
        self.store.write("key", confirmed)?;
        self.store.write("gid", g.gid())?;
        self.signer = Some(load(&self.store)?);
        self.keygen = false;
        println!("the key is ready\n  key name: {}\n  compare this name with every other holder before use", hex(g.gid()));
        Ok((State::Idle, Vec::new()))
    }

    fn offer(&self) -> Result<(State, Vec<u8>), String> {
        let (offer, handle) = self.keyed()?.offer(&*fresh::<48>()?);
        Ok((State::Offered(offer), handle))
    }
    fn commit(&self, o: Offer, request: &[u8]) -> Result<(State, Vec<u8>), String> {
        let signer = self.keyed()?;
        let request = signer.hedged(&o, request, &*fresh::<32>()?).map_err(why)?;
        let made = signer.commit(o, &request, &*fresh::<48>()?);
        // The next offer is dropped: each session starts with one of its own.
        let (c, _, value) = rime::unless_stuck(&request, made).map_err(why)?;
        Ok((State::Committed(Box::new(c)), value))
    }
    /// The step that commits the holder: it needs an approval of these exact bytes and this signer set.
    fn reveal(&self, c: Committed, request: &[u8]) -> Result<(State, Vec<u8>), String> {
        let signer = self.keyed()?;
        let gid = *signer.group().gid();
        let q = signer.read_reveal(c, request).map_err(why)?;
        let (signers, message) = (q.signers(), q.msg().to_vec());
        let shown = format!("{} ({} bytes) with signers {}", hex(&Sha256::digest(&message)), message.len(), names(signers));
        if !q.ctx().is_empty() || message.len() > MAX_MESSAGE {
            return Err("a context string or a message of that length is not supported".into());
        }
        if let Err(e) = self.store.spend(&gid, signers, &message) {
            println!("refused to sign SHA-256 {shown}: {e}");
            return Err(e);
        }
        let session = self.store.count("sessions", MAX_SESSIONS)?;
        println!("session {session}: signing SHA-256 {shown}");
        let (r, value) = signer.reveal(q, &gid, signers, b"", &message).map_err(why)?;
        Ok((State::Revealed(Box::new(r)), value))
    }

    /// One step. The state is used up, whatever the result.
    fn step(&mut self, state: State, step: Step, body: Vec<u8>) -> Result<(State, Vec<u8>), String> {
        match (step, state) {
            (Step::Hello, State::Idle) => Ok((State::Idle, self.hello()?)),
            (Step::KeygenStart, State::Idle) => self.start(),
            (Step::KeygenReply, State::Keygen(run)) => match run.reply(&body).map_err(why)? {
                Next::Round(run, message) => Ok((State::Keygen(run), message)),
                Next::Certified(message) => Ok((State::Certified, message)),
            },
            (Step::KeygenFinish, State::Certified) => self.finish(body),
            (Step::KeygenConfirm, State::Acknowledged(data)) => self.confirm(&data, &body),
            (Step::Offer, State::Idle) => self.offer(),
            (Step::Commit, State::Offered(o)) => self.commit(o, &body),
            (Step::Reveal, State::Committed(c)) => self.reveal(*c, &body),
            (Step::Sign, State::Revealed(r)) => Ok((State::Idle, self.keyed()?.sign(*r, &body).map_err(why)?)),
            (Step::Flag, State::Revealed(r)) => {
                let (f, bits) = self.keyed()?.flag(*r, &body).map_err(why)?;
                Ok((State::Flagged(Box::new(f)), bits))
            }
            (Step::Respond, State::Flagged(f)) => {
                Ok((State::Idle, self.keyed()?.respond_to(*f, &body).map_err(why)?))
            }
            _ => Err("that step does not come next".into()),
        }
    }

    fn talk(&mut self, mut stream: UnixStream) {
        // A coordinator that falls silent gives way to the next one.
        if stream.set_read_timeout(Some(Duration::from_secs(120))).is_err() {
            return;
        }
        let mut state = State::Idle;
        while let Some((step, body)) = wire::read_request(&mut stream) {
            // Offer, Hello and a new run of key generation begin again from any point, and drop what was there.
            if matches!(step, Step::Offer | Step::Hello | Step::KeygenStart) {
                state = State::Idle;
            }
            let reply = match self.step(std::mem::replace(&mut state, State::Idle), step, body) {
                Ok((next, value)) => {
                    state = next;
                    Ok(value)
                }
                Err(e) => Err(e),
            };
            if wire::write_reply(&mut stream, &reply).is_err() {
                return;
            }
        }
    }

    /// Serves one coordinator after another on the folder's socket, which only its owner can reach.
    pub fn serve(mut self) -> Result<(), String> {
        let _lock = self.store.lock()?;
        let path = self.store.socket();
        // With the lock held, a socket that is still here is left from a process that has ended.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        match &self.signer {
            Some(s) => println!("party {} serves key {}", s.party(), short(s.group().gid())),
            None => println!("waiting to make a key"),
        }
        for stream in listener.incoming() {
            self.talk(stream.map_err(|e| e.to_string())?);
        }
        Ok(())
    }
}
