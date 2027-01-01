//! Writes the public tables of each row, which the boxes hold in flash: `cargo run --bin tables -- ../tables`.
//! `tests/tables.rs` checks that the files in the repository are these.
fn main() {
    let dir = std::env::args().nth(1).expect("the folder for the tables");
    for row in &pico2hsm_threshold::ROWS {
        std::fs::write(
            format!("{dir}/{}of{}.bin", row.t, row.n),
            threshold_host::tables::of(row),
        )
        .unwrap();
    }
}
