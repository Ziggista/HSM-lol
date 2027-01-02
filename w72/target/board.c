#include "board.h"

#include <string.h>

#include "fsl_clock.h"
#include "fsl_elemu.h"
#include "fsl_gpio.h"
#include "fsl_k4_flash.h"
#include "fsl_lpspi.h"
#include "fsl_port.h"
#include "fsl_sscp_mu.h"

/* NXP's file, under NXP's own licence: fetch.sh gets it, git does not hold
 * it. */
extern const uint8_t fw[] __attribute__((aligned(4)));
#include "KW47_A2_1_SDKFW4_0.h"

#define READY_PIN 5u /* PTC5 */

/* The last 8 KB sector of the flash. */
#define PAIRING_AT 0x1FE000u
#define SECTOR FSL_FEATURE_FLASH_PFLASH_SECTOR_SIZE
static const uint8_t MAGIC[8] = {'H', 'S', 'M', '4', 'P', 'A', 'I', 'R'};

static void clocks(void)
{
    /* 48 MHz from the internal oscillator, untrimmed: no crystal is
     * fitted.  The core voltage stays as the boot ROM set it. */
    const scg_sys_clk_config_t slow = {
        .divSlow = kSCG_SysClkDivBy4, .divCore = kSCG_SysClkDivBy1, .src = kSCG_SysClkSrcSirc};
    const scg_sys_clk_config_t run = {.divSlow = kSCG_SysClkDivBy2,
                                      .divBus = kSCG_SysClkDivBy1,
                                      .divCore = kSCG_SysClkDivBy1,
                                      .src = kSCG_SysClkSrcFirc};
    const scg_firc_config_t firc = {
        .enableMode = kSCG_FircEnable, .range = kSCG_FircRange48M, .trimConfig = NULL};
    scg_sys_clk_config_t now;

    CLOCK_UnlockFircControlStatusReg();
    CLOCK_SetRunModeSysClkConfig(&slow);
    do
        CLOCK_GetCurSysClkConfig(&now);
    while (now.src != slow.src);
    (void)CLOCK_InitFirc(&firc);
    CLOCK_SetRunModeSysClkConfig(&run);
    do
        CLOCK_GetCurSysClkConfig(&now);
    while (now.src != run.src);
    SystemCoreClock = 48000000u;
}

void board_init(void)
{
    port_pin_config_t spi = {0};
    const gpio_pin_config_t low = {kGPIO_DigitalOutput, 0u};
    clocks();
    CLOCK_EnableClock(kCLOCK_PortB);
    CLOCK_EnableClock(kCLOCK_PortC);
    CLOCK_EnableClock(kCLOCK_GpioC);
    /* PTB0 PCS0, PTB1 SIN, PTB2 SCK, PTB3 SOUT.  Pulled up, so that a main
     * chip in reset does not select us. */
    spi.pullSelect = kPORT_PullUp;
    spi.mux = kPORT_MuxAlt2;
    for (uint32_t pin = 0u; pin < 4u; pin++)
        PORT_SetPinConfig(PORTB, pin, &spi);
    GPIO_PinInit(GPIOC, READY_PIN, &low);
    PORT_SetPinMux(PORTC, READY_PIN, kPORT_MuxAsGpio);
    CLOCK_SetIpSrc(kCLOCK_Lpspi1, kCLOCK_IpSrcFro192M);
    CLOCK_SetIpSrcDiv(kCLOCK_Lpspi1, kSCG_SysClkDivBy1);
    CLOCK_EnableClock(kCLOCK_Lpspi1); /* and out of reset */
}

bool board_enclave(sscp_context_t *sscp)
{
    return ELEMU_mu_wait_for_ready(ELEMUA, 0xFFFFFFu) == kStatus_Success &&
           ELEMU_loadFw(ELEMUA, (uint32_t *)(uintptr_t)fw) == kStatus_Success &&
           sscp_mu_init(sscp, ELEMUA) == kStatus_SSCP_Success;
}

