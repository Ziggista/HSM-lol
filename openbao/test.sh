#!/bin/bash
# A CA and auto-unseal on the patched OpenBao, both with keys in a PKCS#11
# token, in one OpenBao server. Without MODULE it uses the software test token.
#   BAO=…/bao PLUGIN=…/plugin PYTHON=python3-with-cryptography-51 test.sh
#   [MODULE=…/driver.so PIN=… SLOT=0 CA_KEY=label UNSEAL_KEY=label BITS=87]
#   [STOCK=1 for an unpatched server with the patched plugin: no OCSP]
# With MODULE, the keys must exist and must not wait for APPROVE.
set -eEu
here=$(cd "$(dirname "$0")" && pwd)
: "${BAO:?}" "${PLUGIN:?}" "${PYTHON:=python3}" "${SLOT:=0}" "${BITS:=87}"
W=$(mktemp -d); pid=
trap '[ -z "$pid" ] || kill $pid 2>/dev/null || true; wait; rm -rf "$W"' EXIT
step() { echo "ok    $*"; }
fail() { trap - ERR; echo "FAIL  $*"; tail -${LINES_LOG:-15} "$W/log"; exit 1; }

if [ -z "${MODULE:-}" ]; then
    MODULE=$here/test-token/target/release/libtest_token.so PIN=123456
    CA_KEY=issuing UNSEAL_KEY=unseal
    export TEST_TOKEN_FILE=$W/token
    hex() { od -An -tx1 -v | tr -d ' \n'; }
    declare -A set=([44]=01 [65]=02 [87]=03)
    echo "dsa ${set[$BITS]} 02 $(printf issuing | hex) $(head -c32 /dev/urandom | hex)" > "$TEST_TOKEN_FILE"
    echo "kem 03 03 $(printf unseal | hex) $(head -c64 /dev/urandom | hex)" >> "$TEST_TOKEN_FILE"
fi
mkdir "$W/data" "$W/plugins"; cp "$PLUGIN" "$W/plugins/pkcs11"
port=$((20000 + RANDOM % 20000))
export BAO_ADDR=http://127.0.0.1:$port
cat > "$W/bao.hcl" <<C
plugin_directory = "$W/plugins"
plugin "kms" "pkcs11" {
  command = "pkcs11"
  version = "v0.4.0"
  sha256sum = "$(sha256sum "$PLUGIN" | cut -d' ' -f1)"
  args = ["-alias=hsm=$MODULE"]
}
seal "pkcs11" {
  lib = "hsm"
  slot = "$SLOT"
  pin = "$PIN"
  key_label = "$UNSEAL_KEY"
  mechanism = "ML_KEM"
}
storage "raft" {
  path = "$W/data"
  node_id = "one"
}
listener "tcp" {
  address = "127.0.0.1:$port"
  tls_disable = true
}
api_addr = "$BAO_ADDR"
cluster_addr = "http://127.0.0.1:$((port + 1))"
C
bao() { "$BAO" "$@"; }
start() {
    "$BAO" server -config="$W/bao.hcl" >> "$W/log" 2>&1 & pid=$!
    for _ in $(seq 100); do
        bao status > "$W/status" 2>&1 && return
        grep -q "Initialized .*false" "$W/status" && return
        kill -0 $pid 2>/dev/null || return 1
        sleep .3
    done
    return 1
}

start || fail "start"
bao operator init -recovery-shares=1 -recovery-threshold=1 -format=json > "$W/init" || fail "initialise"
export BAO_TOKEN; BAO_TOKEN=$("$PYTHON" -c 'import json,sys; print(json.load(open(sys.argv[1]))["root_token"])' "$W/init")
for _ in $(seq 50); do bao token lookup > /dev/null 2>&1 && break; sleep .2; done
bao status | grep -q "Sealed .*false" || fail "unseal"
step "storage is locked with the ML-KEM key"

# Not "{ … } || fail", which would switch set -e off inside.
trap 'fail "$now" >&3' ERR; exec 3>&1
now="set up the CA"
{
    bao secrets enable -path=root pki
    bao secrets tune -max-lease-ttl=87600h root
    bao write -field=certificate root/root/generate/internal common_name="Test Root" key_type=mldsa key_bits="$BITS" ttl=87600h > "$W/root.pem"
    bao secrets enable pki
    bao secrets tune -max-lease-ttl=43800h pki
    printf %s "$PIN" | bao write sys/external-keys/configs/hsm plugin=pkcs11 lib=hsm slot="$SLOT" pin=-
    bao write sys/external-keys/configs/hsm/keys/issuing label="$CA_KEY"
    bao write -f sys/external-keys/configs/hsm/keys/issuing/grants/pki
    bao write -field=csr pki/intermediate/generate/kms external_key_ref=hsm:issuing common_name="Test Issuing CA" > "$W/i.csr"
    bao write -field=certificate root/root/sign-intermediate csr=@"$W/i.csr" common_name="Test Issuing CA" ttl=43800h > "$W/i.pem"
    { cat "$W/i.pem"; echo; cat "$W/root.pem"; } > "$W/chain.pem"
    bao write pki/intermediate/set-signed certificate=@"$W/chain.pem"
    bao write pki/config/crl ocsp_disable=false auto_rebuild=false
} >> "$W/log" 2>&1
step "CA key in the token, its certificate signed by the root"

