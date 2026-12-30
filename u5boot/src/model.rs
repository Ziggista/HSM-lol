//! Flash that enforces the chip's rules, with power cuts.
extern crate std;
use crate::flash::{PageFlash, PAGE, QUAD};
use std::sync::Mutex;
use std::vec::Vec;

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Erased,
    Written([u8; QUAD]),
    /// Cut while programming or erasing.
    Torn,
}

pub struct State {
    cells: Vec<Cell>,
    /// Writes and erases until the power goes.
    pub fuel: Option<u32>,
    pub programs: u32,
    /// Broken rules (PROGERR on the chip).
    pub refused: u32,
}

pub struct Model(pub Mutex<State>);

impl Model {
    pub fn leak(pages: u32) -> &'static Model {
        std::boxed::Box::leak(std::boxed::Box::new(Model(Mutex::new(State {
            cells: std::vec![Cell::Erased; (pages * PAGE) as usize / QUAD],
            fuel: None,
            programs: 0,
            refused: 0,
        }))))
    }
    pub fn cut_after(&self, n: Option<u32>) {
        self.0.lock().unwrap().fuel = n;
    }
    pub fn refused(&self) -> u32 {
        self.0.lock().unwrap().refused
    }
    pub fn tear(&self, at: u32) {
        self.0.lock().unwrap().cells[at as usize / QUAD] = Cell::Torn;
    }
}

impl State {
    /// `Some(true)`: go on; `Some(false)`: cut in the middle of this
    /// one; `None`: no power.
    fn step(&mut self) -> Option<bool> {
        match self.fuel.as_mut() {
            None => Some(true),
            Some(0) => None,
            Some(n) => {
                *n -= 1;
                Some(*n > 0)
            }
        }
    }
}

impl PageFlash for Model {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let s = self.0.lock().unwrap();
        let mut ok = true;
        for (i, b) in buf.iter_mut().enumerate() {
            let p = at as usize + i;
            *b = match &s.cells[p / QUAD] {
                Cell::Erased => 0xFF,
                Cell::Written(q) => q[p % QUAD],
                Cell::Torn => {
                    ok = false;
                    0x5A
                }
            };
        }
        ok
    }
    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        assert_eq!(at as usize % QUAD, 0);
        let mut s = self.0.lock().unwrap();
        let i = at as usize / QUAD;
        if s.cells[i] != Cell::Erased && *quad != [0; QUAD] {
            s.refused += 1;
            return false;
        }
        match s.step() {
            None => false,
            Some(whole) => {
                s.programs += 1;
                s.cells[i] = if whole {
                    Cell::Written(*quad)
                } else {
                    Cell::Torn
                };
                whole
            }
        }
    }
    fn erase(&self, page: u32) -> bool {
        let mut s = self.0.lock().unwrap();
        let from = (page * PAGE) as usize / QUAD;
        match s.step() {
            None => false,
            Some(whole) => {
                let to = if whole { Cell::Erased } else { Cell::Torn };
                s.cells[from..from + PAGE as usize / QUAD].fill(to);
                whole
            }
        }
    }
}
