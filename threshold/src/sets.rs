//! Parties 1 to n, and sets of them as bits. Every list rises.
pub type Party = u16;
pub type Parties = u16;

pub fn has(s: Parties, i: Party) -> bool {
    i != 0 && i <= 16 && (s >> (i - 1)) & 1 == 1
}
pub fn size(s: Parties) -> u16 {
    s.count_ones() as u16
}
pub fn members(s: Parties) -> impl Iterator<Item = Party> + Clone {
    (1..17).filter(move |&i| has(s, i))
}
/// All sets of count parties among 1 to n.
pub fn sets(n: u16, count: u16) -> impl Iterator<Item = Parties> + Clone {
    (0..1u16 << n).filter(move |&s| size(s) == count)
}
/// The sets of t - 1 parties. Each indexes one piece of the key, which the parties outside it hold.
pub fn pieces(t: u16, n: u16) -> impl Iterator<Item = Parties> + Clone {
    sets(n, t - 1)
}
/// The dealer of a piece is the least party outside its set.
pub fn dealer(c: Parties) -> Party {
    c.trailing_ones() as u16 + 1
}
/// The pieces that i holds.
pub fn held(t: u16, n: u16, i: Party) -> impl Iterator<Item = Parties> + Clone {
    pieces(t, n).filter(move |&c| !has(c, i))
}
/// The number of members of s below i.
pub fn place(s: Parties, i: Party) -> usize {
    members(s).filter(|&j| j < i).count()
}
/// Whether s has t parties in 1 to n, with i among them.
pub fn quorum(t: u16, n: u16, s: Parties, i: Party) -> bool {
    size(s) == t && u32::from(s) < 1 << n && has(s, i)
}
