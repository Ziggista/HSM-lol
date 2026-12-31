# One image for both HSMs; compose.yaml says which mode each container runs in.

# The RP2350 emulator, with a smart-card port and real random numbers.
FROM golang:1.27-trixie AS emulator
ARG SIM_COMMIT=1587281
WORKDIR /src
RUN git clone -q https://github.com/akhenakh/rp2350sim . && git checkout -q "$SIM_COMMIT"
COPY emulator/rp2350sim-container.patch /tmp/
RUN git apply /tmp/rp2350sim-container.patch && CGO_ENABLED=0 go build -trimpath -o /hsmsim ./cmd/hsmsim

# The PC side, from the `firmware` branch: the PKCS#11 driver and the CA tool.
FROM ubuntu:26.04 AS driver
ARG FIRMWARE_COMMIT=84df4bc420cd75b2384bcdf761978a855c8d3970
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates cargo gcc git libc6-dev libpcsclite-dev pkg-config
WORKDIR /src
RUN git init -q && git fetch -q --depth 1 https://github.com/Ziggista/HSM-lol "$FIRMWARE_COMMIT" \
 && git checkout -q FETCH_HEAD
RUN cd pkcs11 && cargo build --release --locked \
 && cp "$(find target -path '*/release/libpico2hsm_pkcs11.so' | head -1)" /

FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends \
        opensc openssl pcscd pkcs11-provider python3-cffi python3-pip python3-pyscard \
        python3-venv python3-yaml \
        tini vsmartcard-vpcd \
 && rm -rf /var/lib/apt/lists/*
# Ubuntu's own `cryptography` is too old for ML-DSA.
COPY image/requirements.txt /opt/hsm/
RUN python3 -m venv --system-site-packages /opt/hsm/venv \
 && /opt/hsm/venv/bin/pip install -q --no-cache-dir --no-deps --require-hashes -r /opt/hsm/requirements.txt
COPY --from=emulator /hsmsim /opt/hsm/
COPY --from=driver /libpico2hsm_pkcs11.so /opt/hsm/
COPY --from=driver /src/tools/python/mldsa-ca.py /opt/hsm/tool/
COPY --from=driver /src/tools/python/pico2hsm /opt/hsm/tool/pico2hsm
COPY firmware /opt/hsm/firmware
RUN cd /opt/hsm/firmware && sha256sum -c SHA256SUMS
COPY image/mkflash.py image/openssl.cnf /opt/hsm/
COPY --chmod=755 image/bin/ /usr/local/bin/
RUN useradd --uid 10001 --no-create-home hsm \
 && install -d -o hsm -m 700 /state && install -d -o hsm /public /run/pcscd
USER hsm
ENV PATH=/opt/hsm/venv/bin:/usr/local/bin:/usr/sbin:/usr/bin:/bin HOME=/tmp PYTHONDONTWRITEBYTECODE=1 \
    OPENSSL_CONF=/opt/hsm/openssl.cnf PICO2HSM_PROMPT=0
ENTRYPOINT ["tini", "-g", "--", "hsm-start"]
