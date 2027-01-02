/* What NXP's SSS headers need of its fsl_common.h, for a PC. */
#ifndef HOST_FSL_COMMON_H
#define HOST_FSL_COMMON_H
#include <assert.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef int32_t status_t;
#define MAKE_VERSION(major, minor, bugfix) (((major) << 16) | ((minor) << 8) | (bugfix))
#endif
