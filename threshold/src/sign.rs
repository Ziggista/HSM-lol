//! One signer's side of a session.
//!
//! What the PC sends and gets, in order, for t signers and K attempts:
//!
//! 1. The box gives the handle of its next state (64 bytes).
//! 2. The PC sends the handle, a salt (32), the signer set (2) and the handles of all signers (64 t). The box gives the
//!    digest of its pad (64), K padded commitments (2,560 each) and its next handle (64).
//! 3. The PC sends the handle, the signer set, the digests of all signers, the context with its length (1), the message
//!    with its length (4), and the K sums. **The person approves.** The box gives its seed under the gates of the other
//!    signers, and a tag and a gate for each (48 + 80 (t - 1)).
//! 4. The PC sends the handle, all seeds (48 t), the tags for this box (32 (t - 1)), the public key and t0, and the K
//!    sums again. The box gives a masked response (5,152) for each attempt that it accepts, then the K accept bits.
//!
//! Rime's library takes the same values in another order within steps 3 and 4. The order here lets the box hash them as
//! they pass. It keeps no nonce between the steps, since each follows from a token of 64 bytes.
use crate::gauss::{sample, Sets};
use crate::hash::{h, hk, Framed, COIN, F, MASK, NONCE, TAG};
use crate::keccak::{Stream, Xof};
use crate::link::{Link, Want};
use crate::params::{Row, K, L, MOST_ATTEMPTS, MOST_PARTIES, PART, Q};
use crate::ring::{freeze, freeze64, image_row, ntt, pack, sample_in_ball, unpack, Poly, Turns};
use crate::sets::{has, members, place, quorum, Parties, Party};
use crate::share::{Share, Short};
use crate::steer::{Reach, Steer};
use crate::{same, take, xor, Abort, Digest, Job, Key, Show, CODE};
use core::hint::black_box;
use zeroize::{Zeroize, Zeroizing};

/// A nonce: l and k polynomials of variances 32 v and v.
struct Nonce<'a> {
    one: &'a mut [Poly; L],
    two: &'a mut [Poly; K],
}

/// The digests of all signers, or their handles.
type Digests = [Digest; MOST_PARTIES];
async fn digests(link: &Link, t: usize) -> Digests {
    let mut all = [[0; 64]; MOST_PARTIES];
    for d in &mut all[..t] {
        link.read(d).await;
    }
    all
}
/// Opens a part with the first t digests.
fn listed(mut x: Framed, all: &Digests, t: usize) -> Framed {
    x.open(64 * t);
    x.more(all[..t].as_flattened());
    x
}

