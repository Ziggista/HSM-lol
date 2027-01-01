//! A new box in the place of a lost one. Any t of the other boxes hold all pieces that the lost one held, and send the new
//! box their seeds under ML-KEM-1024. Nothing here stops the lost box: whoever has it still has its share.
//!
//! What the PC sends to the new box and gets:
//!
//! 1. The PC sends the description of the group as in the making of the key, the number of the lost box (2 bytes), the
//!    last view of the making (64) and the hash of the public data (64). These give the name of the key. The box gives
//!    an ML-KEM key that it makes for this one use.
//! 2. The PC sends one byte. **The person compares the code on all screens and approves.**
//! 3. The PC sends the number of helpers (1 byte), their parcels, and the public data. The box checks the data against
//!    the name of the key and the pieces against their images, and stores its share.
//!
//! What it sends to a helper and gets:
//!
//! 1. The PC sends the number of the lost box (2 bytes) and the new box's ML-KEM key. **The person compares the code on
//!    all screens and approves.** The box gives a parcel: its number (2), a ciphertext, and the seeds that it shares with
//!    the lost box under a pad.
//!
//! The code covers the name of the key, the number and the whole ML-KEM key. That is the only protection against a PC
//! that puts its own box in the place: one parcel too many gives the key to t - 1 boxes that cheat.
//!
//! The parcels are those of Rime's library. There the seeds have public identifiers. In the form used here they have
//! none, so the new box checks the images of the pieces instead.
use crate::hash::hk;
use crate::keygen::{
    add_row, image_of, kem_valid, piece, place_of, publish, short, store, wipe_piece, MLKEM,
};
use crate::link::{Link, Want};
use crate::params::{Row, IDENTITY, IMAGE, K, KEM, L, MOST_HELD, SUITE};
use crate::ring::Poly;
use crate::sets::{has, held, pieces, Parties, Party};
use crate::share::{Share, Short};
use crate::{same, take, xor, Abort, Digest, Job, Key, Show, CODE};
use core::hint::black_box;
use pico2hsm_pqc::mlkem;
use zeroize::Zeroizing;

/// What the screens show when the box with this ML-KEM key is to be party p of the key gid.
pub fn repair_code(gid: &Digest, p: Party, ek: &[u8]) -> [u8; CODE] {
    hk(b"repair/code").part(gid).word(p).part(ek).public()
}

/// The seed of the new box's ML-KEM key (i = 0), or a helper's coins.
fn secret(seed: &Key, gid: &Digest, i: Party, p: Party, ek: &[u8]) -> Zeroizing<Digest> {
    hk(b"repair")
        .part(seed)
        .part(gid)
        .word(i)
        .word(p)
        .part(ek)
        .secret()
}
/// The pieces that i and p both hold.
fn common(t: u16, n: u16, i: Party, p: Party) -> impl Iterator<Item = Parties> + Clone {
    held(t, n, i).filter(move |&c| !has(c, p))
}
/// Puts the pad of a parcel on the seeds, or takes it off.
fn wrap(key: &Key, gid: &Digest, i: Party, p: Party, ct: &[u8], x: &mut [u8]) {
    let ps: Zeroizing<Digest> = hk(b"wrap")
        .part(key)
        .part(gid)
        .word(i)
        .word(p)
        .part(ct)
        .secret();
    let mut pad = Zeroizing::new([0; 32 * MOST_HELD]);
    hk(b"pad")
        .part(&ps[..])
        .stream()
        .squeeze(&mut pad[..x.len()]);
    xor(x, &pad[..]);
}

