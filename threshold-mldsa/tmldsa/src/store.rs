//! What a signer keeps on disk: its seed, the group description, the confirmed key, its counts and its approvals.
use crate::hex;
use rime::{Digest, Key, Parties};
use sha2::{Digest as _, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// The folder of one signer. No two signers share one.
pub struct Store {
    pub dir: PathBuf,
}

fn told<T>(path: &Path, x: std::io::Result<T>) -> Result<T, String> {
    x.map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes a file whole and durably: a power cut leaves the old one or the new one.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    told(&tmp, OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)).and_then(
        |mut f| {
            told(&tmp, f.write_all(bytes))?;
            told(&tmp, f.sync_all())
        },
    )?;
    told(path, fs::rename(&tmp, path))?;
    let dir = path.parent().expect("a folder");
    told(dir, File::open(dir).and_then(|d| d.sync_all()))
}

impl Store {
    pub fn at(dir: &str) -> Self {
        Self { dir: dir.into() }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
    pub fn has(&self, name: &str) -> bool {
        self.path(name).exists()
    }
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        told(&self.path(name), fs::read(self.path(name)))
    }
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        write_atomic(&self.path(name), bytes)
    }
    pub fn socket(&self) -> PathBuf {
        self.path("sock")
    }
    /// Makes the folder, which only its owner can open, and refuses one that holds a seed.
    pub fn create(&self) -> Result<(), String> {
        if self.has("seed") {
            return Err(format!("{} already holds a signer", self.dir.display()));
        }
        told(&self.dir, fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir))?;
        let approvals = self.path("approvals");
        told(&approvals, fs::DirBuilder::new().recursive(true).mode(0o700).create(&approvals))
    }
    /// The seed, from which the share follows with the public confirmed data.
    pub fn seed(&self) -> Result<Zeroizing<Key>, String> {
        let bytes = Zeroizing::new(self.read("seed")?);
        let mut seed = Zeroizing::new([0; 32]);
        if bytes.len() != 32 {
            return Err("the seed file does not have 32 bytes".into());
        }
        seed.copy_from_slice(&bytes);
        Ok(seed)
    }
    /// Lets one process at a time serve this folder, for as long as it keeps the file.
    pub fn lock(&self) -> Result<File, String> {
        let path = self.path("lock");
        let f = told(&path, OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(&path))?;
        f.try_lock().map_err(|_| format!("another process already serves {}", self.dir.display()))?;
        Ok(f)
    }

    /// Raises a count on disk before the step that it counts, and gives the new value.
    pub fn count(&self, name: &str, cap: u64) -> Result<u64, String> {
        let old = if self.has(name) {
            let text = String::from_utf8(self.read(name)?).map_err(|_| format!("{name} is damaged"))?;
            text.trim().parse::<u64>().map_err(|_| format!("{name} is damaged"))?
        } else {
            0
        };
        if old >= cap {
            return Err(format!("the limit of {cap} {name} is reached"));
        }
        self.write(name, format!("{}\n", old + 1).as_bytes())?;
        Ok(old + 1)
    }

    fn approval(&self, gid: &Digest, signers: Parties, message: &[u8]) -> PathBuf {
        let name = Sha256::new()
            .chain_update(b"tmldsa approval 1")
            .chain_update(gid)
            .chain_update(signers.to_le_bytes())
            .chain_update(Sha256::digest(message))
            .finalize();
        self.path("approvals").join(hex(&name))
    }
    /// Records that this holder agrees to sign one message with one signer set, in at most tries sessions.
    pub fn approve(&self, gid: &Digest, signers: Parties, message: &[u8], tries: u32) -> Result<(), String> {
        write_atomic(&self.approval(gid, signers, message), format!("{tries}\n").as_bytes())
    }
    /// Uses up one session of an approval, on disk, before anything leaves the signer.
    pub fn spend(&self, gid: &Digest, signers: Parties, message: &[u8]) -> Result<(), String> {
        let path = self.approval(gid, signers, message);
        let left = fs::read_to_string(&path).ok().and_then(|x| x.trim().parse::<u32>().ok()).unwrap_or(0);
        match left {
            0 => Err("this holder has not approved that message with those signers".into()),
            1 => told(&path, fs::remove_file(&path))
                .and_then(|()| told(&self.dir, File::open(self.path("approvals")).and_then(|d| d.sync_all()))),
            _ => write_atomic(&path, format!("{}\n", left - 1).as_bytes()),
        }
    }
    /// Withdraws what is left of an approval, once its message is signed or the holder thinks better of it.
    pub fn withdraw(&self, gid: &Digest, signers: Parties, message: &[u8]) -> bool {
        fs::remove_file(self.approval(gid, signers, message)).is_ok()
    }
}
