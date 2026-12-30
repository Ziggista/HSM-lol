/* What only a real chip can answer (README.md, "The bench image"). */
#ifndef HSM_BENCH_H
#define HSM_BENCH_H
#include "enclave.h"

#define BENCH_LOG 4096u
/* Writes lines of text to `log`, ending with "done". */
void bench(enclave_t *e, char log[BENCH_LOG]);
/* Microseconds, from any start.  Provided by the target. */
uint32_t bench_us(void);
#endif
