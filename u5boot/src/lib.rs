//! What the STM32U5 boards' first-stage loader decides, without the
//! hardware: which image may start, how a new one is installed, and which
//! versions are too old.  The loader (`stm32u5/loader`) and the firmware
//! (`src/port`) share it.  docs/STM32U5.md has the whole picture.
#![no_std]

pub mod flash;
pub mod image;
pub mod install;
pub mod map;
#[cfg(feature = "model")]
pub mod model;
pub mod outside;
pub mod version;