/// The ciphertext and the seeds under the pad, and their length.
#[inline(never)]
fn parcel(
    share: &Share,
    p: Party,
    ek: &[u8; KEM],
    ct: &mut [u8; KEM],
) -> Result<([u8; 32 * MOST_HELD], usize), Abort> {
    let coins = secret(&share.seed, &share.gid, share.i, p, ek);
    let mut m = Zeroizing::new([0; 32]);
    m.copy_from_slice(&coins[..32]);
    let key = mlkem::encapsulate(MLKEM, ek, &m, ct).map_err(|_| Abort::Nobody)?;
    let (mut x, mut len) = ([0; 32 * MOST_HELD], 0);
    for (c, seed) in held(share.t, share.n, share.i).zip(&share.pieces) {
        if !has(c, p) {
            x[len..len + 32].copy_from_slice(seed);
            len += 32;
        }
    }
    wrap(&key, &share.gid, share.i, p, ct, &mut x[..len]);
    Ok((x, len))
}

/// A helper's side.
pub async fn help(link: &Link, share: Share) -> Result<(), Abort> {
    let p = Party::from_le_bytes(link.array().await);
    let ek: [u8; KEM] = link.array().await;
    if !share.confirmed || share.t == share.n || p == share.i || p < 1 || p > share.n {
        return Err(Abort::Refused);
    }
    if !kem_valid(&ek) {
        return Err(Abort::Malformed);
    }
    let show = Show {
        t: share.t,
        n: share.n,
        party: share.i,
        job: Job::Replace(p),
        code: repair_code(&share.gid, p, &ek),
    };
    if !link.ask(Want::Approval(show)).await {
        return Err(Abort::Refused);
    }
    // A fault in the seeds or the coins could give them away, so the parcel leaves only if it comes out the same twice.
    let (mut ct, mut again) = ([0; KEM], [0; KEM]);
    let (first, len) = parcel(&share, p, &ek, &mut ct)?;
    let (second, _) = parcel(black_box(&share), p, &ek, &mut again)?;
    if !same(&ct, &again) || !same(&first, &second) {
        return Err(Abort::Nobody);
    }
    link.write(&share.i.to_le_bytes()).await;
    link.write(&ct).await;
    link.write(&first[..len]).await;
    Ok(())
}

/// The new box's side. It gives Ok once the share is stored.
pub async fn restore(
    link: &Link,
    mut random: impl FnMut(&mut [u8]),
    space: &mut [u64],
) -> Result<(), Abort> {
    // Step 1.
    let mut share = Share::empty();
    random(&mut share.seed);
    let (row, pid) = describe(link, space).await?;
    let (t, n) = (row.t, row.n);
    let p = Party::from_le_bytes(link.array().await);
    let (view, listed): (Digest, Digest) = (link.array().await, link.array().await);
    if t == n || p < 1 || p > n {
        return Err(Abort::Refused);
    }
    (share.t, share.n, share.i) = (t, n, p);
    share.gid = hk(b"group").part(&pid).part(&view).part(&listed).public();
    let dz = secret(&share.seed, &share.gid, 0, p, &[]);
    let (ek, _) = take::<[u8; KEM]>(space);
    mlkem::public_key(MLKEM, &dz, ek).map_err(|_| Abort::Nobody)?;
    link.write(ek).await;
    let code = repair_code(&share.gid, p, ek);

    // Step 2.
    link.array::<1>().await;
    let show = Show {
        t,
        n,
        party: p,
        job: Job::Replace(p),
        code,
    };
    if !link.ask(Want::Approval(show)).await {
        return Err(Abort::Refused);
    }

    // Step 3.
    let [helpers] = link.array().await;
    if u16::from(helpers) > n {
        return Err(Abort::Malformed);
    }
    let mut found: Parties = 0;
    for _ in 0..helpers {
        open(link, &dz, &mut share, &mut found, space).await?;
    }
    drop(dz);
    if u32::from(found) + 1 != 1 << held(t, n, p).count() {
        return Err(Abort::Refused);
    }
    public(link, row, &listed, &mut share, space).await?;
    short(link, row, &share, space).await?;
    share.pairs_from_pieces();
    // Nobody else has this key, so it can be a new one.
    share.own = *hk(b"repair/own")
        .part(&share.seed)
        .part(&share.gid)
        .secret();
    share.confirmed = true;
    if store(link, &share).await {
        Ok(())
    } else {
        Err(Abort::Refused)
    }
}

