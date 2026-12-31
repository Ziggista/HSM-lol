#!/bin/bash
# Fetch OpenBao and its PKCS#11 plugin at fixed commits, patch and build them.
#   build.sh [output folder, default ./bin]     needs git, gcc and Go 1.27
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${1:-bin}"; out=$(cd "${1:-bin}" && pwd)
src=$(mktemp -d); trap 'chmod -R u+w "$src"; rm -rf "$src"' EXIT

fetch() { # folder, repository, commit
    git init -q "$src/$1"
    git -C "$src/$1" fetch -q --depth 1 "https://github.com/openbao/$2" "$3"
    git -C "$src/$1" checkout -q FETCH_HEAD
}
fetch openbao openbao d4c90227aed1b223f313500d5aaccef7c39fdc3f                # v2.7.4
fetch wrapping go-kms-wrapping 7e06353a194cbf6a74e0ef2408bd0787ea4ede76       # kms/pkcs11/v2.3.0
fetch plugins openbao-plugins 87722a82b3dbac3a22410100058543f9dfe6e467        # kms-pkcs11-v0.4.0

git -C "$src/openbao" apply "$here/patches/openbao.patch"
git -C "$src/wrapping" apply "$here/patches/go-kms-wrapping.patch"

cd "$src/plugins"
go mod edit -replace github.com/openbao/go-kms-wrapping/kms/pkcs11/v2=../wrapping/kms/pkcs11
CGO_ENABLED=1 go build -trimpath -ldflags "-s -w" -o "$out/openbao-plugin-kms-pkcs11" ./kms/pkcs11/cmd

cd "$src/openbao"
v=github.com/openbao/openbao/v2/internal/version
CGO_ENABLED=0 go build -trimpath -ldflags "-s -w -X $v.fullVersion=2.7.4 -X $v.VersionMetadata=hsm -X $v.GitCommit=d4c90227aed1b223f313500d5aaccef7c39fdc3f" -o "$out/bao" .

cd "$out" && sha256sum bao openbao-plugin-kms-pkcs11
