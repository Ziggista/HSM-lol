#!/bin/bash
# Try both running HSMs with throwaway keys (about 2 minutes).
# Leaves a test key on the PKCS#11 HSM and two test certificates in the CA's records.
#   docker compose up -d --wait && ./test.sh
set -u
cd "$(dirname "$0")"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
export MSYS_NO_PATHCONV=1      # Git Bash on Windows: leave paths alone
ID=$(printf '%02x' $((RANDOM % 200 + 20))); LABEL=test-$ID
KEY="pkcs11:object=$LABEL;type=private?pin-source=file:/tmp/pin"
export PIN; PIN=$(docker compose exec -T pkcs11 cat /state/pins/pin)
ca()     { docker compose exec -T ca ca "$@"; }
# Other software: it has the PIN and the PKCS#11 HSM's socket, and none of its files.
client() { docker compose run --rm -T -e PIN -e P11_DRIVER="${DRIVER:-mldsa}" client bash -euc "$1"; }
ok()     { local n=$1; shift; if "$@" > "$W/log.$BASHPID" 2>&1; then echo "ok    $n"; else echo "FAIL  $n"; tail -4 "$W/log.$BASHPID"; touch "$W/bad"; fi; }
no()     { local n=$1 why=$2; shift 2; if ! "$@" > "$W/log.$BASHPID" 2>&1 && grep -q "$why" "$W/log.$BASHPID"; then echo "ok    $n"; else echo "FAIL  $n"; tail -4 "$W/log.$BASHPID"; touch "$W/bad"; fi; }

ca_side() {
    client 'openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout /dev/null \
        -subj /CN=web.lab -addext subjectAltName=DNS:web.lab 2>/dev/null' > "$W/web.csr"
    sign() { ca sign --purpose server < "$W/web.csr" > "$W/web.pem"; }
    check() { { cat "$W/root.pem"; echo @@; cat "$W/web.pem"; echo @@; docker compose exec -T ca cat /public/issuing.pem; echo @@
                docker compose exec -T ca openssl crl -inform DER -in /public/issuing.crl; } | client '
            cd /tmp; awk "BEGIN { n = 1 } /^@@/ { n++; next } { print > (\"p\" n) }"
            openssl verify -purpose sslserver -verify_hostname web.lab -crl_check -CAfile p1 -untrusted p3 -CRLfile p4 p2'; }
    ok "CA: sign a certificate for web.lab" sign
    ok "CA: it verifies, and is not revoked" check
    revoke() { ca revoke < "$W/web.pem"; }
    ok "CA: revoke it" revoke
    no "CA: it is refused after that" revoked check
}

p11_side() {
    ok "PKCS#11: make an ML-DSA-65 key" client "p11 --keypairgen --key-type ML-DSA-65 --id $ID --label $LABEL"
    ok "PKCS#11: sign and verify" client "cd /tmp; echo hello > m
        p11 --sign -m ML-DSA --id $ID -i m -o s; p11 --verify -m ML-DSA --id $ID -i m --signature-file s"
    PIN=0000000000 no "PKCS#11: refuse a wrong PIN" PIN_INCORRECT client "p11 -O"
    request() { client "printf %s \"\$PIN\" > /tmp/pin; openssl req -new -key '$KEY' -subj '/CN=Test Issuing CA'" > "$W/sub.csr"; }
    ok "OpenSSL: request a CA certificate for that key" request
}

ca root > "$W/root.pem"
ca_side & p11_side & wait
both() { ca sign-ca < "$W/sub.csr" > "$W/sub.pem"; }
ok "both: the CA signs the PKCS#11 HSM's request" both
issue() { { cat "$W/root.pem"; echo @@; cat "$W/sub.pem"; } | client "
        cd /tmp; printf %s \"\$PIN\" > pin; awk 'BEGIN { n = 1 } /^@@/ { n++; next } { print > (\"p\" n) }'
        openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout k -subj /CN=leaf.lab -out r 2>/dev/null
        openssl x509 -req -in r -CA p2 -CAkey '$KEY' -days 9 -out c
        openssl verify -CAfile p1 -untrusted p2 c"; }
ok "both: OpenSSL issues with the PKCS#11 key, and the chain verifies" issue
[[ ! -e $W/bad ]] && echo PASS || { echo FAILED; exit 1; }
