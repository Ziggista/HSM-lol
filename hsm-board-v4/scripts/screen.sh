# Adds the optional screen group to the version 4 board made by gen4_sch.py and check4.sh.
# Copy that result from v4/ to v4base/ first. Run the first two lines outside the KiCad 9 container and the rest inside it.
python3 tools/screen_sch.py v4base/RP2354.kicad_sch v4/RP2354.kicad_sch screenpaths.json
gcc -O2 -static -o tools/pathfind tools/pathfind.c -lm
python3 tools/screen_pcb.py v4 8 1.3 2     # via cost, back-layer cost, extra cost round the main chip
cd v4; kicad-cli pcb drc --schematic-parity --severity-all --format json -o /w/drc4.json RP2354.kicad_pcb
