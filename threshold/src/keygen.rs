//! One box's side of making a key. No box and no PC ever holds the key: each box deals some of its pieces, and the boxes
//! that should have a piece get its seed under ML-KEM-1024.
//!
//! What the PC sends and gets, for t of n boxes. Lists go by box number.
//!
//! 1. The box draws a seed of its own and gives its identity key (ML-DSA-87, 2,592 bytes).
//! 2. The PC sends the description of the group: a head, a name and the identity keys of all boxes. **The person
//!    compares the code on all screens and approves.** The box gives its entry of round 1, digests of what it will deal.
//! 3. The PC sends all entries of round 1. The box gives an ML-KEM key and a coin under its signature.
//! 4. The PC sends all of those, each with the signer's identity key after it. The box gives tags, identifiers and the
//!    images of its pieces under a pad, then a private message for each higher box.
//! 5. The PC sends the entries of round 3, then the private messages for this box. The box gives the seed of its pad,
//!    under gates that the other boxes open.
//! 6. The PC sends the entries of round 4, then the hidden images again, by piece. The box checks its pieces against the
//!    images and the key check, and gives its encrypted box with its signature. It stores its share, not in use yet, and
//!    gives a signature on the name of the key.
//! 7. The PC sends the signatures of all boxes on the name, each with its identity key. The box puts the share in use.
//!
//! The keys of F that two boxes share come from the deals, as in the library, and the stored share then has others, which
//! hash the seeds of the pieces that both hold ([Share::pairs_from_pieces]).
//!
//! Rime's library takes the same values, without the keys and images that are sent again here. A box keeps digests of
//! what it has to compare, and no image.
use crate::hash::{h, hk, pair_number, Framed, F, ID};
use crate::keccak::Xof;
use crate::link::{Link, Want};
use crate::params::{
    Row, IDENTITY, IMAGE, K, KEM, L, MOST_HELD, MOST_PARTIES, MOST_PIECES, Q, SIGNATURE, SUITE,
};
use crate::ring::{freeze, image_row, ntt, pack, unpack, Poly};
use crate::sets::{dealer, has, held, pieces, sets, Parties, Party};
use crate::share::{add_piece, Share, Short};
use crate::{keycheck, same, shake256, take, xor, Abort, Digest, Job, Key, Show, CODE};
use pico2hsm_pqc::{mldsa, mlkem};
use zeroize::{Zeroize, Zeroizing};

const DSA: mldsa::Set = mldsa::Set::MlDsa87;
pub(crate) const MLKEM: mlkem::Set = mlkem::Set::MlKem1024;

fn identity_seed(seed: &Key) -> Zeroizing<Key> {
    hk(b"identity").part(seed).secret()
}
/// A signature under the identity key of a seed, in one of the contexts of key generation.
#[inline(never)]
fn identity_sign(
    seed: &Key,
    context: &[u8],
    msg: &Digest,
    rnd: &Key,
    out: &mut [u8],
) -> Result<(), Abort> {
    mldsa::sign(
        DSA,
        &identity_seed(seed),
        mldsa::Message::Pure { msg, ctx: context },
        rnd,
        out,
    )
    .map_err(|_| Abort::Nobody)
}
#[inline(never)]
fn identity_verify(pk: &[u8], context: &[u8], msg: &Digest, sig: &[u8]) -> bool {
    mldsa::verify(DSA, pk, mldsa::Message::Pure { msg, ctx: context }, sig)
}
/// Whether at most 96 coefficients of t1 in an identity key are 0 or 1023. Anyone signs under a key whose bytes are all
/// 0 or all 255, and a key from key generation fails this with a chance under 2^-83.
fn filled(pk: &[u8]) -> bool {
    let (mut p, mut ends) = ([0; 256], 0);
    for b in pk[32..].chunks_exact(320) {
        unpack(b, 10, &mut p);
        ends += p.iter().filter(|&&x| x == 0 || x == 1023).count();
    }
    ends <= 96
}
/// The checks on an encapsulation key: those of FIPS 203, and that no block of 32 coefficients is zero.
pub(crate) fn kem_valid(ek: &[u8]) -> bool {
    ek[..KEM - 32].chunks(48).all(|b| b.iter().any(|&x| x != 0))
        && mlkem::check_public_key(MLKEM, ek).is_ok()
}

/// What the description of a group says, and digests of the identity keys in it.
struct Group {
    row: &'static Row,
    i: Party,
    pid: Digest,
    keys: [Digest; MOST_PARTIES],
}

