#!/bin/bash
# Run NXP's own host code against the SE052F model that the driver's tests
# use (firmware/src/secure_chip/se05x/model.rs).
#   tools/se05x-check/run.sh <checkout of github.com/NXP/plug-and-trust-nano-package> <test binary>
# The test binary is the one `cargo test -p pico2hsm-firmware --lib --no-run` names.
set -euo pipefail
N=$(realpath "$1") BIN=$(realpath "$2") HERE=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT; cd "$T"
E=$N/examples
cp "$E/se05x_rotate_scp03_keys/src/ex_se05x_rotate_scp03_keys.c" rotate.c
cp "$E/se05x_mandate_scp03/src/ex_se05x_mandate_scp03.c" mandate.c
# The examples hold placeholder keys; use the published ones of the SE052F.
python3 -I - "$HERE/../../firmware/src/secure_chip/se05x/mod.rs" <<'P'
import re, sys
rust = open(sys.argv[1]).read()
for name in ("rotate.c", "mandate.c"):
    s = open(name).read()
    for k in ("enc", "mac", "dek"):
        hexes = re.search(k + r': \*b"((?:\\x\w\w){16})"', rust)[1].replace("\\x", ",0x")[1:]
        s = re.sub(r"(uint8_t\s+scp03_%s_key\[[^\]]*\]\s*=\s*)\{[^}]*\}" % k,
                   lambda m: m[1] + "{" + hexes + "}", s)
    open(name, "w").write(s)
P
build() {
  gcc -w -DT1oI2C -DT1oI2C_UM11225 -DWITH_PLATFORM_SCP03 -DEX_SE05X_USE_OPENSSL=1 \
    -DWITH_PlatformSCPRequest_REQUIRED -DWHAT="$2" -I"$N/lib/apdu" -I"$N/lib/apdu/scp03" \
    -I"$N/lib/apdu/scp03/openssl" -I"$N/lib/t1oi2c" -I"$N/lib/platform/linux" \
    "$N"/lib/apdu/{se05x_APDU_impl,se05x_tlv,smCom}.c "$N"/lib/apdu/scp03/*.c \
    "$N"/lib/apdu/scp03/openssl/*.c "$N"/lib/t1oi2c/*.c "$N/lib/platform/linux/sm_timer.c" \
    "$HERE/bus.c" "$HERE/main.c" "${@:3}" -lcrypto -o "$1"
}
build rotate ex_se05x_rotate_scp03_keys rotate.c
build mandate ex_se05x_mandate_scp03 mandate.c "$E/se05x_mandate_scp03/src/ex_se05x_userId_APDU.c"
export SE05X_SOCKET=$T/s SE05X_RUNS=4
"$BIN" --ignored --exact secure_chip::se05x::model::serve & P=$!
while [ ! -S s ]; do sleep 0.1; done
./rotate && ./mandate || { kill $P; exit 1; }
wait $P
