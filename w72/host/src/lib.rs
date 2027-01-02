//! The W72's own C code (`../src`), running on a PC against a stand-in
//! enclave.  For tests: this crate's, and those of the main chip's firmware.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

pub mod enclave;

use enclave::Enclave;

pub const FRAME_MAX: usize = 12288;

#[repr(C)]
struct Device {
    _opaque: [u8; 0],
}

extern "C" {
    fn host_new() -> *mut Device;
    fn host_free(d: *mut Device);
    fn host_start(d: *mut Device) -> usize;
    fn host_frame(d: *mut Device) -> *mut u8;
    fn host_leftovers(d: *const Device) -> usize;
    #[cfg(test)]
    fn host_bench(log: *mut u8) -> bool;
    fn device_handle(d: *mut Device, len: usize) -> usize;
}

/// A W72 seen from its link.
pub struct Chip {
    pub enclave: Enclave,
    device: *mut Device,
    /// The frame waiting to be read.
    pub out: Option<Vec<u8>>,
}

// SAFETY: the C code has no globals; the pointer is used through &mut only.
unsafe impl Send for Chip {}

impl Default for Chip {
    /// A new chip: open lifecycle, not paired, not started.
    fn default() -> Self {
        Self {
            enclave: Enclave::new(),
            // SAFETY: allocates; checked below.
            device: unsafe { host_new() },
            out: None,
        }
    }
}

impl Drop for Chip {
    fn drop(&mut self) {
        // SAFETY: from host_new, freed once.
        unsafe { host_free(self.device) }
    }
}

impl Chip {
    fn answer(&mut self, len: usize) {
        assert!((4..=FRAME_MAX).contains(&len));
        // SAFETY: the frame buffer is FRAME_MAX long.
        let f = unsafe { std::slice::from_raw_parts(host_frame(self.device), len) };
        self.out = Some(f.to_vec());
    }

    /// The RESET pin: everything in RAM is gone, the greeting is ready.
    pub fn reset(&mut self) {
        assert!(!self.device.is_null());
        self.enclave.reset();
        let d = self.device;
        // SAFETY: a live device.
        let n = enclave::with(&mut self.enclave, || unsafe { host_start(d) });
        self.answer(n);
    }

    /// A frame arrives.
    pub fn receive(&mut self, frame: &[u8]) {
        assert!(frame.len() <= FRAME_MAX);
        let (d, len) = (self.device, frame.len());
        // SAFETY: a live device whose frame buffer is FRAME_MAX long.
        let n = enclave::with(&mut self.enclave, || unsafe {
            std::ptr::copy_nonoverlapping(frame.as_ptr(), host_frame(d), len);
            device_handle(d, len)
        });
        self.answer(n);
    }

    /// Plaintext bytes still in the firmware's buffers.
    pub fn leftovers(&self) -> usize {
        // SAFETY: a live device.
        unsafe { host_leftovers(self.device) }
    }
}

/// Pure ML-DSA-87, for tests on the other side.
pub fn verify87(pk: &[u8; 2592], msg: &[u8], ctx: &[u8], sig: &[u8; 4627]) -> bool {
    use ml_dsa::{MlDsa87, Signature, VerifyingKey};
    let pk = VerifyingKey::<MlDsa87>::decode(&(*pk).into());
    Signature::decode(&(*sig).into()).is_some_and(|s| pk.verify_with_context(msg, ctx, &s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bench image must not trip over itself on the one chip there is.
    #[test]
    fn the_bench_runs_to_its_end() {
        let mut e = Enclave::new();
        let mut log = vec![0u8; 4096];
        // SAFETY: the log is BENCH_LOG long.
        assert!(enclave::with(&mut e, || unsafe {
            host_bench(log.as_mut_ptr())
        }));
        let log = String::from_utf8(log).unwrap();
        let log = log.trim_end_matches('\0');
        println!("{log}");
        assert!(log.ends_with("done\n"));
        for set in ["44", "65", "87"] {
            for line in [
                "public key can be read: 1",
                "SECRET key can be read (must be 0): 0",
                "signed and verified: 16 of 16",
                "blob into slot 00000008: 1, properties 7001cc08, signs 1",
                "written back: 1, verifies the old signature 1, signs 1",
            ] {
                assert!(log.contains(&format!("{set} {line}")), "{set} {line}");
            }
        }
        assert_eq!(e.loaded(), 0);
    }
}
