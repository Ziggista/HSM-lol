#!/usr/bin/env bash
# The unsigned release: tools/release.sh OUT_DIR (--key SEED | --like DIR)
#
#   --key SEED   the project makes a release: the self-check is signed with
#                the project's release key (32 random bytes in a file).  That
#                key only shows that an image is the published one.  It can't
#                make a board run anything; only a board's own keys can.
#   --like DIR   anyone checks a release: build the same source and take the
#                self-check signature from the release in DIR.  That fails
#                unless the build is the same, byte for byte.
#
# Building your own?  Use --key with a seed of your own.
#
# The same source and the tools named in OUT_DIR/build-info.txt give the same
# image in any folder.  tools/sign-release.py then signs it for one board.
set -euo pipefail
usage() { sed -n '2,16p' "$0" >&2; exit 2; }
[[ $# -eq 3 ]] || usage
OUT=$(realpath -m "$1"); MODE=$2; FROM=$(realpath "$3")
[[ $MODE == --key || $MODE == --like ]] || usage
cd "$(dirname "$0")/.."
SRC=$PWD
PYTHON=${PYTHON:-python3}
FEATURES=${FEATURES:-rp2354a_raid,rsa,mldsa,applet-piv,applet-openpgp,approved-mode}
TABLE=${TABLE:-pt_2m_prod.json}
TARGET=thumbv8m.main-none-eabihf
[[ $FEATURES != *insecure* ]] || { echo "a release can't use an insecure-* feature" >&2; exit 1; }

COMMIT=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain) ]]; then
    [[ ${ALLOW_DIRTY:-} == 1 ]] || { echo "commit your changes first" >&2; exit 1; }
    COMMIT="$COMMIT with uncommitted changes"
fi
CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
SYSROOT=$(rustc --print sysroot)
# BUILD_DIR keeps the compiled crates for the next release (tools/modules.py).
if [[ -n ${BUILD_DIR:-} ]]; then
    mkdir -p "$BUILD_DIR"; WORK=$(realpath "$BUILD_DIR")
else
    WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
fi

# Folder names must not reach the image, from Rust or from C.
remap=()
for pair in "$SRC=/src" "$CARGO_HOME=/cargo" "$SYSROOT=/rust" "$WORK=/build"; do
    remap+=("\"--remap-path-prefix=$pair\"")
    export CFLAGS_thumbv8m_main_none_eabihf="${CFLAGS_thumbv8m_main_none_eabihf:-} -ffile-prefix-map=$pair"
done
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS PICO2HSM_IMAGE_VERSION PICO2HSM_MAX_SC_HSM_KEYS PICO2HSM_TBYB
export SOURCE_DATE_EPOCH=0 DEFMT_LOG=off CARGO_INCREMENTAL=0
CARGO_TARGET_DIR=$WORK cargo build --release --locked -p pico2hsm-firmware --bin pico2hsm \
    --no-default-features --features "$FEATURES" \
    --config "target.$TARGET.rustflags=[$(IFS=,; echo "${remap[*]}")]"

mkdir -p "$OUT"
NAME=pico2hsm-${FEATURES%%,*}-unsigned
ELF=$OUT/$NAME.elf
cp "$WORK/$TARGET/release/pico2hsm" "$ELF"
if [[ $MODE == --key ]]; then
    "$PYTHON" tools/sign-firmware.py "$ELF" --key "$FROM"
else
    "$PYTHON" tools/sign-firmware.py "$ELF" --signature-from "$FROM/$NAME.elf"
fi
"$PYTHON" tools/sign-firmware.py "$ELF" --flat "$OUT/$NAME.bin"
cp "boards/$TABLE" "$OUT/"
{
    echo "commit:   $COMMIT"
    echo "features: $FEATURES"
    echo "rust:     $(rustc --version)"
    echo "C:        $(${CC_thumbv8m_main_none_eabihf:-arm-none-eabi-gcc} --version | head -1)"
    "$PYTHON" tools/sign-firmware.py "$ELF" --check | sed 's/.*SHA-256/release key:/'
} > "$OUT/build-info.txt"
(cd "$OUT" && sha256sum "$NAME.bin" "$NAME.elf" "$TABLE" build-info.txt > SHA256SUMS && cat build-info.txt SHA256SUMS)
if [[ $MODE == --like ]]; then
    cmp "$OUT/$NAME.bin" "$FROM/$NAME.bin" && cmp "$OUT/$TABLE" "$FROM/$TABLE"
    echo "This source builds the release in $FROM, byte for byte."
fi
