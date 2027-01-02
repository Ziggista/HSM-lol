//! One W72 on a board made of programs (`stm32h7/tests/whole.py`).
//!
//! In: `R`, a reset, or `F`, the length (LE32) and a frame.  Out: the frame
//! that the chip has ready then, its length first.  `C` closes its life
//! cycle and answers nothing.  What it keeps, it keeps until it ends.
use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let (mut from, mut to) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut chip = w72_host::Chip::default();
    loop {
        let mut op = [0u8];
        if from.read(&mut op)? == 0 {
            return Ok(());
        }
        match op {
            [b'R'] => chip.reset(),
            [b'C'] => {
                chip.enclave.lifecycle = 0x1F;
                continue;
            }
            _ => {
                let mut n = [0u8; 4];
                from.read_exact(&mut n)?;
                let mut frame = vec![0u8; u32::from_le_bytes(n) as usize];
                from.read_exact(&mut frame)?;
                chip.receive(&frame);
            }
        }
        let out = chip.out.take().unwrap_or_default();
        to.write_all(&(out.len() as u32).to_le_bytes())?;
        to.write_all(&out)?;
        to.flush()?;
    }
}