fn entry_digest(entry: &[u8]) -> Digest {
    hk(b"entry").part(entry).public()
}
/// The view after a round: the hash of the view before and of all entries.
fn view(before: &Digest, round: u16, entries: &[Digest]) -> Digest {
    hk(b"view")
        .part(before)
        .word(round)
        .part(entries.as_flattened())
        .part(&[])
        .public()
}

/// What a box holds through a run.
struct Run<'a> {
    g: &'a Group,
    seed: &'a Key,
    root: Zeroizing<Digest>,
    role: Zeroizing<Digest>,
}
impl Run<'_> {
    fn draw(&self, view: &Digest, name: &[u8]) -> Framed {
        hk(b"draw").part(&self.root[..]).part(view).part(name)
    }
    fn deal(&self, name: &[u8], x: &[u8]) -> Framed {
        h(b"dkg/draw").part(&self.role[..]).part(name).part(x)
    }
    /// The pieces that party i deals, and those of them whose seeds it sends to j.
    fn dealt(&self, i: Party) -> impl Iterator<Item = Parties> + Clone {
        pieces(self.g.row.t, self.g.row.n).filter(move |&c| dealer(c) == i)
    }
    fn sent(&self, i: Party, j: Party) -> impl Iterator<Item = Parties> + Clone {
        self.dealt(i).filter(move |&c| !has(c, j))
    }
    fn dealt_seed(&self, c: Parties) -> Zeroizing<Key> {
        self.deal(b"seed", &c.to_le_bytes()).secret()
    }
    /// The seeds that this party deals to j, and how many.
    fn deal_to(&self, j: Party) -> (Zeroizing<[Key; MOST_HELD]>, usize) {
        let mut out = Zeroizing::new([[0; 32]; MOST_HELD]);
        let mut n = 0;
        for c in self.sent(self.g.i, j) {
            out[n] = *self.dealt_seed(c);
            n += 1;
        }
        (out, n)
    }
    fn deal_digest(&self, i: Party, j: Party, deal: &[u8]) -> Digest {
        h(b"dkg/deal")
            .part(&self.g.pid)
            .word(i)
            .word(j)
            .part(deal)
            .public()
    }
    fn coin(&self) -> Zeroizing<Key> {
        self.deal(b"coin", &[0, 0]).secret()
    }
    fn coin_digest(&self, j: Party, coin: &[u8]) -> Digest {
        h(b"dkg/coin").part(&self.g.pid).word(j).part(coin).public()
    }
    /// The seed that opens the images of this party.
    fn opening(&self, view: &Digest) -> Zeroizing<[u8; 48]> {
        self.deal(b"opening", view).secret()
    }
    fn image_pad(&self, view: &Digest, j: Party, opening: &[u8]) -> crate::keccak::Stream {
        h(b"dkg/image").part(view).word(j).part(opening).stream()
    }
    /// The parties above this one.
    fn higher(&self) -> core::ops::RangeInclusive<Party> {
        self.g.i + 1..=self.g.row.n
    }
}

/// What two parties share after round 3: the secret of the pair, from which the key of F and the gates come.
fn pair_secret(key: &Key, view: &Digest, i: Party, j: Party, ct: &[u8]) -> Zeroizing<Digest> {
    hk(b"pair")
        .part(key)
        .part(view)
        .word(i)
        .word(j)
        .part(ct)
        .secret()
}
fn pair_key(ps: &Digest) -> Zeroizing<Key> {
    let given: Zeroizing<Digest> = hk(b"give").part(ps).secret();
    h(b"dkg/pairkey").part(&given[..]).secret()
}
fn pair_gate(ps: &Digest, view: &Digest) -> Zeroizing<[u8; 48]> {
    hk(b"open").part(ps).part(view).secret()
}
/// The public identifier of a key of F.
fn key_id(key: &Key, sid: &Digest, i: Party, j: Party) -> Digest {
    let label = h(b"id").part(sid).public();
    let mut out = [0; 64];
    F::new(key, ID, &label).block(pair_number(i, j), &mut out);
    out
}

/// A writer that also hashes an entry of a length that is known before.
struct Entry<'a> {
    link: &'a Link,
    hash: Framed,
}
impl<'a> Entry<'a> {
    fn new(link: &'a Link, len: usize) -> Self {
        let mut hash = hk(b"entry");
        hash.open(len);
        Self { link, hash }
    }
    async fn write(&mut self, x: &[u8]) {
        self.hash.more(x);
        self.link.write(x).await;
    }
    async fn read<const N: usize>(&mut self) -> [u8; N] {
        let x = self.link.array().await;
        self.hash.more(&x);
        x
    }
}
/// Bytes of an entry of round 3.
fn third_len(g: &Group, j: Party, dealt: usize) -> usize {
    let above = usize::from(g.row.n - j);
    64 * above + 64 * (above + 1) + 64 * dealt.min(1) + IMAGE * dealt
}

