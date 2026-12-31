#!/bin/bash
# PINs typed on the keys of "Large", with mldsa-ca.py and with OpenSC, on a FRESH
# emulated board.  Wipes that board.  pcscd has to use pinpad_ifd.c, and
# emulator_bridge.py --stm32u5 --keys to run with the same two files:
#   PICO2HSM_SIM_PINS=… PICO2HSM_SIM_SENT=… pin_pad.sh
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
: "${PICO2HSM_SIM_PINS:?}" "${PICO2HSM_SIM_SENT:?}"
W=$(mktemp -d); cd "$W" || exit 1; bad=0
ok() { local n=$1 why=$2; shift 2; if "$@" > log 2>&1 && grep -q "$why" log; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
no() { local n=$1 why=$2; shift 2; if ! "$@" > log 2>&1 && grep -q "$why" log; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
ca() { echo yes | python3 "$HERE/../../tools/python/mldsa-ca.py" "$@"; }
types() { printf '%s\n' "$@" > "$PICO2HSM_SIM_PINS"; }
unseen() { python3 - "$PICO2HSM_SIM_SENT" "$@" <<'P'
import sys
sent = open(sys.argv[1], "rb").read()
assert sent, "nothing was recorded"
for p in sys.argv[2:]:
    assert p.encode() not in sent and bytes.fromhex(p) not in sent, "a PIN was sent"
print("none")
P
}
U="USER PIN=64A21F" S="SO PIN=57621880ABCDEF01"

types "$U" "$S"
ok "set up" "set up" ca set-up
ok "status names the keys" "PINs come from the box's keys only" ca status
types "USER PIN=64A210"; no "a wrong PIN" "2 attempts left" ca keygen --key 1 --pub k
types; no "cancelled" "no PIN attempt was used up" ca keygen --key 1 --pub k
types "$U" "$S" "NEW USER PIN=111111" "REPEAT USER PIN=111112"
no "two new PINs that differ" "nothing was changed" ca change-pin
types "$S" "USER PIN=0123456789ABCDEF"; ok "a new user PIN from the officer" changed ca new-user-pin
types "OLD USER PIN=0123456789ABCDEF" "$U"; ok "change it" changed ca change-pin
types "$U"; ok "a key and" "ML-DSA-87 key 1" ca keygen --key 1 --pub k
ok "a root certificate" "wrote root.pem" ca root --key 1 --cn Lab --days 30 --out root.pem

ok "OpenSC: sees the PIN pad" "PIN pad present" pkcs11-tool -L
echo hello > m
ok "OpenSC: a key" "384 bits" pkcs11-tool --login --keypairgen --key-type EC:secp384r1 --id 05 --label ec
ok "OpenSC: sign" "" pkcs11-tool --login --sign -m ECDSA-SHA384 --id 05 -i m -o m.sig --signature-format openssl
ok "OpenSC: its public key" "" pkcs11-tool --read-object --type pubkey --id 05 -o p.der
ok "OpenSSL verifies it" "Verified OK" openssl dgst -sha384 -verify p.der -keyform DER -signature m.sig m
types; no "OpenSC: cancelled" "C_Login failed" pkcs11-tool --login -O
types "$U" "NEW USER PIN=123456" "REPEAT USER PIN=123456"
ok "OpenSC: change the PIN" "successfully changed" pkcs11-tool --change-pin
types "USER PIN=123456"; ok "OpenSC: the new one" "ec" pkcs11-tool --login -O
ok "no PIN crossed" none unseen 64A21F 64A210 57621880ABCDEF01 0123456789ABCDEF 111111 111112 123456
no "a PIN over USB" "C_Login failed" pkcs11-tool --login --pin 123456 -O

back() { echo | python3 "$HERE/../../tools/python/mldsa-ca.py" pins-from box; }     # its PIN on the box again
types "$S"; ok "let the computer send PINs" "from the computer too" ca pins-from pc
ok "then it may" "ec" pkcs11-tool --login --pin 123456 -O
ok "and back" "box's keys only" back
no "then not" "C_Login failed" pkcs11-tool --login --pin 123456 -O
rm -r "$W"
[ $bad = 0 ] && echo PASS || { echo FAILED; exit 1; }
