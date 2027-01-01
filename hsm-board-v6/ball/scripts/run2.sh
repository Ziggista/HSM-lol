sh run1.sh 2>&1 | grep -v "silk\|Font" | tail -5; python3 -u tools/gen6b_pcb.py ; sh drc.sh