/// Runs the making of a key, and gives Ok once the share is stored and in use.
pub async fn keygen(
    link: &Link,
    mut random: impl FnMut(&mut [u8]),
    space: &mut [u64],
) -> Result<(), Abort> {
    // Step 1. A seed serves one run, so a run that ended early leaves nothing that the next one could repeat.
    let mut seed = Zeroizing::new([0; 32]);
    random(&mut seed[..]);
    let (a, _) = take::<[u8; IDENTITY]>(space);
    mldsa::public_key(DSA, &identity_seed(&seed), a).map_err(|_| Abort::Nobody)?;
    let mine = shake256(a);
    link.write(a).await;

    // Step 2.
    let (g, code) = describe(link, &mine, space).await?;
    let row = g.row;
    let (n, me) = (row.n, g.i);
    let count = usize::from(n);
    let show = Show {
        t: row.t,
        n,
        party: me,
        job: Job::Make,
        code,
    };
    if !link.ask(Want::Approval(show)).await {
        return Err(Abort::Refused);
    }
    let mut fresh = Zeroizing::new([0; 32]);
    random(&mut fresh[..]);
    let root = hk(b"run")
        .part(&seed[..])
        .part(&g.pid)
        .part(&fresh[..])
        .secret();
    let mut run = Run {
        g: &g,
        seed: &seed,
        root,
        role: Zeroizing::new([0; 64]),
    };
    run.role = run.draw(&g.pid, b"role").secret();
    let mut entry = Entry::new(link, 96 + 64 * usize::from(n - me));
    entry
        .write(&run.draw(&g.pid, b"nonce").public::<32>())
        .await;
    entry.write(&run.coin_digest(me, &run.coin()[..])).await;
    for j in run.higher() {
        let (deal, m) = run.deal_to(j);
        entry
            .write(&run.deal_digest(me, j, deal[..m].as_flattened()))
            .await;
    }
    let mine: Digest = entry.hash.public();

    // Step 3: the digests of round 1, among them those of the deals to this party.
    let (mut coins, mut deals) = ([[0; 64]; MOST_PARTIES], [[0; 64]; MOST_PARTIES]);
    let mut entries = [[0; 64]; MOST_PARTIES];
    for j in 1..=n {
        let mut entry = Entry::new(link, 96 + 64 * usize::from(n - j));
        entry.read::<32>().await;
        coins[usize::from(j) - 1] = entry.read().await;
        for l in j + 1..=n {
            let digest: Digest = entry.read().await;
            if l == me {
                deals[usize::from(j) - 1] = digest;
            }
            // A deal with no seed must have the digest of nothing.
            if run.sent(j, l).next().is_none() && digest != run.deal_digest(j, l, &[]) {
                return Err(Abort::Nobody);
            }
        }
        entries[usize::from(j) - 1] = entry.hash.public();
    }
    own(&entries, me, &mine)?;
    let first = view(&g.pid, 1, &entries[..count]);
    let (mine, dz) = second(link, &run, &first, space).await?;

    // Step 4: the keys of ML-KEM of the higher parties, and the coins.
    let (eks, rest) = take::<[[u8; KEM]; MOST_PARTIES]>(space);
    let mut toss = h(b"dkg/rho").part(&first);
    toss.open(32 * count);
    for j in 1..=n {
        let at = usize::from(j) - 1;
        entries[at] = signed(link, &g, &first, j, &mine, rest).await?;
        let entry = &take::<[u8; KEM + 32]>(rest).0[..];
        // The signature covers the entry and the digest of its coin, so the last two tests name the party.
        if !kem_valid(&entry[..KEM]) || run.coin_digest(j, &entry[KEM..]) != coins[at] {
            return Err(Abort::Party(j));
        }
        eks[at].copy_from_slice(&entry[..KEM]);
        toss.more(&entry[KEM..]);
    }
    let both: [u8; 96] = toss.public();
    let (mut rho, mut sid) = ([0; 32], [0; 64]);
    rho.copy_from_slice(&both[..32]);
    sid.copy_from_slice(&both[32..]);
    let seconds = view(&first, 2, &entries[..count]);
    let mut share = Share::empty();
    (share.t, share.n, share.i) = (row.t, n, me);
    (share.seed, share.rho, share.sid) = (*seed, rho, sid);
    let mut secrets = Zeroizing::new([[0; 64]; MOST_PARTIES]);
    let root = run.deal(b"root", &[0, 0]).secret::<32>();
    share
        .own
        .copy_from_slice(&h(b"root/key").part(&root[..]).secret::<64>()[..32]);
    let mine = third(link, &run, &seconds, eks, &mut share, &mut secrets, rest).await?;

    // Step 5: what all list, then what is for this party alone. The public data of the key begin with rho, sid and the
    // identifiers.
    let mut public = hk(b"public");
    public.open(96 + 64 * count * (count + 1) / 2 + IMAGE * row.pieces());
    public.more(&rho);
    public.more(&sid);
    let hidden = thirds(link, &run, &mut entries, &mut public).await;
    own(&entries, me, &mine)?;
    for m in 0..usize::from(me) - 1 {
        private(
            link,
            &run,
            &seconds,
            &dz,
            m,
            &hidden,
            &deals[m],
            &mut share,
            &mut secrets,
            rest,
        )
        .await?;
    }
    drop(dz);
    let third = view(&seconds, 3, &entries[..count]);
    let mine = fourth(link, &run, &seconds, &third, &secrets).await;

    // Step 6.
    let openings = openings(link, &g, &mut entries).await;
    own(&entries, me, &mine)?;
    let fourth = view(&third, 4, &entries[..count]);
    own_seeds(&run, &mut share);
    let public = images(
        link, &run, &seconds, &openings, &hidden, public, &mut share, space,
    )
    .await?;
    share.gid = hk(b"group")
        .part(&g.pid)
        .part(&fourth)
        .part(&public)
        .public();
    short(link, row, &share, space).await?;
    certify(link, &run, &fourth, &root, &share, space).await?;
    // From here on the keys of the pairs follow from the pieces, so that a new box can have them too.
    share.pairs_from_pieces();
    if !store(link, &share).await {
        return Err(Abort::Refused);
    }
    random(&mut fresh[..]);
    let (sig, rest) = take::<[u8; SIGNATURE]>(space);
    identity_sign(&seed, b"rime/keygen/ack", &share.gid, &fresh, sig)?;
    link.write(sig).await;

    // Step 7: a key is in use only when every box has stored its share.
    let (pk, _) = take::<[u8; IDENTITY]>(rest);
    for key in &g.keys[..count] {
        link.read(sig).await;
        link.read(pk).await;
        if shake256(pk) != *key || !identity_verify(pk, b"rime/keygen/ack", &share.gid, sig) {
            return Err(Abort::Nobody);
        }
    }
    share.confirmed = true;
    if store(link, &share).await {
        Ok(())
    } else {
        Err(Abort::Refused)
    }
}

