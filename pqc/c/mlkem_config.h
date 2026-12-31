/* mlkem-native configuration for pico2hsm: portable C.  mlkem.c includes the
 * library once per parameter set and sets that itself.  The caller supplies
 * every random byte, so the C code never needs an RNG. */
#ifndef PICO2HSM_MLKEM_CONFIG_H
#define PICO2HSM_MLKEM_CONFIG_H

#define MLK_CONFIG_NAMESPACE_PREFIX p2hsm_mlkem
#define MLK_CONFIG_NO_RANDOMIZED_API
#define MLK_CONFIG_SERIAL_FIPS202_ONLY
#define MLK_CONFIG_INTERNAL_API_QUALIFIER static

#endif
