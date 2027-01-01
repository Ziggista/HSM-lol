//! A signature by several boxes. The PC puts their values together, and checks the signature before it gives it out.
use crate::talk::{Talk, ask_all};
use pico2hsm_threshold::Parties;
use pico2hsm_threshold::params::PART;
use rime::{Group, Session};

/// One session of the boxes in the set s, in rising order of their numbers. It gives None if every attempt failed by
/// chance, and the boxes then need a new session.
pub fn session(
    boxes: &mut [Box<dyn Talk + Send>],
    g: &Group,
    public: &[u8],
    s: Parties,
    salts: &[[u8; 32]],
    ctx: &[u8],
    msg: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    let bad = |e: rime::Abort| format!("the boxes' values don't fit together: {e:?}");
    let (t, n) = (usize::from(g.row().threshold()), boxes.len());
    if n != t || s.count_ones() as usize != t || ctx.len() > 255 {
        return Err(format!("this key takes {t} boxes"));
    }
    let handles = ask_all(boxes, &vec![vec![]; n])?;
    let (mut c, requests) = Session::begin(g, s, &handles, salts).map_err(bad)?;
    let values = ask_all(boxes, &requests)?;
    c.committed(g, &values).map_err(bad)?;

    let requests = c.reveal(ctx, msg).map_err(bad)?;
    let (head, sums) = (66 + 64 * t, PART * g.row().attempts());
    let sum = &requests[0][head..head + sums];
    let message = [
        &[ctx.len() as u8],
        ctx,
        &(msg.len() as u32).to_le_bytes(),
        msg,
    ]
    .concat();
    let ordered: Vec<_> = requests
        .iter()
        .map(|r| [&r[..head], &message, sum].concat())
        .collect();
    let values = ask_all(boxes, &ordered)?;

    // The library gives Nobody here where no attempt has a choice that passes the filter.
    let requests = match c.revealed(g, &values) {
        Ok(requests) => requests,
        Err(rime::Abort::Nobody | rime::Abort::Refused) => return Ok(None),
        Err(e) => return Err(bad(e)),
    };
    let ordered: Vec<_> = requests.iter().map(|r| [r, public, sum].concat()).collect();
    let values: Vec<_> = ask_all(boxes, &ordered)?
        .into_iter()
        .map(|mut x| {
            let mut bits = x.split_off(x.len().saturating_sub(g.row().attempts().div_ceil(8)));
            bits.append(&mut x);
            bits
        })
        .collect();
    let Some(signature) = c.signed(g, &values).map_err(bad)? else {
        return Ok(None);
    };
    if mldsa::verify(mldsa::Set::MlDsa87, g.public_key(), ctx, msg, &signature) {
        Ok(Some(signature))
    } else {
        Err("the signature does not verify".into())
    }
}