/// The key check of the share for each signer set that holds its party.
pub(crate) async fn short(
    link: &Link,
    row: &Row,
    share: &Share,
    space: &mut [u64],
) -> Result<(), Abort> {
    for s in sets(row.n, row.t).filter(|&s| has(s, share.i)) {
        link.breathe().await;
        let (x, _) = take::<Short>(space);
        let fine = share.scaled(s, x).map(|()| keycheck::passes(row, x));
        x.as_flattened_mut().zeroize();
        if !fine? {
            return Err(Abort::KeyCheck);
        }
    }
    Ok(())
}
pub(crate) async fn store(link: &Link, share: &Share) -> bool {
    link.record(share);
    link.ask(Want::Record).await
}
/// Whether the PC listed this party's own entry unchanged.
fn own(entries: &[Digest; MOST_PARTIES], me: Party, mine: &Digest) -> Result<(), Abort> {
    if same(&entries[usize::from(me) - 1], mine) {
        Ok(())
    } else {
        Err(Abort::Coordinator)
    }
}

/// Reads the description of a group, and gives its code.
async fn describe(
    link: &Link,
    mine: &Digest,
    space: &mut [u64],
) -> Result<(Group, [u8; CODE]), Abort> {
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
    let mut g = Group {
        row,
        i: 0,
        pid: [0; 64],
        keys: [[0; 64]; MOST_PARTIES],
    };
    for j in 0..usize::from(n) {
        let (pk, _) = take::<[u8; IDENTITY]>(space);
        link.read(pk).await;
        pid.more(pk);
        let key = shake256(pk);
        if g.keys[..j].contains(&key) || !filled(pk) {
            return Err(Abort::Malformed);
        }
        if same(&key, mine) {
            g.i = j as Party + 1;
        }
        g.keys[j] = key;
    }
    if g.i == 0 {
        return Err(Abort::Refused);
    }
    g.pid = pid.public();
    let mut code = [0; CODE];
    code.copy_from_slice(&g.pid[..CODE]);
    Ok((g, code))
}

