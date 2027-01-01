#!/bin/sh
# Put the whole website together in the new folder OUT: the front page, with
# the design story in design/ and the firmware picker in firmware-picker/. GitHub runs this before publishing.
#   site/make-site.sh OUT && python3 -m http.server -d OUT
set -eu
out=${1:?usage: make-site.sh OUT}
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

mkdir "$out"
cp "$here/index.html" "$out/"
cp -R "$here/design" "$out/design"
"$root/firmware-picker/make-site.sh" "$out/firmware-picker"

python3 - "$root" "$out" <<'PY'
import pathlib, re, sys
root, out = map(pathlib.Path, sys.argv[1:])

# Every link from our own pages to a document on main must still lead somewhere.
for page in ("index.html", "design/index.html"):
    text = (out / page).read_text(encoding="utf-8")
    paths = re.findall(r'href="https://github\.com/Ziggista/HSM-lol/blob/main/([^"#]+)', text)
    gone = [p for p in paths if not (root / p).is_file()]
    if gone or not paths:
        sys.exit(f"site/{page}: links to missing files: {gone or 'no links found'}")

# The way back from the picker to the front page.
picker = out / "firmware-picker/index.html"
text, mark = picker.read_text(encoding="utf-8"), '<header><div class="wide">'
if text.count(mark) != 1:
    sys.exit("firmware-picker/index.html: no single place for the link back")
picker.write_text(text.replace(mark, mark + '<p style="margin-bottom:16px"><a href="../">About the box, and all documents</a></p>'), encoding="utf-8")
PY
