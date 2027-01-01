//! The arithmetic of M-of-N keys for `tools/python/mofn-ca.py`, which talks to the boxes.
//!
//! ```text
//! mofn make N T NAME KEYFILE        makes a key on N boxes
//! mofn sign KEYFILE SET MESSAGE OUT signs the file MESSAGE with the boxes in SET, such as 1,2,5
//! mofn repair KEYFILE NUMBER HELPERS  puts a new box, the first, in the place of a lost one, with so many others
//! mofn show KEYFILE                 t, n, the name of the key, the code of its making, the public key and the name that
//!                                   people gave it, one in a line, the long ones in hex
//! ```
//!
//! On standard output go the pieces for the boxes: the box (1 byte, from 0 in the order of the set), a length (4, least
//! byte first) and the piece. Box 255 stands for a text to show. For each piece comes back on standard input: the box,
//! the status (255 with a text for an error), a length and the bytes. Exit code 3 asks for a new try: chance was against
//! this one.
use pico2hsm_threshold::{CODE, Parties, Status, code_text};
use std::io::{Read, Write, stdin, stdout};
use std::sync::mpsc::{Receiver, Sender, channel};
use threshold_host::make::{Made, make};
use threshold_host::repair::repair;
use threshold_host::sign::session;
use threshold_host::talk::Talk;

type Reply = Result<(Status, Vec<u8>), String>;
struct Pipe {
    number: u8,
    replies: Receiver<Reply>,
}
fn put(number: u8, x: &[u8]) {
    let mut out = stdout().lock();
    let head = [&[number][..], &(x.len() as u32).to_le_bytes()].concat();
    out.write_all(&[&head, x].concat())
        .and_then(|()| out.flush())
        .expect("the caller reads on");
}
impl Talk for Pipe {
    fn exchange(&mut self, piece: &[u8]) -> Reply {
        put(self.number, piece);
        self.replies
            .recv()
            .map_err(|_| "the caller is gone".to_string())?
    }
}
fn pipes(n: usize) -> Vec<Box<dyn Talk + Send>> {
    let (to, from): (Vec<Sender<Reply>>, Vec<Receiver<Reply>>) = (0..n).map(|_| channel()).unzip();
    std::thread::spawn(move || {
        let mut input = stdin().lock();
        let mut head = [0; 6];
        while input.read_exact(&mut head).is_ok() {
            let mut x = vec![0; u32::from_le_bytes(head[2..].try_into().unwrap()) as usize];
            if input.read_exact(&mut x).is_err() {
                return;
            }
            let reply = match head[1] {
                0 => Ok((Status::Ready, x)),
                1 => Ok((Status::More, x)),
                2 => Ok((Status::Done, x)),
                _ => Err(String::from_utf8_lossy(&x).into_owned()),
            };
            let Some(to) = to.get(usize::from(head[0])) else {
                return;
            };
            let _ = to.send(reply);
        }
    });
    let mut boxes: Vec<Box<dyn Talk + Send>> = Vec::new();
    for (number, replies) in from.into_iter().enumerate() {
        boxes.push(Box::new(Pipe {
            number: number as u8,
            replies,
        }));
    }
    boxes
}

fn hex(x: &[u8]) -> String {
    x.iter().map(|b| format!("{b:02x}")).collect()
}
fn text(code: &[u8]) -> String {
    let code = code_text(code[..CODE].try_into().unwrap());
    let parts: Vec<_> = code
        .chunks(4)
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    parts.join(" ")
}
/// Creates a file, never over another one.
fn write(path: &str, x: &[u8]) -> Result<(), String> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path);
    file.and_then(|mut f| f.write_all(x).and_then(|()| f.sync_all()))
        .map_err(|e| format!("{path}: {e}"))
}
fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}
fn key(path: &str) -> Result<Made, String> {
    Made::decode(&read(path)?).ok_or_else(|| format!("{path} is not a key file"))
}

/// Ok(false) if chance was against it.
fn run(args: &[&str]) -> Result<bool, String> {
    match args {
        ["make", n, t, name, out] => {
            let (n, t) = (n.parse().unwrap_or(0), t.parse().unwrap_or(0));
            if !(2..=5).contains(&n) || !(2..=n).contains(&t) || name.len() > 255 {
                return Err("a key has 2 to 5 boxes, and 2 or more of them sign".into());
            }
            let key = match make(&mut pipes(n), t, name.as_bytes(), |code| {
                put(255, text(code).as_bytes())
            }) {
                Ok(key) => key,
                Err(e) if e.contains("KeyCheck") => return Ok(false),
                Err(e) => return Err(e),
            };
            write(out, &key.encode())?;
        }
        ["sign", file, set, message, out] => {
            let key = key(file)?;
            let g = key.group()?;
            let (t, n) = (usize::from(key.description[2]), key.description[3]);
            let set: Vec<u8> = set.split(',').map(|x| x.parse().unwrap_or(0)).collect();
            if set.len() != t
                || set.iter().any(|i| !(1..=n).contains(i))
                || !set.is_sorted_by(|a, b| a < b)
            {
                return Err(format!(
                    "this key takes {t} boxes of 1 to {n}, in rising order"
                ));
            }
            let s = set.iter().fold(0 as Parties, |s, i| s | 1 << (i - 1));
            let mut salts = vec![[0; 32]; t];
            getrandom::fill(salts.as_flattened_mut()).map_err(|e| e.to_string())?;
            let message = read(message)?;
            match session(&mut pipes(t), &g, &key.public(), s, &salts, b"", &message)? {
                Some(signature) => write(out, &signature)?,
                None => return Ok(false),
            }
        }
        ["repair", file, number, helpers] => {
            let key = key(file)?;
            let (t, n) = key.size();
            let (p, helpers) = (number.parse().unwrap_or(0), helpers.parse().unwrap_or(0));
            if t == n {
                return Err("a key that takes all its boxes can't replace one".into());
            }
            if !(1..=n).contains(&p) || !(t..n).contains(&helpers) {
                return Err(format!("{t} or more of the other boxes have to help"));
            }
            repair(&mut pipes(usize::from(helpers) + 1), &key, p, |code| {
                put(255, text(code).as_bytes())
            })?;
        }
        ["show", file] => {
            let key = key(file)?;
            let g = key.group()?;
            println!("{}\n{}", key.description[2], key.description[3]);
            println!("{}\n{}", hex(g.gid()), text(g.description_id()));
            println!(
                "{}\n{}",
                hex(g.public_key()),
                String::from_utf8_lossy(key.name())
            );
        }
        _ => return Err("use it through tools/python/mofn-ca.py".into()),
    }
    Ok(true)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    std::process::exit(
        match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
            Ok(true) => 0,
            Ok(false) => 3,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
    );
}