/// Gives the signed entry of round 2. It returns the digest of the entry and the seed of the ML-KEM key.
async fn second(
    link: &Link,
    run: &Run<'_>,
    view: &Digest,
    space: &mut [u64],
) -> Result<(Digest, Zeroizing<Digest>), Abort> {
    let dz: Zeroizing<Digest> = run.draw(view, b"kem").secret();
    let (entry, rest) = take::<[u8; KEM + 32]>(space);
    let (sig, _) = take::<[u8; SIGNATURE]>(rest);
    mlkem::public_key(MLKEM, &dz, &mut entry[..KEM]).map_err(|_| Abort::Nobody)?;
    entry[KEM..].copy_from_slice(&run.coin()[..]);
    let digest = entry_digest(entry);
    let msg = hk(b"round")
        .part(view)
        .word(2)
        .word(run.g.i)
        .part(&digest)
        .public();
    identity_sign(
        run.seed,
        b"rime/keygen/round",
        &msg,
        &run.draw(view, b"sig").secret(),
        sig,
    )?;
    link.write(entry).await;
    link.write(sig).await;
    Ok((digest, dz))
}
/// Reads the entry of party j in round 2 to the start of the space, and tests its signature.
async fn signed(
    link: &Link,
    g: &Group,
    view: &Digest,
    j: Party,
    mine: &Digest,
    space: &mut [u64],
) -> Result<Digest, Abort> {
    let (entry, rest) = take::<[u8; KEM + 32]>(space);
    let (sig, rest) = take::<[u8; SIGNATURE]>(rest);
    let (pk, _) = take::<[u8; IDENTITY]>(rest);
    link.read(entry).await;
    link.read(sig).await;
    link.read(pk).await;
    let digest = entry_digest(entry);
    if j == g.i && !same(&digest, mine) {
        return Err(Abort::Coordinator);
    }
    let msg = hk(b"round")
        .part(view)
        .word(2)
        .word(j)
        .part(&digest)
        .public();
    if shake256(pk) == g.keys[usize::from(j) - 1]
        && identity_verify(pk, b"rime/keygen/round", &msg, sig)
    {
        Ok(digest)
    } else {
        Err(Abort::Nobody)
    }
}

/// The ciphertext for party j above this one, and the secret that the pair then shares.
#[inline(never)]
fn encapsulate(
    run: &Run<'_>,
    view: &Digest,
    j: Party,
    ek: &[u8; KEM],
    ct: &mut [u8; KEM],
) -> Result<Zeroizing<Digest>, Abort> {
    let coins: Zeroizing<Key> = run.draw(view, b"m").word(j).part(ek).secret();
    let key = mlkem::encapsulate(MLKEM, ek, &coins, ct).map_err(|_| Abort::Nobody)?;
    Ok(pair_secret(&key, view, run.g.i, j, ct))
}
/// The deal to party j under the pad of the pair, and its length.
fn padded_deal(run: &Run<'_>, j: Party, ps: &Digest) -> ([u8; 32 * MOST_HELD], usize) {
    let (deal, m) = run.deal_to(j);
    let mut x = [0; 32 * MOST_HELD];
    hk(b"pad").part(ps).stream().squeeze(&mut x[..32 * m]);
    xor(&mut x, deal[..m].as_flattened());
    (x, 32 * m)
}
fn tag(ps: &Digest, x: &[u8]) -> Digest {
    hk(b"tag").part(ps).part(x).public()
}

