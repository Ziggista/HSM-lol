/* The bench image: run once, then read `bench_log` through the debug pads.
 * It never touches the pairing sector or the link. */
#include "bench.h"
#include "board.h"

char bench_log[BENCH_LOG] = "not started";
static enclave_t enclave;
static sscp_context_t sscp;

uint32_t bench_us(void)
{
    /* Wraps after 89 s, which no single step comes near. */
    static uint32_t last, us, rest;
    uint32_t now = DWT->CYCCNT, d = now - last + rest;
    last = now;
    us += d / 48u;
    rest = d % 48u;
    return us;
}

int main(void)
{
    board_init();
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
    uint32_t t = bench_us();
    const char *why = NULL;
    if (!board_enclave(&sscp))
        why = "NXP's firmware does not load";
    else if (enclave_open(&enclave, &sscp) != ENC_OK)
        why = "the enclave does not open";
    t = bench_us() - t;
    if (why != NULL)
        (void)strcpy(bench_log, why);
    else
        bench(&enclave, bench_log);
    /* In the register window of any debugger, too. */
    __asm volatile("mov r0, %0" : : "r"(t) : "r0");
    for (;;)
        __WFI();
}