if [ -z "${STOCK:-}" ]; then
default=$(bao read -field=key_bits root/roles/none 2>/dev/null || { bao write root/roles/none key_type=mldsa > /dev/null; bao read -field=key_bits root/roles/none; })
[ "$default" = 87 ] || fail "default is ML-DSA-$default"
step "ML-DSA-87 is the default"
fi

issue() { # name: issue, revoke, fetch the list and the OCSP reply, check
    bao write pki/roles/web allow_any_name=true key_type=ec key_bits=384 > /dev/null
    bao write -format=json pki/issue/web common_name="$1" ttl=24h > "$W/leaf.json" || return 1
    "$PYTHON" - "$W" <<'P' || return 1
import json, sys
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.x509 import ocsp
w = sys.argv[1]
d = json.load(open(w + "/leaf.json"))["data"]
open(w + "/leaf.pem", "w").write(d["certificate"])
open(w + "/serial", "w").write(d["serial_number"])
load = x509.load_pem_x509_certificate
leaf, ca = load(d["certificate"].encode()), load(d["issuing_ca"].encode())
req = ocsp.OCSPRequestBuilder().add_certificate(leaf, ca, hashes.SHA256()).build()
open(w + "/ocsp.req", "wb").write(req.public_bytes(serialization.Encoding.DER))
P
    bao write pki/revoke serial_number="$(cat "$W/serial")" > /dev/null || return 1
    curl -sSf --noproxy 127.0.0.1 "$BAO_ADDR/v1/pki/crl/pem" -o "$W/crl.pem" || return 1
    curl -sSf --noproxy 127.0.0.1 -H "Content-Type: application/ocsp-request" --data-binary @"$W/ocsp.req" "$BAO_ADDR/v1/pki/ocsp" -o "$W/ocsp.der" || [ -n "${STOCK:-}" ] || return 1
    "$PYTHON" "$here/verify.py" "$W/root.pem" "$W/i.pem" "$W/leaf.pem" "$W/crl.pem" "$([ -n "${STOCK:-}" ] || echo "$W/ocsp.der")" "$BITS"
}
sizes=$(issue one.lab 2>> "$W/log") || fail "issue, revoke, CRL, OCSP"
step "issue, revoke, CRL$([ -n "${STOCK:-}" ] || echo " and OCSP"), checked by OpenSSL ($sizes)"

now="transit"
{
    bao write sys/external-keys/configs/hsm/keys/unseal label="$UNSEAL_KEY"
    bao write -f sys/external-keys/configs/hsm/keys/unseal/grants/transit
    bao secrets enable transit
    bao write transit/keys/kem type=external-key external_key_ref=hsm:unseal
    ct=$(bao write -field=ciphertext transit/encrypt/kem plaintext="$(printf secret | base64)")
    [ "$(bao write -field=plaintext transit/decrypt/kem ciphertext="$ct" | base64 -d)" = secret ]
} >> "$W/log" 2>&1
step "transit encrypts and decrypts with the ML-KEM key"

kill $pid; wait $pid || true; pid=
start || fail "restart"
for _ in $(seq 50); do bao token lookup > /dev/null 2>&1 && break; sleep .2; done
bao status | grep -q "Sealed .*false" || fail "unseal after a restart"
issue two.lab >> "$W/log" 2>&1 || fail "issue after a restart"
step "after a restart it unlocks by itself and issues again"
[ "$(pgrep -P $pid | wc -l)" = 1 ] || fail "more than one plugin process"
step "CA and unseal share one plugin process"

if [ -n "${TEST_TOKEN_FILE:-}" ]; then
    kill $pid; wait $pid || true; pid=
    sed -i "/^kem/s/ [0-9a-f]*$/ $(head -c64 /dev/urandom | hex)/" "$TEST_TOKEN_FILE"
    if start && bao status 2>/dev/null | grep -q "Sealed .*false"; then fail "it unlocked with the wrong key"; fi
    grep -q "message authentication failed" "$W/log" || fail "it stayed locked for another reason"
    step "with another ML-KEM key it stays locked"
fi
echo PASS