/// Gives the message of round 3, and keeps the keys and secrets with the higher parties.
async fn third(
    link: &Link,
    run: &Run<'_>,
    view: &Digest,
    eks: &[[u8; KEM]; MOST_PARTIES],
    share: &mut Share,
    secrets: &mut [Digest; MOST_PARTIES],
    space: &mut [u64],
) -> Result<Digest, Abort> {
    let me = run.g.i;
    let (ct, space) = take::<[u8; KEM]>(space);
    let dealt = run.dealt(me).count();
    let mut entry = Entry::new(link, third_len(run.g, me, dealt));
    for j in run.higher() {
        let at = usize::from(j) - 1;
        let ps = encapsulate(run, view, j, &eks[at], ct)?;
        let (x, len) = padded_deal(run, j, &ps);
        entry.write(&tag(&ps, &x[..len])).await;
        share.pairs[at] = *pair_key(&ps);
        secrets[at] = *ps;
    }
    entry.write(&key_id(&share.own, &share.sid, me, me)).await;
    for j in run.higher() {
        entry.write(&key_id(share.pair(j), &share.sid, me, j)).await;
    }
    if dealt > 0 {
        let mut pad = run.image_pad(view, me, &run.opening(view)[..]);
        let mut zeros = [0; 64];
        pad.squeeze(&mut zeros);
        entry.write(&zeros).await;
        for c in run.dealt(me) {
            link.breathe().await;
            let (e, hat) = piece(&run.dealt_seed(c), share, c, space)?;
            for r in 0..K {
                let mut out = [0; IMAGE / K];
                image_of(share, r, hat, e, &mut out);
                let mut p = [0; IMAGE / K];
                pad.squeeze(&mut p);
                xor(&mut out, &p);
                entry.write(&out).await;
            }
        }
        wipe_piece(space);
    }
    let digest = entry.hash.public();
    for j in run.higher() {
        let ps = encapsulate(run, view, j, &eks[usize::from(j) - 1], ct)?;
        let (x, len) = padded_deal(run, j, &ps);
        link.write(ct).await;
        link.write(&x[..len]).await;
    }
    Ok(digest)
}
/// The piece of c in the space, and the transforms of its first part.
#[inline(never)]
pub(crate) fn piece<'a>(
    seed: &Key,
    share: &Share,
    c: Parties,
    space: &'a mut [u64],
) -> Result<(&'a Short, &'a [Poly; L]), Abort> {
    let (e, space) = take::<Short>(space);
    let (hat, _) = take::<[Poly; L]>(space);
    *e = [[0; 256]; L + K];
    if !add_piece(1, seed, &share.sid, c, e) {
        return Err(Abort::Nobody);
    }
    for (p, e) in hat.iter_mut().zip(e.iter()) {
        p.iter_mut().zip(e).for_each(|(p, e)| *p = i32::from(*e));
        ntt(p);
    }
    Ok((e, hat))
}
pub(crate) fn wipe_piece(space: &mut [u64]) {
    let (e, space) = take::<Short>(space);
    e.as_flattened_mut().zeroize();
    take::<[Poly; L]>(space).0.as_flattened_mut().zeroize();
}
/// Row r of the image of a piece, packed.
#[inline(never)]
pub(crate) fn image_of(
    share: &Share,
    r: usize,
    hat: &[Poly; L],
    e: &Short,
    out: &mut [u8; IMAGE / K],
) {
    let (mut two, mut w) = (Zeroizing::new([0; 256]), [0; 256]);
    // A piece in the form of a share has its second part times 4.
    two.iter_mut()
        .zip(&e[L + r])
        .for_each(|(o, x)| *o = i32::from(*x) >> 2);
    image_row(&share.rho, r, hat, &two, &mut w);
    pack(&w, 23, out);
}

/// What a box keeps of the entries of round 3.
struct Hidden {
    /// The tags and identifiers that the lower parties list for this one.
    tags: [Digest; MOST_PARTIES],
    ids: [Digest; MOST_PARTIES],
    /// The padded zeros of each dealer, and the digest of each padded image in the order of the pieces.
    zeros: [Digest; MOST_PARTIES],
    images: [Digest; MOST_PIECES],
}
/// Reads the entries of round 3, and gives the identifiers to the hash of the public data.
async fn thirds(
    link: &Link,
    run: &Run<'_>,
    entries: &mut [Digest; MOST_PARTIES],
    public: &mut Framed,
) -> Hidden {
    let mut x = Hidden {
        tags: [[0; 64]; MOST_PARTIES],
        ids: [[0; 64]; MOST_PARTIES],
        zeros: [[0; 64]; MOST_PARTIES],
        images: [[0; 64]; MOST_PIECES],
    };
    for j in 1..=run.g.row.n {
        let at = usize::from(j) - 1;
        let dealt = run.dealt(j).count();
        let mut entry = Entry::new(link, third_len(run.g, j, dealt));
        for l in j + 1..=run.g.row.n {
            let tag = entry.read().await;
            if l == run.g.i {
                x.tags[at] = tag;
            }
        }
        for l in j..=run.g.row.n {
            let id: Digest = entry.read().await;
            public.more(&id);
            if l == run.g.i {
                x.ids[at] = id;
            }
        }
        if dealt > 0 {
            x.zeros[at] = entry.read().await;
        }
        for (m, _) in pieces(run.g.row.t, run.g.row.n)
            .enumerate()
            .filter(|(_, c)| dealer(*c) == j)
        {
            let mut hash = Xof::shake256();
            for _ in 0..IMAGE / 184 {
                hash.absorb(&entry.read::<184>().await);
            }
            x.images[m] = hash.digest();
        }
        entries[at] = entry.hash.public();
    }
    x
}

