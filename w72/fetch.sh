#!/bin/sh
# Get NXP's sources, at the commits this firmware was written against, into
# w72/nxp/ (not in git).  Most of it is BSD-3-Clause.  The enclave firmware
# (firmware/KW47_A2_1_SDKFW4_0.h) is under NXP's own licence: read
# nxp/sss/firmware/LICENSE before you pass on an image that contains it.
set -eu
cd "$(dirname "$0")"
mkdir -p nxp
get() { # directory, repository, commit, paths
    d=nxp/$1 url=https://github.com/nxp-mcuxpresso/$2 commit=$3
    shift 3
    if [ ! -d "$d/.git" ]; then
        git init -q "$d"
        git -C "$d" remote add origin "$url"
        git -C "$d" sparse-checkout set --no-cone "$@"
    fi
    git -C "$d" fetch -q --depth 1 --filter=blob:none origin "$commit"
    git -C "$d" checkout -q --detach "$commit"
}
get sss mcux-secure-subsystem 85d75f331839b7b4436167e8d0897b1f15caac5b /inc/ /src/ /firmware/ /LICENSE &
get core mcuxsdk-core 3f0d3b387868a169bbe4eae184641a731a799667 \
    /drivers/common/ /drivers/elemu/ /drivers/flash_k4/ /drivers/gpio/ /drivers/lpspi/ /drivers/port/ &
get devices mcux-devices-mcx eff1a82858b950aabbd92b00c08167ef659a9379 \
    /MCXW/MCXW727A/ /MCXW/periph3/ /MCXW/MCXW727C/drivers/ &
get cmsis mcu-sdk-cmsis 6cadb0dd51370a6460989b60cc94755316da9714 /Core/Include/ &
wait
for f in nxp/sss/src/sscp/fsl_sss_sscp.c nxp/core/drivers/lpspi/fsl_lpspi.c \
    nxp/devices/MCXW/periph3/PERI_LPSPI.h nxp/cmsis/Core/Include/core_cm33.h; do
    [ -f "$f" ] || { echo "missing: $f" >&2; exit 1; }
done
# The host tests compile against copies of these.
for f in vendor/sss/*.h; do
    n=$(basename "$f")
    cmp "$f" "$(find nxp/sss/inc -name "$n")"
done
echo "NXP's sources are in w72/nxp"
