# Two HSMs in containers

Runs two copies of the DIY HSM in Docker, without any hardware. **For practice with throwaway keys only.**

| Container | What it is | How you use it |
| --- | --- | --- |
| `ca` | A certificate authority: a root and an issuing CA, both ML-DSA-65 | `docker compose exec` with the `ca` command |
| `pkcs11` | An HSM for other software, empty at first | OpenSSL, `pkcs11-tool` and others, through PKCS#11 |

Each has its own keys, PINs and storage. Neither has a network connection.

## Firmware

Both run the same firmware: the project's release for board version 3, unsigned, in [firmware/](firmware/). It runs in [rp2350sim](https://github.com/akhenakh/rp2350sim), an emulator of the board's chip. The mode is not in the firmware. `HSM_MODE` in [compose.yaml](compose.yaml) sets what runs around it.

- `build-info.txt` has the exact source commit and build options. To rebuild it, see "Build it yourself" in [mldsa-firmware](../mldsa-firmware/README.md).
- The emulator is patched ([emulator/](emulator/)). The important change is **real random numbers**: the original repeats the same ones after every start, so keys would be guessable.
- There is no secure chip (SE052F) in the emulated board. `docker compose exec ca hsm-tool status` says so.

## Start

You need Docker with Compose, and an internet connection for the first build.

```sh
git clone https://github.com/Ziggista/HSM-lol && cd HSM-lol/containers
docker compose up -d --build --wait
```

The first start takes about 3 minutes, because the CA makes its keys and certificates. Later starts take about 20 seconds. `docker compose logs -f` shows progress.

## Use the CA

```sh
docker compose exec -T ca ca root > root.pem                          # install this where you want it trusted
docker compose exec -T ca ca sign --purpose server < web.csr > web.pem    # the certificate, then the issuing CA's
docker compose exec -T ca ca revoke < web.pem
docker compose exec -T ca ca list
docker compose exec -T ca ca crl                                      # renew the revocation lists, which last 30 days
```

In Windows PowerShell, `<` doesn't work. Use `Get-Content web.csr | docker compose exec -T ca ca sign > web.pem`.

Certificates say where their revocation list is, and that can't be changed later. Set these in a file called `.env` **before the first start**:

| Setting | Default | |
| --- | --- | --- |
| `CA_NAME` | `Lab` | gives "Lab Root CA" and "Lab Issuing CA" |
| `CA_URL` | `http://pki.lab:8080` | where the lists will be; you point that name at this computer |
| `CA_APPROVE` | `auto` | `ask`: see "The APPROVE button" |

`docker compose --profile web up -d` serves the lists and CA certificates at port 8080, on this computer only. Change `ports` in `compose.yaml` to open it to your network.

## Use the PKCS#11 HSM

`client` is a third container for trying it. It gets the HSM's socket and the PIN, and none of its files.

```sh
export PIN=$(docker compose exec -T pkcs11 cat /state/pins/pin)
docker compose run --rm -e PIN client
```

Inside it:

```sh
p11 --keypairgen --key-type ML-DSA-65 --id 02 --label issuing
P11_DRIVER=opensc p11 --keypairgen --key-type EC:prime256v1 --id 0a --label web    # RSA, P-256, P-384
p11 -O                                                                             # list keys

printf %s "$PIN" > /tmp/pin
openssl req -new -key "pkcs11:object=issuing;type=private?pin-source=file:/tmp/pin" -subj "/CN=My Issuing CA"
```

Have the first container sign that request, and the PKCS#11 HSM is a CA under your root:

```sh
docker compose exec -T ca ca sign-ca < sub.csr > sub.pem
```

**Your own software** needs three things in its container:

1. the volume `hsm_pkcs11-socket`, mounted at `/run/pcscd`
2. a driver: `/opt/hsm/libpico2hsm_pkcs11.so` from this image for ML-DSA, or OpenSC's `opensc-pkcs11.so` for RSA, P-256 and P-384
3. the library `libpcsclite1`

The easiest way is to build it `FROM hsm-lab`. Only one program can use an HSM at a time.

## The APPROVE button

On the real board, someone presses a button for each signature. Here each press is simulated, so anything that has the PIN can sign. To decide each time, set `CA_APPROVE=ask` or `PKCS11_APPROVE=ask` in `.env` and run `docker compose up -d`. Each signature then waits until you run this, and is refused if you don't within about 4 minutes:

```sh
docker compose exec ca hsm-approve
```

Run early, it approves the next signature instead.

## Keep in mind

- **It is not a secure HSM.** The keys, PINs and "fuses" are files in the volumes `hsm_ca-state` and `hsm_pkcs11-state`. Anyone who controls Docker on this computer can copy them. On a real board they stay in the chip.
- **`docker compose down` keeps your keys. `docker compose down -v` deletes them for good.**
- A copy of a state volume is a full backup. Stop the container before you copy it.
- It is slow: a PIN check takes about 12 seconds and an ML-DSA signature about 3. RSA key generation takes several minutes.
- Three wrong PINs in a row block the PIN.
- An ML-DSA key signs up to about 4,000 bytes, so a revocation list holds roughly 100 certificates.

## Test

```sh
./test.sh
```

It checks both HSMs in about 2 minutes: keys, signatures, a refused wrong PIN, issuing, revoking, and the CA signing the PKCS#11 HSM's request. It leaves a test key and two test certificates behind.

Tested on 64-bit Intel/AMD Linux with Docker 29. Docker Desktop on Windows or Mac should work but hasn't been tried.