/// Reads the private message of the lower party m + 1, and keeps its deal and the key of the pair.
#[allow(clippy::too_many_arguments)]
async fn private(
    link: &Link,
    run: &Run<'_>,
    view: &Digest,
    dz: &Digest,
    m: usize,
    hidden: &Hidden,
    listed: &Digest,
    share: &mut Share,
    secrets: &mut [Digest; MOST_PARTIES],
    space: &mut [u64],
) -> Result<(), Abort> {
    let (j, me) = (m as Party + 1, run.g.i);
    let (ct, _) = take::<[u8; KEM]>(space);
    link.read(ct).await;
    let mut x = Zeroizing::new([0; 32 * MOST_HELD]);
    let x = &mut x[..32 * run.sent(j, me).count()];
    link.read(x).await;
    let key = mlkem::decapsulate(MLKEM, dz, ct).map_err(|_| Abort::Nobody)?;
    let ps = pair_secret(&key, view, j, me, ct);
    let good = same(&hidden.tags[m], &tag(&ps, x));
    let mut pad = Zeroizing::new([0; 32 * MOST_HELD]);
    hk(b"pad")
        .part(&ps[..])
        .stream()
        .squeeze(&mut pad[..x.len()]);
    xor(x, &pad[..]);
    share.pairs[m] = *pair_key(&ps);
    secrets[m] = *ps;
    let id = key_id(&share.pairs[m], &share.sid, me, j);
    if !good || !same(listed, &run.deal_digest(j, me, x)) || !same(&id, &hidden.ids[m]) {
        return Err(Abort::Nobody);
    }
    for (c, seed) in run.sent(j, me).zip(x.chunks_exact(32)) {
        place_of(share, c).copy_from_slice(seed);
    }
    Ok(())
}
/// Where a share keeps the seed of a piece that it holds.
pub(crate) fn place_of(share: &mut Share, c: Parties) -> &mut Key {
    let at = held(share.t, share.n, share.i)
        .take_while(|&x| x != c)
        .count();
    &mut share.pieces[at]
}
fn own_seeds(run: &Run<'_>, share: &mut Share) {
    for c in run.dealt(run.g.i) {
        *place_of(share, c) = *run.dealt_seed(c);
    }
}

/// Gives the entry of round 4: the opening under the gates of all higher parties, then the gates for the dealers below.
async fn fourth(
    link: &Link,
    run: &Run<'_>,
    seconds: &Digest,
    view: &Digest,
    secrets: &[Digest; MOST_PARTIES],
) -> Digest {
    let g = run.g;
    let (deals, below) = (usize::from(g.i <= g.row.t), (g.i - 1).min(g.row.t));
    let mut entry = Entry::new(link, 48 * (deals + usize::from(below)));
    if deals > 0 {
        let mut opening = run.opening(seconds);
        for j in run.higher() {
            xor(
                &mut opening[..],
                &pair_gate(&secrets[usize::from(j) - 1], view)[..],
            );
        }
        entry.write(&opening[..]).await;
    }
    for j in 0..usize::from(below) {
        entry.write(&pair_gate(&secrets[j], view)[..]).await;
    }
    entry.hash.public()
}
/// Reads the entries of round 4, and takes the gates off the openings.
async fn openings(
    link: &Link,
    g: &Group,
    entries: &mut [Digest; MOST_PARTIES],
) -> [[u8; 48]; MOST_PARTIES] {
    let mut out = [[0; 48]; MOST_PARTIES];
    for l in 1..=g.row.n {
        let (deals, below) = (l <= g.row.t, usize::from((l - 1).min(g.row.t)));
        let mut entry = Entry::new(link, 48 * (usize::from(deals) + below));
        if deals {
            xor(&mut out[usize::from(l) - 1], &entry.read::<48>().await);
        }
        for opening in &mut out[..below] {
            xor(opening, &entry.read::<48>().await);
        }
        entries[usize::from(l) - 1] = entry.hash.public();
    }
    out
}

