#include "device.h"

#include <string.h>

static void put16(uint8_t *p, size_t v)
{
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
}

static size_t header(uint8_t *f, uint8_t type, size_t body)
{
    f[0] = type;
    f[1] = PROTOCOL;
    put16(f + 2, body);
    return HEADER + body;
}

size_t frame_length(const uint8_t h[HEADER])
{
    size_t len = HEADER + h[2] + ((size_t)h[3] << 8);
    return h[1] == PROTOCOL && len <= FRAME_MAX ? len : 0u;
}

/* Answer in the clear and stay silent until the next reset. */
static size_t fail(device_t *d, uint8_t code)
{
    enclave_drop(&d->from_host);
    enclave_drop(&d->to_host);
    d->session = false;
    d->dead = true;
    d->frame[HEADER] = code;
    return header(d->frame, F_ERROR, 1u);
}

static size_t info(const device_t *d, uint8_t *p)
{
    put16(p, d->lifecycle);
    put16(p + 2, d->lifecycle >> 16);
    put16(p + 4, FW_VERSION);
    return 6u;
}

static size_t greeting(device_t *d)
{
    uint8_t *p = d->frame + HEADER;
    *p++ = d->pairing;
    p += info(d, p);
    memcpy(p, d->nonce, sizeof d->nonce);
    return header(d->frame, F_GREETING, 1u + 6u + sizeof d->nonce);
}

size_t device_broken(device_t *d)
{
    d->pairing = P_BROKEN;
    d->dead = true;
    return greeting(d);
}

size_t device_start(device_t *d, sscp_context_t *sscp, void *port)
{
    uint8_t blob[PAIR_BLOB];
    memset(d, 0, sizeof *d);
    d->port = port;
    if (enclave_open(&d->enclave, sscp) != ENC_OK ||
        enclave_random(&d->enclave, d->nonce, sizeof d->nonce) != ENC_OK ||
        enclave_lifecycle(&d->enclave, &d->lifecycle) != ENC_OK)
        return device_broken(d);
    if (!pairing_read(port, blob))
        d->pairing = P_NONE;
    else if (enclave_import_mac(&d->enclave, &d->pair, blob) == ENC_OK)
        d->pairing = P_PAIRED;
    else
        d->pairing = P_UNREADABLE;
    return greeting(d);
}

/* Taken once.  After that only the main chip that gave it can take it back
 * (O_FORGET), or erasing the W72's flash, which also takes this firmware
 * off. */
static size_t pair(device_t *d, uint8_t *key, size_t len)
{
    static const char LABEL[] = "hsm4 paired";
    uint8_t blob[PAIR_BLOB], again[PAIR_BLOB], text[sizeof LABEL - 1u + 32u];
    if (len != KEY32 || d->pairing != P_NONE)
        return fail(d, S_BAD_REQUEST);
    enc_t r = enclave_load_mac(&d->enclave, &d->pair, key);
    wipe(key, KEY32);
    if (r != ENC_OK || enclave_export_mac(&d->enclave, &d->pair, blob) != ENC_OK)
        return fail(d, S_ENCLAVE);
    if (!pairing_write(d->port, blob) || !pairing_read(d->port, again) ||
        memcmp(blob, again, sizeof blob) != 0)
        return fail(d, S_ENCLAVE);
    /* Go on with the key as the next start will find it. */
    enclave_drop(&d->pair);
    if (enclave_import_mac(&d->enclave, &d->pair, again) != ENC_OK)
        return fail(d, S_ENCLAVE);
    d->pairing = P_PAIRED;
    memcpy(text, LABEL, sizeof LABEL - 1u);
    memcpy(text + sizeof LABEL - 1u, d->nonce, 32u);
    if (enclave_hmac(&d->enclave, &d->pair, text, sizeof text, d->frame + HEADER) != ENC_OK)
        return fail(d, S_ENCLAVE);
    return header(d->frame, F_PAIR, 32u);
}

/* HMAC-SHA256(pairing key, "hsm4 link 1" | 'R' or 'W' | W72's nonce | host's) */
static bool session_key(device_t *d, sss_sscp_object_t *key, uint8_t from, const uint8_t *host)
{
    static const char LABEL[] = "hsm4 link 1";
    uint8_t text[sizeof LABEL + 64u], k[KEY32];
    memcpy(text, LABEL, sizeof LABEL - 1u);
    text[sizeof LABEL - 1u] = from;
    memcpy(text + sizeof LABEL, d->nonce, 32u);
    memcpy(text + sizeof LABEL + 32u, host, 32u);
    bool ok = enclave_hmac(&d->enclave, &d->pair, text, sizeof text, k) == ENC_OK &&
              enclave_load_aead(&d->enclave, key, k) == ENC_OK;
    wipe(k, sizeof k);
    return ok;
}