/// What one signer keeps through a session.
struct Signer<'a> {
    share: &'a Share,
    row: &'static Row,
    t: usize,
    s: Parties,
    tk: Zeroizing<Digest>,
}
impl Signer<'_> {
    /// Draws the nonce of attempt k.
    fn nonce(&self, k: usize, sets: &mut Sets, y: &mut Nonce<'_>) -> Result<(), Abort> {
        let label = h(b"nonce").part(&self.tk[..]).word(k as u16).public();
        let mut f = F::new(&self.share.own, NONCE, &label);
        let patterns = &self.row.tables[512..];
        let good = sample(
            self.row.v,
            patterns,
            sets,
            |m, b| f.block(m, b),
            y.one,
            y.two,
        );
        if good {
            Ok(())
        } else {
            Err(Abort::Nobody)
        }
    }
    /// The accept bit of attempt k: the rejection test on the nonce and c times the integer share.
    #[inline(never)]
    fn accepts(&self, lb: &Digest, k: usize, c: &Turns, share: &Short, y: &Nonce<'_>) -> bool {
        let (mut inner, mut energy) = (0i64, 0i64);
        let (mut p, mut w) = (Zeroizing::new([0; 256]), Zeroizing::new([0; 256]));
        for (l, y) in y.one.iter().chain(y.two.iter()).enumerate() {
            widen(&share[l], &mut p);
            c.times(&p, &mut w);
            let (mut a, mut b) = (0i64, 0i64);
            for (w, y) in w.iter().zip(y) {
                a = a.wrapping_add(i64::from(*w) * i64::from(*y));
                b = b.wrapping_add(i64::from(*w) * i64::from(*w));
            }
            inner += if l < L { a } else { 8 * a };
            energy += if l < L { b } else { 2 * b };
        }
        let e = 2 * i64::from(self.row.d()) * inner + energy + self.row.ln_mz as i64;
        let label = h(b"coin")
            .part(&self.tk[..])
            .part(lb)
            .word(k as u16)
            .public();
        let mut f = F::new(&self.share.own, COIN, &label);
        let mut passed = 0u64;
        for (j, limit) in self.row.tables[..512].chunks_exact(8).enumerate() {
            let (mut coin, mut t) = (Zeroizing::new([0; 8]), [0; 8]);
            t.copy_from_slice(limit);
            f.block(j as u32, &mut coin[..]);
            let less = u128::from(u64::from_le_bytes(*coin))
                .wrapping_sub(u128::from(u64::from_le_bytes(t)));
            passed |= black_box((less >> 127) as u64) << j;
        }
        // e <= 0, or the coin of each set bit of e passes.
        black_box((e & !(e >> 63)) as u64 & !passed == 0)
    }
    /// Part l of the masked response: the nonce plus c times the share over d, and a mask with each other signer.
    #[inline(never)]
    fn response(
        &self,
        masks: &mut [Option<Mask>],
        l: usize,
        c: &Turns,
        share: &Short,
        y: &Poly,
        out: &mut [u8],
    ) {
        let (mut p, mut z) = (Zeroizing::new([0; 256]), Zeroizing::new([0; 256]));
        widen(&share[l], &mut p);
        c.times(&p, &mut z);
        let inverse = i64::from(self.row.inverse());
        for (z, y) in z.iter_mut().zip(y) {
            *z = freeze(y.wrapping_add(freeze64(i64::from(*z) * inverse)));
        }
        for mask in masks.iter_mut().flatten() {
            mask.add(l, &mut z);
        }
        pack(&z, 23, out);
    }
}
fn widen(x: &[i16; 256], out: &mut Poly) {
    for (o, x) in out.iter_mut().zip(x) {
        *o = i32::from(*x);
    }
}

/// The mask that a pair of signers share on one attempt, which they add with opposite signs.
struct Mask {
    f: F,
    first: u32,
    sign: i32,
    block: Zeroizing<[u8; 136]>,
}
impl Mask {
    /// Adds the mask's polynomial l, for l in rising order.
    fn add(&mut self, l: usize, z: &mut Poly) {
        for (i, z) in z.iter_mut().enumerate() {
            let (at, m) = ((256 * l + i) % 13, (256 * l + i) / 13);
            if at == 0 {
                self.f.block(self.first + m as u32, &mut self.block[..]);
            }
            let b = &self.block[10 * at..10 * at + 10];
            let half = |b: &[u8]| i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], 0, 0, 0]);
            const HIGH: i64 = (1 << 40) % Q as i64;
            let x = freeze64(half(b) + i64::from(freeze64(half(&b[5..]))) * HIGH);
            *z = freeze(*z + self.sign * x);
        }
    }
}

