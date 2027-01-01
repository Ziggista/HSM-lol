//! Making a key on several boxes. The PC carries their messages and holds no secret.
use crate::public;
use crate::talk::{Talk, ask_all};
use pico2hsm_threshold::params::{IDENTITY, IMAGE, KEM, SIGNATURE, SUITE};
use pico2hsm_threshold::sets;
use rime::{Options, Relay, Suite};

/// What the PC keeps of a key. All of it is public but the boxes' encrypted parts, which only their boxes can open.
pub struct Made {
    /// The description of the group, and the data with every box's signature on the key.
    pub description: Vec<u8>,
    pub confirmed: Vec<u8>,
}

fn rime<T>(r: Result<T, rime::Abort>) -> Result<T, String> {
    r.map_err(|e| format!("the boxes' messages don't fit together: {e:?}"))
}

/// Makes a key that t of these boxes can use. The person approves once on each box, after comparing the codes.
/// `show` gets the identifier that the boxes' codes are the start of, before they show them.
pub fn make(
    boxes: &mut [Box<dyn Talk + Send>],
    t: usize,
    name: &[u8],
    show: impl FnOnce(&[u8; 64]),
) -> Result<Made, String> {
    let n = boxes.len();
    let keys = ask_all(boxes, &vec![vec![]; n])?;
    if keys.iter().any(|k| k.len() != IDENTITY) {
        return Err("a box gave an identity key of another length".into());
    }
    let options = Options {
        bound: true,
        wanted: false,
        attempts: 0,
    };
    let description = rime::describe_with(Suite::Masked87, options, t as u8, name, &keys);
    let mut relay = rime(Relay::new(&description))?;
    assert_eq!(description[1], SUITE);

    show(
        &pico2hsm_threshold::hash::hk(b"description")
            .part(&description)
            .public(),
    );
    let first = ask_all(boxes, &vec![description.clone(); n])?;
    let second = ask_all(boxes, &rime(relay.round(&first))?)?;
    let replies = rime(relay.round(&second))?;
    let after = |list: &[u8], each: usize| -> Vec<u8> {
        list.chunks(each)
            .zip(&keys)
            .flat_map(|(x, key)| [x, key].concat())
            .collect()
    };
    let signed = after(&replies[0], KEM + 32 + SIGNATURE);
    let third = ask_all(boxes, &vec![signed; n])?;
    let fourth = ask_all(boxes, &rime(relay.round(&third))?)?;
    let mut replies = rime(relay.round(&fourth))?;
    let images = hidden_images(t as u16, n as u16, &third);
    replies
        .iter_mut()
        .for_each(|r| r.extend_from_slice(&images));
    let (certified, acks): (Vec<_>, Vec<_>) = ask_all(boxes, &replies)?
        .into_iter()
        .map(|mut x| {
            let ack = x.split_off(x.len().saturating_sub(SIGNATURE));
            (x, ack)
        })
        .unzip();
    let data = rime(relay.finish(&certified))?;
    // This checks every signature again, before any box puts its share in use.
    let confirmed = rime(rime::confirm(&description, &data, &acks))?;
    ask_all(boxes, &vec![after(&acks.concat(), SIGNATURE); n])?;
    Ok(Made {
        description,
        confirmed,
    })
}

/// The padded images in the messages of round 3, by piece.
fn hidden_images(t: u16, n: u16, third: &[Vec<u8>]) -> Vec<u8> {
    let mut used = vec![0; third.len()];
    let mut out = Vec::new();
    for c in sets::pieces(t, n) {
        let j = usize::from(sets::dealer(c)) - 1;
        let above = usize::from(n) - j - 1;
        let at = 64 * (2 * above + 2) + IMAGE * used[j];
        out.extend_from_slice(&third[j][at..at + IMAGE]);
        used[j] += 1;
    }
    out
}

const MAGIC: &[u8] = b"pico2hsm M-of-N key 1\n";

impl Made {
    /// The key as a file: a line, the length of the description in 4 bytes, the description, and the rest.
    pub fn encode(&self) -> Vec<u8> {
        let len = (self.description.len() as u32).to_le_bytes();
        [MAGIC, &len, &self.description, &self.confirmed].concat()
    }
    pub fn decode(x: &[u8]) -> Option<Self> {
        let (len, x) = x.strip_prefix(MAGIC)?.split_first_chunk()?;
        let (description, confirmed) = x.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        Some(Self {
            description: description.to_vec(),
            confirmed: confirmed.to_vec(),
        })
    }
    /// What people call the key.
    pub fn name(&self) -> &[u8] {
        &self.description[5..5 + usize::from(self.description[4])]
    }
    /// The group, after a check of everything in the file.
    pub fn group(&self) -> Result<rime::Group, String> {
        rime(rime::check_confirmed(&self.description, &self.confirmed))
    }
    /// The threshold and the number of boxes.
    pub fn size(&self) -> (u16, u16) {
        (self.description[2].into(), self.description[3].into())
    }
    /// The last view of the making of the key, and the public data.
    pub fn record(&self) -> (&[u8], &[u8]) {
        let (t, n) = self.size();
        // The confirmed data begin with a head of 11 bytes and a length, then the description with its length.
        let (view, data) = self.confirmed[15 + 4 + self.description.len()..].split_at(64);
        let ids = 32 * usize::from(n) * (usize::from(n) + 1);
        (view, &data[..96 + ids + IMAGE * sets::pieces(t, n).count()])
    }
    /// The public key and t0, which each box takes in a session.
    pub fn public(&self) -> Vec<u8> {
        let (t, n) = self.size();
        let data = self.record().1;
        let images = data.len() - IMAGE * sets::pieces(t, n).count();
        public::key_and_t0(&data[..32], &data[images..])
    }
}
