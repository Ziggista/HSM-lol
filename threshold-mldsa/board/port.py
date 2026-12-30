"""Copies the vendored crates and patches the copy to build without std. Use: port.py VENDOR CARGO_TOML OUT

Upstream wipes 256 to 640 KiB of stack after a step, more than the board has. The copy wipes 16 KiB, so that the
measured stack is what a step uses. A real port would set each depth to the measured one, plus a margin."""
import pathlib
import re
import shutil
import sys

vendor, manifest, out = map(pathlib.Path, sys.argv[1:])
PRELUDE = [
    "#[allow(unused_imports)]",
    "use alloc::{borrow::ToOwned, boxed::Box, format, string::String, vec, vec::Vec};",
]
for name in ("ct", "gauss", "kem", "mldsa", "rime"):
    shutil.copytree(vendor / name / "src", out / name / "src", dirs_exist_ok=True)
    if (vendor / name / "build.rs").exists():
        shutil.copy(vendor / name / "build.rs", out / name)
    # The crates' own tests and benches are left out.
    text = (vendor / name / "Cargo.toml").read_text()
    parts = re.split(r"(?m)^(?=\[)", text)
    drop = ("[dev-dependencies", "[[bench", "[[test", "[[example")
    keep = [p for p in parts if not p.startswith(drop) and "dev-dependencies]" not in p.split("\n")[0]]
    (out / name / "Cargo.toml").write_text("".join(keep))
    if name not in ("gauss", "rime"):
        continue
    for path in (out / name / "src").rglob("*.rs"):
        lines, at = path.read_text().split("\n"), 0
        while at < len(lines) and (lines[at].startswith(("//!", "#![")) or not lines[at].strip()):
            at += 1
        lines[at:at] = (["extern crate alloc;"] if path.name == "lib.rs" else []) + PRELUDE
        if path.name == "lib.rs":
            first = next(i for i, l in enumerate(lines) if not l.startswith("//!"))
            lines.insert(first, "#![no_std]")
        path.write_text("\n".join(lines))
wipe = out / "rime/src/wipe.rs"
text, count = re.subn(r"(?m)^(pub\(crate\) const (?:STEP|DEEP|VERIFYING): usize = )\d+", r"\g<1>16", wipe.read_text())
assert count == 3
wipe.write_text(text)
text = manifest.read_text()
text = re.sub(r"(?ms)^members = \[.*?\]", 'members = ["ct", "gauss", "kem", "mldsa", "rime", "replay"]', text)
text = re.sub(r"(?m)^harness = .*\n", "", text).replace('"vendor/', '"')
text = text.replace('num-bigint = "0.5"', 'num-bigint = { version = "0.5", default-features = false }')
(out / "Cargo.toml").write_text(text)
