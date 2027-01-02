//! The whole firmware logic as a smart card on this PC, for testing PC
//! software: `Dispatcher`, the encrypted key format and, with `w72`, the
//! W72's own C code.  It connects to vsmartcard's vpcd, so pcscd shows a
//! reader with a pico2hsm in it.  See `pkcs11/README.md`.
//!
//! ```sh
//! cargo test --release --target x86_64-unknown-linux-gnu -p pico2hsm-firmware \
//!     --no-default-features --features stm32h7s3,rsa,w72 --lib -- --ignored --nocapture virtual_board
//! ```
//!
//! `PICO2HSM_SIM_VPCD` is vpcd's address (127.0.0.1:35963).  While the file
//! named in `PICO2HSM_SIM_NOPRESS` exists, nobody presses APPROVE, and while
//! that in `PICO2HSM_SIM_SWITCH7` does, DIP switch 7 is on.  The store
//! is in memory and starts empty; the storage key is a constant.

extern crate std;
use crate::apdu::dispatcher::Dispatcher;
use crate::protocol::sc_hsm::policy_tests::BlobStore;
use std::io::{Read, Write};
use std::{boxed::Box, eprintln, string::String, vec, vec::Vec};

/// docs/SC_HSM_APDU_REFERENCE.md, "Answer to Reset".
const ATR: [u8; 24] = [
    0x3B, 0xFE, 0x18, 0x00, 0x00, 0x81, 0x31, 0xFE, 0x45, 0x80, 0x31, 0x81, 0x54, 0x48, 0x53, 0x4D,
    0x31, 0x73, 0x80, 0x21, 0x40, 0x81, 0x07, 0xFA,
];

fn env(name: &str, or: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| or.into())
}

fn serve() {
    let mut slot = Box::new(core::mem::MaybeUninit::<Dispatcher>::uninit());
    let board = Dispatcher::init_in_place(&mut slot);
    let mut store = Box::new(BlobStore::new());
    #[cfg(feature = "w72")]
    let _chip = {
        crate::secure_chip::w72::sim(false);
        crate::secure_chip::w72::with(|c| {
            if let Some(c) = c {
                c.port.chip.enclave.lifecycle = 0x1F;
            }
        });
        crate::secure_chip::vault_tests::Shared::fitted()
    };
    #[cfg(feature = "w72")]
    let switch = env("PICO2HSM_SIM_SWITCH7", "/nonexistent");
    let nopress = env("PICO2HSM_SIM_NOPRESS", "/nonexistent");
    let mut pcsc = std::net::TcpStream::connect(env("PICO2HSM_SIM_VPCD", "127.0.0.1:35963"))
        .expect("vpcd: is pcscd running with vsmartcard's driver?");
    eprintln!("virtual board connected");
    loop {
        let mut n = [0u8; 2];
        if pcsc.read_exact(&mut n).is_err() {
            return;
        }
        let mut m = vec![0u8; usize::from(u16::from_be_bytes(n))];
        pcsc.read_exact(&mut m).unwrap();
        let answer: Vec<u8> = match m[..] {
            [] => continue,
            // Power off, power on, reset: the session ends, the store stays.
            [0..=2] => {
                board.clear_session();
                continue;
            }
            [4] => ATR.to_vec(),
            _ => {
                let pressed = !std::path::Path::new(&nopress).exists();
                crate::presence::mock::ANSWER.with(|a| a.set(pressed));
                #[cfg(feature = "w72")]
                crate::protocol::sc_hsm::w72_pin::tests::SWITCH
                    .with(|s| s.set(std::path::Path::new(&switch).exists()));
                board.dispatch_with_store(&m, &mut *store).to_vec()
            }
        };
        pcsc.write_all(&(answer.len() as u16).to_be_bytes())
            .unwrap();
        pcsc.write_all(&answer).unwrap();
    }
}

#[test]
#[ignore = "a server for PC software, not a test"]
fn virtual_board() {
    let big = std::thread::Builder::new().stack_size(64 << 20);
    big.spawn(serve).unwrap().join().unwrap();
}
