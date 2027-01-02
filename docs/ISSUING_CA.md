# Running an issuing CA from the HSM

There are now three ways to use the HSM as an intermediate (issuing) CA. All
were tested with throwaway keys on a simulated board, never on real hardware.

| You want | Use | Keys |
|---|---|---|
| A few certificates by hand | `mldsa-ca.py` | ML-DSA-87 or -65 |
| OpenSSL, or your own scripts | OpenSSL 3.5 with pkcs11-provider, and a driver from the table below | all |
| A CA server that issues, revokes and publishes revocation lists | OpenBao 2.7 with its `kms-pkcs11` plugin, and this project's driver | ML-DSA-87 or -65 |

| Keys | Driver |
|---|---|
| ML-DSA-87 and -65, ML-KEM-1024 and -768; ML-DSA-87 in the ball board's W72 | this project's `pkcs11/` |
| RSA, P-384, P-521 | OpenSC's own `opensc-pkcs11`, unchanged |

Commands, settings and limits: [pkcs11/README.md](../pkcs11/README.md).

## With `mldsa-ca.py`

With more than one board plugged in, say which one every time: the tool stops
rather than guess. `mldsa-ca.py boards` lists them, and `--serial NUMBER`, or
`HSM_SERIAL` in the environment, chooses one. It works on Windows too, where the tool asks each board for its
number. A board that shows none is in use by another program or has older
firmware; `--reader NAME` takes that one.

The root key signs the intermediate. The addresses belong to the CA that
signs: where its revocation list and its certificate can be downloaded.

```sh
mldsa-ca.py keygen --key 2 --pub issuing.pub          # ML-DSA-87; --algorithm ml-dsa-65 for the smaller
mldsa-ca.py csr --key 2 --cn "Lab Issuing CA" --out issuing.csr
mldsa-ca.py intermediate --key 1 --ca root.pem --csr issuing.csr --out issuing.pem \
    --crl-url http://pki.lab/root.crl --issuer-url http://pki.lab/root.cer
mldsa-ca.py issue --key 2 --ca issuing.pem --csr web.csr --out web.pem --purpose server \
    --crl-url http://pki.lab/issuing.crl --issuer-url http://pki.lab/issuing.cer
mldsa-ca.py crl --key 2 --ca issuing.pem --revoke web.pem --out issuing.crl
```

- Purposes: `server`, `client`, `code`, `email`, `timestamp`, `ocsp`. Repeat
  `--purpose` for more than one.
- The addresses are `http://`, not `https://`: checking an https address could
  need the very certificate being checked.
- You publish the files at those addresses yourself. Convert them to DER first
  (`openssl x509 -outform DER`, `openssl crl -outform DER`).
- They can't be added to a certificate later.

An ML-KEM key can't sign a request, so its certificate is made from the public
key and a name you vouch for:

```sh
mldsa-ca.py keygen --key 4 --algorithm ml-kem-1024 --pub files.pub
mldsa-ca.py issue --key 2 --ca issuing.pem --public-key files.pub --cn "Lab Files" --out files.pem
```

## Decide before you make the CA key

- **ML-DSA-87 or -65?** 87 is the default and the one to use past 2030. Its
  certificates are about 2 KB larger. ML-DSA-65 keys made earlier go on working,
  and an ML-DSA-87 root can sign for them.
- **Main chip or W72?** `keygen --in-chip` makes the key in the ball board's W72.
  It never leaves that chip, so there is no backup. If the board breaks, the CA
  needs a new key and a new certificate from the root. So `root` refuses such a
  key. It has a PIN of its own, for which DIP switch 7 has to be on
  ([how](STM32H7.md#the-w72-and-switch-7)).
- **Will you revoke more than about 100 certificates?** The board signs up to
  about 4,000 bytes itself. A longer revocation list needs a key made with
  `--allow-hash`, and then the board can't tell what it signs. W72 keys can't
  do that.
- **Will it run unattended?** Each signature waits for a press of APPROVE.
  `mldsa-ca.py touch --key 2 off` ends that for one key. After that, whoever
  controls the logged-in computer can issue certificates. A lab server needs
  this; a CA you use by hand doesn't.

## What still limits it

- Few programs accept ML-DSA certificates yet. OpenSSL 3.5 does. For browsers
  and older systems, use a P-384 or RSA key.
- Only one program can use the board at a time. While OpenBao runs, the other
  tools can't reach it.
- EJBCA's free edition can't use an HSM at all.
- The W72 parts ran against a stand-in for the chip's enclave, never a real one.
