#!/bin/bash
# Keys, signatures, refusals and a small CA through the driver, on a FRESH
# simulated board that pcscd shows as a card.  Wipes that board.
#   MODULE=…/libpico2hsm_pkcs11.so PROVIDER=…/pkcs11.so [OPENSSL=openssl]
#   [W72=1 also try the W72] [NOPRESS=file that stops the simulated presses] run.sh
# Needs pkcs11-tool from OpenSC 0.27, OpenSSL 3.5, pkcs11-provider 1.3.
set -u
: "${MODULE:?}" "${PROVIDER:?}"; O=${OPENSSL:-openssl}; PIN=648219
export PICO2HSM_PROMPT=0
W=$(mktemp -d); cd "$W" || exit 1; bad=0
ok()  { local n=$1; shift; if "$@" > log 2>&1; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
no()  { local n=$1 why=$2; shift 2; if ! "$@" > log 2>&1 && grep -q "$why" log; then echo "ok    $n"; else echo "FAIL  $n"; tail -3 log; bad=1; fi; }
p11() { pkcs11-tool --module "$MODULE" --login --pin $PIN "$@"; }
gen() { p11 --keypairgen --key-type ML-DSA-65 --id "$1" --label "$2"; }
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

ok "set up the board" sc-hsm-tool --initialize --so-pin 3537363231383830 --pin $PIN
ok "make a key" gen 02 one
PICO2HSM_ALLOW_HASH=1 ok "make a key that may sign a hash" gen 03 long
echo hello > m; echo hellp > m2; head -c 9000 /dev/urandom > big
ok "sign" sign 02 m m.sig
ok "verify" check 02 m m.sig
no "refuse a changed message" "nvalid signature" check 02 m2 m.sig
no "refuse a long message" DATA_LEN_RANGE sign 02 big big.sig
ok "sign a long message with the other key" sign 03 big big.sig
ok "verify it" check 03 big big.sig
no "refuse a wrong PIN" PIN_INCORRECT pkcs11-tool --module "$MODULE" --login --pin 648210 -O
if [ -n "${NOPRESS:-}" ]; then
    touch "$NOPRESS"; no "refuse without a press" 0x200 sign 02 m x.sig; rm "$NOPRESS"
fi
cas="one"
if [ -n "${W72:-}" ]; then
    PICO2HSM_NEW_KEYS=w72 ok "make a key in the W72" gen 04 chip; cas="one chip"
fi

printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n' > ca.ext
printf 'basicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\n' > leaf.ext
$O req -x509 -newkey ML-DSA-65 -nodes -keyout root.key -out root.pem -subj "/CN=Test Root" -days 30 2> log
$O req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout leaf.key -out leaf.csr -subj "/CN=leaf.lab" 2> log
for k in $cas; do
    u="pkcs11:object=$k;type=private?pin-value=$PIN"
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
