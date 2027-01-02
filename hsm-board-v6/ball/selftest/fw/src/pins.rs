//! Every wire from the main chip, under the name it has in the circuit.
//! `coverage.py` compares this list with the board file.

macro_rules! pins {
    ($($net:ident $pin:ident),* $(,)?) => {
        // The W72's SPI pins are taken again for each try (rig.rs).
        #[allow(non_snake_case, dead_code)]
        pub struct Pins { $(pub $net: embassy_stm32::Peri<'static, embassy_stm32::peripherals::$pin>),* }
        /// Takes the pins out of the chip's full list.
        macro_rules! board_pins {
            ($p:ident) => { crate::pins::Pins { $($net: $p.$pin),* } };
        }
    };
}
// The ball board, HSM6B.
#[cfg(not(feature = "legs"))]
pins! {
    // Keys, buttons, switches
    COL1 PC0, COL2 PC1, COL3 PA0, ROW1 PA1, ROW2 PA2, ROW3 PA3, ROW4 PB0,
    BTN_OK PB1, W72_EN PB8, SET7 PB4, BK_W PB9, CASE PC13,
    // Lights, screen, light chip
    LED PB5, AP_LIT PA12, SCR_SCL PB6, SCR_SDA PB7,
    // SE052F
    SE_RST PB2, SE_SCL PB10, SE_SDA PB11,
    // Backup chips
    A_CS PB12, A_SCK PB13, A_MISO PB14, A_MOSI PB15,
    B_CS PA15, B_SCK PC10, B_MISO PC11, B_MOSI PC12,
    // W72
    W_IRQ PA8, W_RST PA11, W_BOOT PM8, W_SCK PM11, W_CS PM12, W_MOSI PM13, W_MISO PM14,
    // USB
    SER_TX PA9, SER_RX PA10, USB_DM PM5, USB_DP PM6,
    // 64 MB flash
    F_CS PN1, F_MOSI PN2, F_MISO PN3, F_IO2 PN4, F_IO3 PN5, F_SCK PN6,
    // 32 MB memory
    M_CS PO0, M_DQS0 PO2, M_DQS1 PO3, M_CLK PO4,
    M_D0 PP0, M_D1 PP1, M_D2 PP2, M_D3 PP3, M_D4 PP4, M_D5 PP5, M_D6 PP6, M_D7 PP7,
    M_D8 PP8, M_D9 PP9, M_D10 PP10, M_D11 PP11, M_D12 PP12, M_D13 PP13, M_D14 PP14, M_D15 PP15,
}
// The 100-leg board, HSM6.
#[cfg(feature = "legs")]
pins! {
    // Keys, buttons, switches
    COL1 PC0, COL2 PC1, COL3 PA0, ROW1 PA1, ROW2 PA2, ROW3 PA3, ROW4 PB0,
    BTN_OK PB1, W72_EN PB8, SET7 PB4, BK_W PB9, CASE PC13,
    // Lights, screen, light chip
    LED PB5, AP_LIT PA12, SCR_SCL PB6, SCR_SDA PB7,
    // SE052F
    SE_RST PB2, SE_SCL PB10, SE_SDA PB11,
    // Backup chips
    A_CS PB12, A_SCK PB13, A_MISO PB14, A_MOSI PB15,
    B_CS PA15, B_SCK PC10, B_MISO PC11, B_MOSI PC12,
    // W72
    W_IRQ PA8, W_RST PA11, W_BOOT PM8, W_SCK PM11, W_CS PM12, W_MOSI PM13, W_MISO PM14,
    // USB
    SER_TX PA9, SER_RX PA10, USB_DM PM5, USB_DP PM6,
    // 64 MB flash
    F_CS PA4, F_SCK PA5, F_MISO PA6, F_MOSI PA7,
    // 8 MB memory
    M_CS PO0, M_DQS PO2, M_CLK PO4,
    M_D0 PP0, M_D1 PP1, M_D2 PP2, M_D3 PP3, M_D4 PP4, M_D5 PP5, M_D6 PP6, M_D7 PP7,
}
pub(crate) use board_pins;