/// Reads the hidden images again, by piece, and opens them. It checks those that this party holds a piece of, sets what
/// the share keeps of the public key, and gives the hash of the public data.
#[allow(clippy::too_many_arguments)]
async fn images(
    link: &Link,
    run: &Run<'_>,
    view: &Digest,
    openings: &[[u8; 48]; MOST_PARTIES],
    hidden: &Hidden,
    mut public: Framed,
    share: &mut Share,
    space: &mut [u64],
) -> Result<Digest, Abort> {
    let (key, space) = take::<[Poly; K]>(space);
    *key = [[0; 256]; K];
    let row = run.g.row;
    for j in 1..=row.t {
        let at = usize::from(j) - 1;
        let mut zeros = [0; 64];
        run.image_pad(view, j, &openings[at]).squeeze(&mut zeros);
        if zeros != hidden.zeros[at] {
            return Err(Abort::Nobody);
        }
    }
    for (m, c) in pieces(row.t, row.n).enumerate() {
        link.breathe().await;
        let j = dealer(c);
        let mut pad = run.image_pad(view, j, &openings[usize::from(j) - 1]);
        let mut p = [0; IMAGE / K];
        // The pad starts with the zeros, and goes on through the dealer's images in order.
        pad.squeeze(&mut p[..64]);
        for _ in 0..K * run.dealt(j).take_while(|&x| x != c).count() {
            pad.squeeze(&mut p);
        }
        let mine = !has(c, share.i);
        let mut hash = Xof::shake256();
        let mut good = true;
        if mine {
            let seed = Zeroizing::new(*place_of(share, c));
            piece(&seed, share, c, space)?;
        }
        for (r, key) in key.iter_mut().enumerate() {
            let mut b: [u8; IMAGE / K] = link.array().await;
            hash.absorb(&b);
            pad.squeeze(&mut p);
            xor(&mut b, &p);
            public.more(&b);
            good &= add_row(&b, key);
            if mine {
                let (e, rest) = take::<Short>(space);
                let mut expected = [0; IMAGE / K];
                image_of(share, r, take(rest).0, e, &mut expected);
                good &= same(&expected, &b);
            }
        }
        if hash.digest::<64>() != hidden.images[m] {
            return Err(Abort::Coordinator);
        }
        if !good {
            return Err(Abort::Nobody);
        }
    }
    wipe_piece(space);
    publish(share, key);
    Ok(public.public())
}
/// Adds a packed row to a row of the key, and says whether its values are below q.
#[inline(never)]
pub(crate) fn add_row(b: &[u8; IMAGE / K], key: &mut Poly) -> bool {
    let mut w = [0; 256];
    unpack(b, 23, &mut w);
    for (k, w) in key.iter_mut().zip(&w) {
        *k = freeze(*k + w);
    }
    w.iter().all(|&x| x < Q)
}
/// Sets the hashes of the public key and of t0 from the key t.
#[inline(never)]
pub(crate) fn publish(share: &mut Share, key: &mut [Poly; K]) {
    let mut all = Xof::shake256();
    all.absorb(&share.rho);
    let mut b = [0; 416];
    for p in key.iter_mut() {
        let mut high = [0; 256];
        for (x, high) in p.iter_mut().zip(&mut high) {
            // Power2Round of FIPS 204, with t0 stored as 2^12 - t0.
            *high = (*x + 4095) >> 13;
            *x = 4096 - (*x - (*high << 13));
        }
        pack(&high, 10, &mut b[..320]);
        all.absorb(&b[..320]);
    }
    share.tr = all.clone().digest();
    for p in key.iter() {
        pack(p, 13, &mut b);
        all.absorb(&b);
    }
    share.public = all.digest();
}

/// Gives the box: what the share holds, encrypted under the seed as Rime's library does, and a signature on it. The PC's
/// file of the key needs the signature. Only this box could open the box, and it has no need to.
async fn certify(
    link: &Link,
    run: &Run<'_>,
    view: &Digest,
    root: &Key,
    share: &Share,
    space: &mut [u64],
) -> Result<(), Abort> {
    const MOST: usize = 32 * (MOST_PARTIES + MOST_HELD);
    let g = run.g;
    let mut boxed = Zeroizing::new([0; MOST + 64]);
    let n = usize::from(g.row.n);
    let len = 32 * (n + held(g.row.t, g.row.n, g.i).count());
    let (keys, seeds) = boxed[..len].split_at_mut(32 * n);
    keys[..32].copy_from_slice(root);
    for (out, j) in keys[32..]
        .chunks_exact_mut(32)
        .zip((1..=g.row.n).filter(|&j| j != g.i))
    {
        out.copy_from_slice(share.pair(j));
    }
    seeds.copy_from_slice(&share.pieces.as_flattened()[..seeds.len()]);
    let mac = hk(b"mac")
        .part(run.seed)
        .part(&share.gid)
        .word(g.i)
        .part(&boxed[..len])
        .public::<64>();
    let mut pad = Zeroizing::new([0; MOST]);
    hk(b"box")
        .part(run.seed)
        .part(&mac)
        .stream()
        .squeeze(&mut pad[..len]);
    xor(&mut boxed[..len], &pad[..]);
    boxed[len..len + 64].copy_from_slice(&mac);
    let msg = hk(b"certify")
        .part(&share.gid)
        .word(g.i)
        .part(&boxed[..len + 64])
        .public();
    let (sig, _) = take::<[u8; SIGNATURE]>(space);
    identity_sign(
        run.seed,
        b"rime/keygen/certify",
        &msg,
        &run.draw(view, b"sig").secret(),
        sig,
    )?;
    link.write(&boxed[..len + 64]).await;
    link.write(sig).await;
    Ok(())
}
