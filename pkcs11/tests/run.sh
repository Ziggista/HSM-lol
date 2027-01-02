#!/bin/bash
# Keys, signatures, ML-KEM, refusals and a small CA through the driver, on a FRESH
# simulated board that pcscd shows as a card.  Wipes that board.
#   MODULE=…/libpico2hsm_pkcs11.so PROVIDER=…/pkcs11.so [OPENSSL=openssl]
#   [KEYS=file: the board has keys and this is its PICO2HSM_SIM_PINS (and PICO2HSM_SIM_SENT is set); no PIN is sent]
#   [W72=1 also try the W72] [NOPRESS=file that stops the simulated presses] run.sh
# Needs pkcs11-tool from OpenSC 0.27, OpenSSL 3.5, pkcs11-provider 1.3.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
: "${MODULE:?}" "${PROVIDER:?}"; O=${OPENSSL:-openssl}; PIN=648219; SO=3537363231383830
login="--login --pin $PIN"; q="?pin-value=$PIN"; kempin=$PIN
export PICO2HSM_PROMPT=0
W=$(mktemp -d); cd "$W" || exit 1; bad=0
ok()  { local n=$1; shift; if "$@" > log 2>&1; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
no()  { local n=$1 why=$2; shift 2; if ! "$@" > log 2>&1 && grep -q "$why" log; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
types() { printf 'USER PIN=%s\nSO PIN=%s\n' "$1" $SO > "$KEYS"; }
if [ -n "${KEYS:-}" ]; then login=--login; q=; kempin=; types $PIN; fi
# shellcheck disable=SC2086
p11() { pkcs11-tool --module "$MODULE" $login "$@"; }
gen() { p11 --keypairgen --key-type "${3:-ML-DSA-87}" --id "$1" --label "$2"; }
sign() { p11 --sign -m ML-DSA --id "$1" -i "$2" -o "$3"; }
check() { p11 --verify -m ML-DSA --id "$1" -i "$2" --signature-file "$3"; }
cat > p.cnf <<C
openssl_conf = init
[init]
providers = prov
[prov]
default = d
pkcs11 = p
[d]
activate = 1
[p]
module = $PROVIDER
pkcs11-module-path = $MODULE
activate = 1
C
hsm() { OPENSSL_CONF=$W/p.cnf $O "$@"; }

if [ -n "${KEYS:-}" ]; then
    ca() { echo yes | python3 "$HERE/../../tools/python/mldsa-ca.py" "$@"; }
    ok "set up the board, its PINs typed on it" ca set-up
else
    ok "set up the board" sc-hsm-tool --initialize --so-pin $SO --pin $PIN
fi
ok "make a key" gen 02 one
PICO2HSM_ALLOW_HASH=1 ok "make a key that may sign a hash" gen 03 long
echo hello > m; echo hellp > m2; head -c 9000 /dev/urandom > big
ok "sign" sign 02 m m.sig
ok "verify" check 02 m m.sig
no "refuse a changed message" "nvalid signature" check 02 m2 m.sig
no "refuse a long message" DATA_LEN_RANGE sign 02 big big.sig
ok "sign a long message with the other key" sign 03 big big.sig
ok "verify it" check 03 big big.sig
ok "make an ML-DSA-65 key" gen 05 older ML-DSA-65
ok "sign with it" sign 05 m m5.sig
ok "verify it" check 05 m m5.sig
no "refuse the other key's signature" "SIGNATURE_LEN_RANGE\|nvalid signature" check 05 m m.sig
for set in 1024 768; do
    n=0${set%"${set#?}"}  # key 01 or 07
    u="pkcs11:object=kem$set;type=private$q"
    ok "ML-KEM-$set: make a key" gen "$n" kem$set ML-KEM-$set
    ok "ML-KEM-$set: its public key" hsm pkey -in "$u" -pubout -out kem.pub
    ok "ML-KEM-$set: OpenSSL encapsulates" $O pkeyutl -encap -pubin -inkey kem.pub -out ct -secret s1
    ok "ML-KEM-$set: the board decapsulates" hsm pkeyutl -decap -inkey "$u" -in ct -secret s2
    ok "ML-KEM-$set: the same secret" cmp s1 s2
    { printf '\377'; tail -c +2 ct; } > ct2
    ok "ML-KEM-$set: a changed one" hsm pkeyutl -decap -inkey "$u" -in ct2 -secret s3
    no "ML-KEM-$set: gives another secret" differ cmp s1 s3
    no "ML-KEM-$set: no signature with it" "." sign "$n" m x.sig
done
ok "ML-KEM through the function list" python3 "$HERE/kem.py" "$MODULE" "$kempin" 01
if [ -n "${KEYS:-}" ]; then
    types 648210; no "refuse a wrong PIN" PIN_INCORRECT p11 -O
    : > "$KEYS"; no "cancelled on the box" FUNCTION_CANCELED p11 -O; types $PIN
    grep -aq $PIN "$PICO2HSM_SIM_SENT" && { echo "FAIL  a PIN was sent"; bad=1; }
    no "never send a PIN" PIN_INVALID pkcs11-tool --module "$MODULE" --login --pin $PIN -O
    grep -aq $PIN "$PICO2HSM_SIM_SENT" && { echo "FAIL  a PIN was sent"; bad=1; }
    ok "change the PIN on the box" ca change-pin
else
    no "refuse a wrong PIN" PIN_INCORRECT pkcs11-tool --module "$MODULE" --login --pin 648210 -O
fi
if [ -n "${NOPRESS:-}" ]; then
    touch "$NOPRESS"; no "refuse without a press" 0x200 sign 02 m x.sig
    no "refuse to decapsulate without a press" 0x200 python3 "$HERE/kem.py" "$MODULE" "$kempin" 01; rm "$NOPRESS"
fi
cas="one older"
if [ -n "${W72:-}" ]; then
    PICO2HSM_NEW_KEYS=w72 ok "make a key in the W72" gen 04 chip ML-DSA-87; cas="one older chip"
fi

printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n' > ca.ext
printf 'basicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\n' > leaf.ext
$O req -x509 -newkey ML-DSA-87 -nodes -keyout root.key -out root.pem -subj "/CN=Test Root" -days 30 2> log
$O req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout leaf.key -out leaf.csr -subj "/CN=leaf.lab" 2> log
for k in $cas; do
    u="pkcs11:object=$k;type=private$q"
    ok "$k: request" hsm req -new -key "$u" -subj "/CN=Test $k" -out $k.csr
    ok "$k: root signs it" $O x509 -req -in $k.csr -CA root.pem -CAkey root.key -days 20 -extfile ca.ext -out $k.pem
    ok "$k: issue" hsm x509 -req -in leaf.csr -CA $k.pem -CAkey "$u" -days 9 -extfile leaf.ext -out leaf-$k.pem
    ok "$k: the chain verifies" $O verify -purpose sslserver -CAfile root.pem -untrusted $k.pem leaf-$k.pem
    mkdir $k; touch $k/index; echo 01 > $k/number
    { cat p.cnf; printf '[ca]\ndefault_ca=c\n[c]\ndatabase=%s/index\ncrlnumber=%s/number\ndefault_md=default\ndefault_crl_days=9\n' $k $k; } > $k.cnf
    ok "$k: revoke" env OPENSSL_CONF=$W/$k.cnf $O ca -config $k.cnf -revoke leaf-$k.pem -cert $k.pem -keyfile "$u"
    ok "$k: revocation list" env OPENSSL_CONF=$W/$k.cnf $O ca -config $k.cnf -gencrl -cert $k.pem -keyfile "$u" -out $k.crl
    no "$k: the revoked one is refused" revoked $O verify -crl_check -CAfile root.pem -untrusted $k.pem -CRLfile $k.crl leaf-$k.pem
done
rm -r "$W"
[ $bad = 0 ] && echo PASS || { echo FAILED; exit 1; }