/// Runs a session of this share, and gives Ok once the PC has all values.
pub async fn sign(
    link: &Link,
    mut random: impl FnMut(&mut [u8]),
    share: Share,
    space: &mut [u64],
) -> Result<(), Abort> {
    let share = &share;
    let row = share.row()?;
    if !share.confirmed {
        return Err(Abort::Refused);
    }
    let (t, me) = (usize::from(row.t), share.i);

    // Step 1: a handle from fresh bytes, which the PC names in step 2.
    let mut fresh = Zeroizing::new([0; 48]);
    random(&mut fresh[..]);
    let hd = h(b"handle").part(&fresh[..]).public::<64>();
    link.write(&hd).await;

    // Step 2: nonces under a token that no one can repeat or foresee. The salt is hedged with the seed, so the token is
    // safe while either the random source or the seed is.
    if !same(&link.array::<64>().await, &hd) {
        return Err(Abort::Refused);
    }
    let mut salt: Key = link.array().await;
    let s = Parties::from_le_bytes(link.array().await);
    let handles = digests(link, t).await;
    if !quorum(row.t, row.n, s, me) || !same(&handles[place(s, me)], &hd) {
        return Err(Abort::Refused);
    }
    let mut hedge = Zeroizing::new([0; 32]);
    random(&mut hedge[..]);
    salt = hk(b"hedge")
        .part(&share.seed)
        .part(&salt)
        .part(&hedge[..])
        .public();
    random(&mut fresh[..]);
    let next = h(b"handle").part(&fresh[..]).public::<64>();
    if same(&next, &hd) {
        return Err(Abort::Refused);
    }
    let token = h(b"token")
        .part(&share.gid)
        .word(me)
        .part(&hd)
        .part(&salt)
        .word(s);
    let tk = Zeroizing::new(listed(token, &handles, t).part(&fresh[..]).public());
    let me = Signer {
        share,
        row,
        t,
        s,
        tk,
    };
    let mut sd = Zeroizing::new([0; 48]);
    F::new(&share.own, TAG, &me.tk).block(2, &mut sd[..]);
    let cm = me.commit(link, &sd, space).await?;
    link.write(&next).await;

    // Step 3: the message, and the person's approval.
    if !same(&link.array::<64>().await, &hd) || Parties::from_le_bytes(link.array().await) != s {
        return Err(Abort::Refused);
    }
    let cms = digests(link, t).await;
    if !same(&cms[place(s, share.i)], &cm) {
        return Err(Abort::Coordinator);
    }
    let (mu, code) = message(link, &share.tr).await;
    let mut ssid = listed(h(b"session").part(&share.gid).part(&mu).word(s), &cms, t);
    ssid.open(PART * row.attempts);
    let early = ssid.clone();
    for _ in 0..8 * row.attempts {
        ssid.more(&link.array::<{ PART / 8 }>().await);
    }
    let ssid: Digest = listed(ssid, &handles, t).public();
    let show = Show {
        t: share.t,
        n: share.n,
        party: share.i,
        job: Job::Sign(s),
        code,
    };
    if !link.ask(Want::Approval(show)).await {
        return Err(Abort::Refused);
    }
    me.reveal(link, &mut sd, &ssid).await;

    // Step 4.
    if !same(&link.array::<64>().await, &hd) {
        return Err(Abort::Refused);
    }
    let mut pads = me.pads(link, &cms, &ssid).await?;
    let (picks, space) = take::<[Digest; MOST_ATTEMPTS]>(space);
    let again = me.steer(link, &mut pads, &mu, early, picks, space).await?;
    // The choices so far rest on sums that the PC sent again. Nothing has left the box since.
    if !same(&listed(again, &handles, t).public::<64>(), &ssid) {
        return Err(Abort::Coordinator);
    }
    let picks = &picks[..row.attempts];
    if picks.iter().all(|p| *p == NONE) {
        return Err(Abort::Nobody);
    }
    let lb = h(b"challenges")
        .part(&ssid)
        .part(picks.as_flattened())
        .public();
    me.respond(link, &lb, picks, space).await
}

/// Stands for an attempt with no admissible choice, as in the hash of all choices.
const NONE: Digest = [0; 64];

/// The message hash of FIPS 204, for a context and a message with their lengths. It gives the code
/// of the message too.
async fn message(link: &Link, tr: &Digest) -> (Digest, [u8; CODE]) {
    let mut x = Xof::shake256();
    x.absorb(tr);
    let mut code = Xof::shake256();
    let [len] = link.array().await;
    x.absorb(&[0, len]);
    code.absorb(&[len]);
    let mut buffer = [0; 255];
    link.read(&mut buffer[..usize::from(len)]).await;
    x.absorb(&buffer[..usize::from(len)]);
    code.absorb(&buffer[..usize::from(len)]);
    let mut left = u32::from_le_bytes(link.array().await) as usize;
    while left > 0 {
        let n = left.min(buffer.len());
        link.read(&mut buffer[..n]).await;
        x.absorb(&buffer[..n]);
        code.absorb(&buffer[..n]);
        left -= n;
    }
    (x.digest(), code.digest())
}

