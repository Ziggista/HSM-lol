/* mldsa-native twice in one unit, for ML-DSA-65 and ML-DSA-87.  The code that
 * doesn't depend on the parameter set (SHAKE, the NTT, ...) is there once. */
#define MLD_CONFIG_FILE "mldsa_config.h"

#define MLD_CONFIG_MULTILEVEL_WITH_SHARED
#define MLD_CONFIG_MONOBUILD_KEEP_SHARED_HEADERS
#define MLD_CONFIG_PARAMETER_SET 65
#include "mldsa_native.c"
#undef MLD_CONFIG_MULTILEVEL_WITH_SHARED
#undef MLD_CONFIG_MONOBUILD_KEEP_SHARED_HEADERS
#undef MLD_CONFIG_PARAMETER_SET

#define MLD_CONFIG_MULTILEVEL_NO_SHARED
#define MLD_CONFIG_PARAMETER_SET 87
#include "mldsa_native.c"
