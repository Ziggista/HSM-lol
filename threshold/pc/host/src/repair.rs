//! A new box in the place of a lost one. The PC carries the messages and holds no secret.
use crate::make::Made;
use crate::talk::{Talk, ask_all};
use pico2hsm_threshold::hash::hk;
use pico2hsm_threshold::params::KEM;
use pico2hsm_threshold::{CODE, Party, repair_code};

/// Makes the first of these boxes party p of the key, with the help of the others. The person approves once on each,
/// after comparing the codes, which `show` gets before.
pub fn repair(
    boxes: &mut [Box<dyn Talk + Send>],
    key: &Made,
    p: Party,
    show: impl FnOnce(&[u8; CODE]),
) -> Result<(), String> {
    let group = key.group()?;
    let (view, public) = key.record();
    let listed: [u8; 64] = hk(b"public").part(public).public();
    let start = [&key.description, &p.to_le_bytes()[..], view, &listed].concat();
    let (new, helpers) = boxes.split_at_mut(1);
    let ek = new[0]
        .ask(&start)
        .map_err(|e| format!("the new box: {e}"))?;
    if ek.len() != KEM {
        return Err("the new box gave a key of another length".into());
    }
    show(&repair_code(group.gid(), p, &ek));
    let mut asked = vec![[&p.to_le_bytes()[..], &ek].concat(); helpers.len() + 1];
    asked[0] = vec![1];
    let parcels = ask_all(boxes, &asked)?;
    let count = [(boxes.len() - 1) as u8];
    let last = [&count[..], &parcels[1..].concat(), public].concat();
    boxes[0]
        .ask(&last)
        .map_err(|e| format!("the new box: {e}"))?;
    Ok(())
}