/// Reads the description of a group, and gives its row and its hash.
async fn describe(link: &Link, space: &mut [u64]) -> Result<(&'static Row, Digest), Abort> {
    let head: [u8; 5] = link.array().await;
    let [1, SUITE, t, n, len] = head else {
        return Err(Abort::Malformed);
    };
    let row = Row::find(t.into(), n.into()).ok_or(Abort::Malformed)?;
    let mut name = [0; 255];
    let name = &mut name[..usize::from(len)];
    link.read(name).await;
    let mut pid = hk(b"description");
    pid.open(5 + name.len() + IDENTITY * usize::from(n));
    pid.more(&head);
    pid.more(name);
    let (pk, _) = take::<[u8; IDENTITY]>(space);
    for _ in 0..n {
        link.read(pk).await;
        pid.more(pk);
    }
    Ok((row, pid.public()))
}

/// Reads a parcel and keeps its seeds. Two helpers that send different seeds for one piece end the session.
async fn open(
    link: &Link,
    dz: &Digest,
    share: &mut Share,
    found: &mut Parties,
    space: &mut [u64],
) -> Result<(), Abort> {
    let (t, n, p) = (share.t, share.n, share.i);
    let i = Party::from_le_bytes(link.array().await);
    if i < 1 || i > n || i == p {
        return Err(Abort::Malformed);
    }
    let (ct, _) = take::<[u8; KEM]>(space);
    link.read(ct).await;
    let mut x = Zeroizing::new([0; 32 * MOST_HELD]);
    let x = &mut x[..32 * common(t, n, i, p).count()];
    link.read(x).await;
    let key = mlkem::decapsulate(MLKEM, dz, ct).map_err(|_| Abort::Nobody)?;
    wrap(&key, &share.gid, i, p, ct, x);
    for (c, seed) in common(t, n, i, p).zip(x.chunks_exact(32)) {
        let bit = 1 << held(t, n, p).take_while(|&a| a != c).count();
        let place = place_of(share, c);
        if *found & bit != 0 && !same(place, seed) {
            return Err(Abort::Nobody);
        }
        place.copy_from_slice(seed);
        *found |= bit;
    }
    Ok(())
}

/// Reads the public data of the key, checks the pieces against their images, and sets what a share keeps of the data.
async fn public(
    link: &Link,
    row: &Row,
    listed: &Digest,
    share: &mut Share,
    space: &mut [u64],
) -> Result<(), Abort> {
    let n = usize::from(row.n);
    let mut hash = hk(b"public");
    hash.open(96 + 64 * n * (n + 1) / 2 + IMAGE * row.pieces());
    link.read(&mut share.rho).await;
    link.read(&mut share.sid).await;
    hash.more(&share.rho);
    hash.more(&share.sid);
    for _ in 0..n * (n + 1) / 2 {
        hash.more(&link.array::<64>().await);
    }
    let (key, space) = take::<[Poly; K]>(space);
    *key = [[0; 256]; K];
    let mut good = true;
    for c in pieces(row.t, row.n) {
        link.breathe().await;
        let mine = !has(c, share.i);
        if mine {
            let seed = Zeroizing::new(*place_of(share, c));
            piece(&seed, share, c, space)?;
        }
        for (r, key) in key.iter_mut().enumerate() {
            let b: [u8; IMAGE / K] = link.array().await;
            hash.more(&b);
            good &= add_row(&b, key);
            if mine {
                let (e, rest) = take::<Short>(space);
                let mut expected = [0; IMAGE / K];
                image_of(share, r, take::<[Poly; L]>(rest).0, e, &mut expected);
                good &= same(&expected, &b);
            }
        }
    }
    wipe_piece(space);
    // First whether these are the data of the key, so that nothing else shows how the pieces compare.
    if hash.public::<64>() != *listed {
        return Err(Abort::Coordinator);
    }
    if !good {
        return Err(Abort::Nobody);
    }
    publish(share, key);
    Ok(())
}