/* From scratch for every frame, so that nothing of the last one is left. */
static void spi_start(uint32_t mask)
{
    lpspi_slave_config_t c;
    LPSPI_SlaveGetDefaultConfig(&c); /* 8 bits, mode 0, MSB first, PCS0 low */
    LPSPI1->CR = LPSPI_CR_RST_MASK;
    LPSPI1->CR = 0u;
    LPSPI_SlaveInit(LPSPI1, &c);
    LPSPI1->TCR = (LPSPI_GetTcr(LPSPI1) & ~(LPSPI_TCR_RXMSK_MASK | LPSPI_TCR_TXMSK_MASK)) | mask;
    while (LPSPI_GetTxFifoCount(LPSPI1) != 0u)
    {
    }
}

void link_send(const uint8_t *frame, size_t len)
{
    size_t out = 0u, clocked = 0u;
    const uint32_t depth = LPSPI_GetTxFifoSize(LPSPI1);
    spi_start(0u);
    while (clocked < len)
    {
        if (out < len && LPSPI_GetTxFifoCount(LPSPI1) < depth)
        {
            LPSPI_WriteData(LPSPI1, frame[out++]);
            continue;
        }
        GPIO_PinWrite(GPIOC, READY_PIN, 1u);
        /* A byte comes in for each one that has gone out. */
        while (LPSPI_GetRxFifoCount(LPSPI1) != 0u)
        {
            (void)LPSPI_ReadData(LPSPI1);
            clocked++;
        }
    }
    /* Let the main chip raise chip select. */
    SDK_DelayAtLeastUs(20u, SystemCoreClock);
}

size_t link_receive(uint8_t frame[FRAME_MAX])
{
    size_t got = 0u, want = HEADER;
    spi_start(LPSPI_TCR_TXMSK_MASK);
    GPIO_PinWrite(GPIOC, READY_PIN, 0u);
    while (got < want)
    {
        if (LPSPI_GetRxFifoCount(LPSPI1) == 0u)
            continue;
        frame[got++] = (uint8_t)LPSPI_ReadData(LPSPI1);
        if (got == HEADER)
        {
            want = frame_length(frame);
            if (want == 0u)
                break;
        }
    }
    if (want == 0u)
    {
        /* Not a frame.  Let whatever it is run out, then say so. */
        for (uint32_t quiet = 0u; quiet < 500u; quiet++)
        {
            SDK_DelayAtLeastUs(10u, SystemCoreClock);
            while (LPSPI_GetRxFifoCount(LPSPI1) != 0u)
            {
                (void)LPSPI_ReadData(LPSPI1);
                quiet = 0u;
            }
        }
        return HEADER;
    }
    SDK_DelayAtLeastUs(20u, SystemCoreClock);
    return want;
}

bool pairing_read(void *port, uint8_t blob[PAIR_BLOB])
{
    const uint8_t *p = (const uint8_t *)PAIRING_AT;
    (void)port;
    if (memcmp(p, MAGIC, sizeof MAGIC) != 0)
        return false;
    memcpy(blob, p + sizeof MAGIC, PAIR_BLOB);
    return true;
}

bool pairing_erase(void *port)
{
    static flash_config_t flash;
    (void)port;
    return FLASH_Init(&flash) == kStatus_FLASH_Success &&
           FLASH_Erase(&flash, FLASH, PAIRING_AT, SECTOR, kFLASH_ApiEraseKey) ==
               kStatus_FLASH_Success;
}

bool pairing_write(void *port, const uint8_t blob[PAIR_BLOB])
{
    static flash_config_t flash;
    /* A whole number of 16-byte phrases. */
    uint32_t words[(sizeof MAGIC + PAIR_BLOB) / 4u];
    _Static_assert(sizeof words % 16u == 0u, "phrase");
    (void)port;
    memcpy(words, MAGIC, sizeof MAGIC);
    memcpy((uint8_t *)words + sizeof MAGIC, blob, PAIR_BLOB);
    return FLASH_Init(&flash) == kStatus_FLASH_Success &&
           FLASH_Erase(&flash, FLASH, PAIRING_AT, SECTOR, kFLASH_ApiEraseKey) ==
               kStatus_FLASH_Success &&
           FLASH_Program(&flash, FLASH, PAIRING_AT, (uint8_t *)words, sizeof words) ==
               kStatus_FLASH_Success;
}