static void nonce(uint8_t out[12], uint64_t count)
{
    memset(out, 0, 12u);
    for (int i = 0; i < 8; i++)
        out[11 - i] = (uint8_t)(count >> (8 * i));
}

static size_t seal(device_t *d, size_t len)
{
    uint8_t n[12];
    size_t total = header(d->frame, F_SEALED, len + TAG);
    nonce(n, d->sent++);
    if (enclave_seal(&d->enclave, &d->to_host, n, d->frame, HEADER, d->answer, d->frame + HEADER,
                     len, d->frame + HEADER + len) != ENC_OK)
        return fail(d, S_ENCLAVE);
    return total;
}

static uint8_t status_of(enc_t r)
{
    switch (r)
    {
        case ENC_OK:
            return S_OK;
        case ENC_BAD_BLOB:
            return S_BAD_BLOB;
        case ENC_BAD_RIGHTS:
            return S_BAD_RIGHTS;
        default:
            return S_ENCLAVE;
    }
}

/* One request in d->plain, its answer to d->answer. */
static size_t run(device_t *d, size_t len)
{
    const uint8_t *q = d->plain;
    uint8_t *status = d->answer, *out = d->answer + 1;
    const mldsa_t *m = len >= 2u ? mldsa(q[1]) : NULL;
    enc_t r;
    size_t n;

    *status = S_BAD_REQUEST;
    switch (len > 0u ? q[0] : 0u)
    {
        case O_INFO:
            if (len != 1u)
                return 1u;
            *status = S_OK;
            return 1u + info(d, out);
        case O_RANDOM:
            if (len != 2u || q[1] == 0u)
                return 1u;
            r = enclave_random(&d->enclave, out, q[1]);
            n = q[1];
            break;
        case O_GENERATE:
            if (len != 2u || m == NULL)
                return 1u;
            n = (size_t)m->secret + m->public + BLOB_EXTRA;
            r = enclave_generate(&d->enclave, m, out, out + n);
            n += m->public;
            break;
        case O_SIGN:
        {
            if (len < 3u || m == NULL)
                return 1u;
            size_t ctx = q[2], blob = (size_t)m->secret + m->public + BLOB_EXTRA;
            if (len < 3u + ctx + blob)
                return 1u;
            const uint8_t *msg = q + 3u + ctx + blob;
            r = enclave_sign(&d->enclave, m, q + 3u + ctx, msg, len - (3u + ctx + blob), q + 3u,
                             ctx, out);
            n = m->signature;
            break;
        }
        case O_FORGET:
            if (len != 1u)
                return 1u;
            if (!pairing_erase(d->port) || pairing_read(d->port, out))
                *status = S_ENCLAVE;
            else
                *status = S_OK;
            wipe(out, PAIR_BLOB);
            /* This answer is the last one. */
            d->dead = true;
            return 1u;
        default:
            return 1u;
    }
    *status = status_of(r);
    return r == ENC_OK ? 1u + n : 1u;
}

static size_t sealed(device_t *d, size_t len)
{
    uint8_t n[12], *body = d->frame + HEADER;
    if (!d->session || len < TAG)
        return fail(d, S_BAD_REQUEST);
    len -= TAG;
    nonce(n, d->received++);
    if (enclave_unseal(&d->enclave, &d->from_host, n, d->frame, HEADER, body, d->plain, len,
                       body + len) != ENC_OK)
        return fail(d, S_BAD_REQUEST);
    size_t out = run(d, len);
    wipe(d->plain, len);
    out = seal(d, out);
    wipe(d->answer, sizeof d->answer);
    return out;
}

size_t device_handle(device_t *d, size_t len)
{
    uint8_t *body = d->frame + HEADER;
    if (d->dead || len < HEADER || frame_length(d->frame) != len)
        return fail(d, S_BAD_REQUEST);
    len -= HEADER;
    switch (d->frame[0])
    {
        case F_PAIR:
            return pair(d, body, len);
        case F_SESSION:
            /* One session per start: this boot's nonce is never used twice. */
            if (len != 32u || d->pairing != P_PAIRED || d->session)
                return fail(d, S_BAD_REQUEST);
            if (!session_key(d, &d->from_host, 'R', body) ||
                !session_key(d, &d->to_host, 'W', body))
                return fail(d, S_ENCLAVE);
            d->session = true;
            d->answer[0] = S_OK;
            return seal(d, 1u);
        case F_SEALED:
            return sealed(d, len);
        default:
            return fail(d, S_BAD_REQUEST);
    }
}