impl Signer<'_> {
    /// The digest, then the pad, of party j's seed.
    fn pad(&self, j: Party, sd: &[u8]) -> Stream {
        h(b"commit").part(&self.share.gid).word(j).part(sd).stream()
    }
    /// The other signers.
    fn others(&self) -> impl Iterator<Item = Party> {
        members(self.s & !(1 << (self.share.i - 1)))
    }

    /// Writes the digest of the pad and the padded high parts of each nonce's image.
    async fn commit(&self, link: &Link, sd: &[u8; 48], space: &mut [u64]) -> Result<Digest, Abort> {
        let mut pad = self.pad(self.share.i, sd);
        let mut cm = [0; 64];
        pad.squeeze(&mut cm);
        link.write(&cm).await;
        let (one, space) = take(space);
        let (two, space) = take(space);
        let (sets, _) = take::<Sets>(space);
        let mut y = Nonce { one, two };
        for k in 0..self.row.attempts {
            link.breathe().await;
            self.nonce(k, sets, &mut y)?;
            y.one.iter_mut().for_each(ntt);
            for r in 0..K {
                let mut out = [0; PART / K];
                padded(&self.share.rho, r, &y, &mut pad, &mut out);
                link.write(&out).await;
            }
        }
        y.one.zeroize();
        y.two.zeroize();
        Ok(cm)
    }

    /// Writes the seed under the gates of the other signers, then a tag and a gate for each of them.
    async fn reveal(&self, link: &Link, sd: &mut [u8; 48], ssid: &Digest) {
        for j in self.others() {
            xor(sd, &self.share.pass(j, self.share.i, ssid)[32..]);
        }
        link.write(sd).await;
        for j in self.others() {
            link.write(&self.share.pass(self.share.i, j, ssid)[..])
                .await;
        }
    }

    /// Reads the seeds of all signers, and the tags with which the others approve this session. It gives the pads.
    async fn pads(
        &self,
        link: &Link,
        cms: &Digests,
        ssid: &Digest,
    ) -> Result<[Option<Stream>; MOST_PARTIES], Abort> {
        let mut pads = [None, None, None, None, None];
        let mut good = true;
        for (m, j) in members(self.s).enumerate() {
            let mut pad = self.pad(j, &link.array::<48>().await);
            let mut cm = [0; 64];
            pad.squeeze(&mut cm);
            good &= same(&cm, &cms[m]);
            pads[m] = Some(pad);
        }
        for j in self.others() {
            let tag = link.array::<32>().await;
            good &= same(&tag, &self.share.pass(j, self.share.i, ssid)[..32]);
        }
        // A false value can come from a co-signer or from the PC.
        if good {
            Ok(pads)
        } else {
            Err(Abort::Nobody)
        }
    }

    /// Reads the public key and the sums, and sets the commitment hash of each attempt. It gives the hash of the session
    /// up to the sums, which the caller must check before it uses the picks.
    async fn steer(
        &self,
        link: &Link,
        pads: &mut [Option<Stream>; MOST_PARTIES],
        mu: &Digest,
        mut ssid: Framed,
        picks: &mut [Digest; MOST_ATTEMPTS],
        space: &mut [u64],
    ) -> Result<Framed, Abort> {
        let (p, space) = take::<Poly>(space);
        let mut steer = Steer::new(space, &self.share.rho);
        link.breathe().await;
        let mut public = Xof::shake256();
        for _ in 0..81 {
            public.absorb(&link.array::<32>().await);
        }
        for l in 0..K {
            let b = link.array::<416>().await;
            public.absorb(&b);
            unpack(&b, 13, p);
            p.iter_mut().for_each(|x| *x = 4096 - *x);
            steer.low(l, p);
        }
        if !same(&public.digest::<64>(), &self.share.public) {
            return Err(Abort::Coordinator);
        }
        let reach = Reach::new(self.row.hidden);
        for pick in &mut picks[..self.row.attempts] {
            for r in 0..K {
                let b = link.array::<{ PART / K }>().await;
                ssid.more(&b);
                opened_sum(self.t, &b, pads, p);
                steer.row(r, p);
            }
            link.breathe().await;
            *pick = steer.pick(reach, mu).unwrap_or(NONE);
        }
        Ok(ssid)
    }

    /// Writes a masked response for each picked attempt that passes the rejection test, then the accept bits.
    async fn respond(
        &self,
        link: &Link,
        lb: &Digest,
        picks: &[Digest],
        space: &mut [u64],
    ) -> Result<(), Abort> {
        let (share, space) = take::<Short>(space);
        let (one, space) = take(space);
        let (two, space) = take(space);
        let (sets, _) = take::<Sets>(space);
        let mut y = Nonce { one, two };
        self.share.scaled(self.s, share)?;
        let mut bits = [0u8; MOST_ATTEMPTS.div_ceil(8)];
        for (k, pick) in picks.iter().enumerate().filter(|(_, p)| **p != NONE) {
            link.breathe().await;
            self.nonce(k, sets, &mut y)?;
            let c = Turns::new(&sample_in_ball(pick));
            if !self.accepts(lb, k, &c, share, &y) {
                continue;
            }
            bits[k / 8] |= 1 << (k % 8);
            let mut masks = self.masks(lb, k);
            for l in 0..L {
                let mut out = [0; 736];
                self.response(&mut masks, l, &c, share, &y.one[l], &mut out);
                link.write(&out).await;
            }
        }
        share.zeroize();
        y.one.zeroize();
        y.two.zeroize();
        link.write(&bits[..picks.len().div_ceil(8)]).await;
        Ok(())
    }
    fn masks(&self, lb: &Digest, k: usize) -> [Option<Mask>; MOST_PARTIES] {
        let label = h(b"mask").part(lb).word(k as u16).public();
        let me = self.share.i;
        core::array::from_fn(|a| {
            let j = a as Party + 1;
            (j != me && has(self.s, j)).then(|| Mask {
                f: F::new(self.share.pair(j), MASK, &label),
                first: crate::hash::pair_number(me, j),
                sign: if me < j { 1 } else { -1 },
                block: Zeroizing::new([0; 136]),
            })
        })
    }
}

