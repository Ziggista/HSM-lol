# Factory files. Run from the repository's top folder inside KiCad 9
set -e; D=hsm-board-v6/soft-keys; N=HSM6-soft-keys; T=/tmp/gerb; rm -rf $T; mkdir -p $T
kicad-cli pcb export gerbers --layers F.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o $T/ $D/kicad/$N.kicad_pcb >/dev/null
kicad-cli pcb export drill --excellon-separate-th -o $T/ $D/kicad/$N.kicad_pcb >/dev/null
python3 -c "import zipfile,glob,os;z=zipfile.ZipFile('$D/fab/$N-gerbers.zip','w',zipfile.ZIP_DEFLATED);[z.write(f,os.path.basename(f)) for f in sorted(glob.glob('$T/*'))]"
kicad-cli sch export pdf -o $D/schematic.pdf $D/kicad/$N.kicad_sch >/dev/null; python3 $D/scripts/fab.py
