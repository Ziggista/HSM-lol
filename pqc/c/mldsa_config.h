/* mldsa-native configuration for pico2hsm: portable C, low RAM.  mldsa.c
 * includes the library once per parameter set and sets that itself.
 * Only the *_internal and *_extmu entry points are compiled in; the caller
 * supplies every random byte, so the C code never needs an RNG. */
#ifndef PICO2HSM_MLDSA_CONFIG_H
#define PICO2HSM_MLDSA_CONFIG_H

#define MLD_CONFIG_NAMESPACE_PREFIX p2hsm_mldsa
#define MLD_CONFIG_REDUCE_RAM
#define MLD_CONFIG_NO_RANDOMIZED_API
#define MLD_CONFIG_NO_ASM
#define MLD_CONFIG_INTERNAL_API_QUALIFIER static

/* The default zeroization needs inline assembly. */
#define MLD_CONFIG_CUSTOM_ZEROIZE
#if !defined(__ASSEMBLER__)
#include <stddef.h>
#include <stdint.h>
static inline void mld_zeroize(void *ptr, size_t len)
{
  volatile uint8_t *p = (volatile uint8_t *)ptr;
  while (len--)
  {
    *p++ = 0;
  }
}
#endif

#endif
