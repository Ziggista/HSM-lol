#!/bin/sh
# Put the picker page together in the new folder OUT: checks the images
# against their checksums and adds the licence notices they must carry.
#   firmware-picker/make-site.sh OUT && python3 -m http.server -d OUT
set -eu
out=${1:?usage: make-site.sh OUT}
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

(cd "$here/images" && sha256sum --quiet -c SHA256SUMS)
mkdir "$out"
cp -R "$here/index.html" "$here/v3.webp" "$here/v5.webp" "$here/images" "$out/"

for f in LICENSE licenses/pico2hsm-MIT.txt licenses/pico2hsm-third-party-notices.md licenses/mldsa-native.txt licenses/rust-bsd-crates.txt; do
    printf '\n======== %s ========\n\n' "$f"
    cat "$root/$f"
done > "$out/licences.txt"

# The link to them, beside the link to the source.
python3 - "$out/index.html" <<'PY'
import pathlib, sys
page = pathlib.Path(sys.argv[1])
text, mark = page.read_text(encoding="utf-8"), '<p id="source"></p>'
if text.count(mark) != 1:
    sys.exit("index.html: no single place for the licence link")
page.write_text(text.replace(mark, mark + '<p><a href="licences.txt">Licences</a></p>'), encoding="utf-8")
PY