/// Row r of the nonce's image as cells of 1,024, under the next part of the pad.
#[inline(never)]
fn padded(rho: &[u8; 32], r: usize, y: &Nonce<'_>, pad: &mut Stream, out: &mut [u8; PART / K]) {
    let (mut w, mut x) = (Zeroizing::new([0; 256]), Zeroizing::new([0; 256]));
    image_row(rho, r, y.one, &y.two[r], &mut w);
    pad.squeeze(out);
    unpack(out, 10, &mut x);
    for (w, x) in w.iter_mut().zip(x.iter()) {
        *w = ((*w + (*w >> 10)) >> 13) + x;
    }
    pack(&w, 10, out);
}
/// A row of a sum less the next part of each pad, mapped back near the sum of the images.
#[inline(never)]
fn opened_sum(t: usize, sum: &[u8; PART / K], pads: &mut [Option<Stream>], out: &mut Poly) {
    unpack(sum, 10, out);
    let (mut b, mut x) = ([0; PART / K], [0; 256]);
    for pad in pads.iter_mut().flatten() {
        pad.squeeze(&mut b);
        unpack(&b, 10, &mut x);
        for (o, x) in out.iter_mut().zip(&x) {
            *o -= x;
        }
    }
    for o in out.iter_mut() {
        let v = 2 * (*o & 1023) as u64 + t as u64;
        *o = (((v * Q as u64) >> 11) % Q as u64) as i32;
    }
}
