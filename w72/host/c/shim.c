/* NXP's SSS functions, handed on to the stand-in enclave (src/enclave.rs)
 * without the structures. */
#include <stdlib.h>
#include "bench.h"
#include "device.h"

#define RET(x) return (x) ? kStatus_SSS_Success : kStatus_SSS_Fail

extern bool fake_open(void);
extern bool fake_random(uint8_t *, size_t);
extern bool fake_allocate(uint32_t *id, uint32_t part, uint32_t cipher, uint32_t len, uint32_t properties);
extern bool fake_free(uint32_t id);
extern bool fake_set(uint32_t id, const uint8_t *, size_t);
extern bool fake_get(uint32_t id, uint8_t *, size_t *len, uint32_t part);
extern bool fake_generate(uint32_t id);
extern bool fake_export(uint32_t id, uint8_t *, size_t *len, uint32_t type);
extern bool fake_import(uint32_t id, const uint8_t *, size_t len, uint32_t type);
extern bool fake_set_properties(uint32_t id, uint32_t);
extern bool fake_properties(uint32_t id, uint32_t *);
extern bool fake_hmac(uint32_t id, const uint8_t *, size_t, uint8_t *);
extern bool fake_gcm(uint32_t id, bool seal, const uint8_t *nonce, const uint8_t *aad, size_t aad_len,
                     const uint8_t *in, uint8_t *out, size_t len, uint8_t *tag);
extern bool fake_sign(uint32_t id, const uint8_t *msg, size_t, const uint8_t *ctx, size_t, uint8_t *sig,
                      size_t *sig_len, bool work);
extern bool fake_verify(uint32_t id, const uint8_t *msg, size_t, const uint8_t *sig, size_t);
extern bool fake_lifecycle(uint32_t *);

sss_status_t sss_sscp_open_session(sss_sscp_session_t *s, uint32_t id, sss_type_t t, sscp_context_t *c)
{
    s->subsystem = t;
    s->sscp = c;
    RET(id == 1u && t == kType_SSS_Ele200 && fake_open());
}
sss_status_t sss_sscp_key_store_init(sss_sscp_key_store_t *k, sss_sscp_session_t *s)
{
    k->session = s;
    RET(true);
}
sss_status_t sss_sscp_rng_context_init(sss_sscp_session_t *s, sss_sscp_rng_t *c, uint32_t quality)
{
    c->session = s;
    c->rngTypeSpecifier = quality;
    RET(true);
}
sss_status_t sss_sscp_rng_get_random(sss_sscp_rng_t *c, uint8_t *out, size_t len)
{
    RET(c->rngTypeSpecifier != 0u && fake_random(out, len));
}
sss_status_t sss_sscp_rng_free(sss_sscp_rng_t *c) { (void)c; RET(true); }

sss_status_t sss_mgmt_context_init(sss_mgmt_t *c, sss_sscp_session_t *s)
{
    c->session = s;
    RET(true);
}
sss_status_t sss_mgmt_get_lifecycle(sss_mgmt_t *c, uint32_t *out) { (void)c; RET(fake_lifecycle(out)); }
sss_status_t sss_mgmt_context_free(sss_mgmt_t *c) { (void)c; RET(true); }

sss_status_t sss_sscp_key_object_init(sss_sscp_object_t *o, sss_sscp_key_store_t *k)
{
    o->keyStore = k;
    o->ctx = 0u;
    RET(true);
}
sss_status_t sss_sscp_key_object_allocate_handle(sss_sscp_object_t *o, uint32_t id, sss_key_part_t part,
                                                 sss_cipher_type_t cipher, uint32_t len, uint32_t properties)
{
    (void)id;
    RET(fake_allocate(&o->ctx, part, cipher, len, properties));
}
sss_status_t sss_sscp_key_object_free(sss_sscp_object_t *o, uint32_t options)
{
    (void)options;
    RET(o->ctx == 0u || fake_free(o->ctx));
}
sss_status_t sss_sscp_key_object_set_properties(sss_sscp_object_t *o, uint32_t p) { RET(fake_set_properties(o->ctx, p)); }
sss_status_t sss_sscp_key_object_get_properties(sss_sscp_object_t *o, uint32_t *p) { RET(fake_properties(o->ctx, p)); }
sss_status_t sss_sscp_key_store_set_key(sss_sscp_key_store_t *k, sss_sscp_object_t *o, const uint8_t *data,
                                        size_t len, uint32_t bits, sss_key_part_t part)
{
    (void)k;
    RET(bits == len * 8u && (part == kSSS_KeyPart_Default || part == kSSS_KeyPart_Pair) &&
        fake_set(o->ctx, data, len));
}
sss_status_t sss_sscp_key_store_get_key(sss_sscp_key_store_t *k, sss_sscp_object_t *o, uint8_t *data, size_t *len,
                                        size_t *bits, sss_key_part_t part)
{
    (void)k;
    if (!fake_get(o->ctx, data, len, part))
        return kStatus_SSS_Fail;
    *bits = *len * 8u;
    RET(true);
}
sss_status_t sss_sscp_key_store_generate_key(sss_sscp_key_store_t *k, sss_sscp_object_t *o, size_t bits, void *options)
{
    (void)k;
    RET(bits == 0u && options == NULL && fake_generate(o->ctx));
}
sss_status_t sss_sscp_key_store_export_key(sss_sscp_key_store_t *k, sss_sscp_object_t *o, uint8_t *data, size_t *len,
                                           sss_sscp_blob_type_t type)
{
    (void)k;
    RET(fake_export(o->ctx, data, len, type));
}
sss_status_t sss_sscp_key_store_import_key(sss_sscp_key_store_t *k, sss_sscp_object_t *o, const uint8_t *data,
                                           size_t len, uint32_t bits, sss_sscp_blob_type_t type)
{
    (void)k;
    (void)bits;
    RET(fake_import(o->ctx, data, len, type));
}
sss_status_t sss_sscp_mac_context_init(sss_sscp_mac_t *c, sss_sscp_session_t *s, sss_sscp_object_t *o,
                                       sss_algorithm_t a, sss_mode_t m)
{
    c->session = s;
    c->keyObject = o;
    RET(a == kAlgorithm_SSS_HMAC_SHA256 && m == kMode_SSS_Mac);
}
sss_status_t sss_sscp_mac_one_go(sss_sscp_mac_t *c, const uint8_t *msg, size_t len, uint8_t *mac, size_t *mac_len)
{
    RET(*mac_len == 32u && fake_hmac(c->keyObject->ctx, msg, len, mac));
}
sss_status_t sss_sscp_mac_context_free(sss_sscp_mac_t *c) { (void)c; RET(true); }
sss_status_t sss_sscp_aead_context_init(sss_sscp_aead_t *c, sss_sscp_session_t *s, sss_sscp_object_t *o,
                                        sss_algorithm_t a, sss_mode_t m)
{
    c->session = s;
    c->keyObject = o;
    c->mode = m;
    RET(a == kAlgorithm_SSS_AES_GCM && m <= kMode_SSS_Decrypt);
}
sss_status_t sss_sscp_aead_one_go(sss_sscp_aead_t *c, const uint8_t *in, uint8_t *out, size_t len, uint8_t *nonce,
                                  size_t nonce_len, const uint8_t *aad, size_t aad_len, uint8_t *tag, size_t *tag_len)
{
    RET(nonce_len == 12u && *tag_len == 16u &&
        fake_gcm(c->keyObject->ctx, c->mode == kMode_SSS_Encrypt, nonce, aad, aad_len, in, out, len, tag));
}
sss_status_t sss_sscp_aead_context_free(sss_sscp_aead_t *c) { (void)c; RET(true); }
sss_status_t sss_sscp_asymmetric_context_init(sss_sscp_asymmetric_t *c, sss_sscp_session_t *s, sss_sscp_object_t *o,
                                              sss_algorithm_t a, sss_mode_t m)
{
    c->session = s;
    c->keyObject = o;
    RET(a == kAlgorithm_SSS_PQC_MLDSA && (m == kMode_SSS_Sign || m == kMode_SSS_Verify));
}
sss_status_t sss_sscp_asymmetric_sign_pqc(sss_sscp_asymmetric_t *c, uint8_t *msg, size_t len, uint8_t *sig,
                                          size_t *sig_len, uint8_t *ctx, size_t ctx_len, sss_algorithm_t prehash,
                                          uint8_t *work, size_t work_len)
{
    if (((uintptr_t)work & 3u) != 0u || prehash != kAlgorithm_SSS_MLDSA_Pure)
        return kStatus_SSS_Fail;
    RET(fake_sign(c->keyObject->ctx, msg, len, ctx, ctx_len, sig, sig_len,
                  work != NULL && work_len >= ELE_MLDSA_WORK_AREA_BUFFER_SIZE));
}
sss_status_t sss_sscp_asymmetric_verify_pqc(sss_sscp_asymmetric_t *c, uint8_t *msg, size_t len, uint8_t *sig,
                                            size_t sig_len, uint8_t *ctx, size_t ctx_len, sss_algorithm_t prehash)
{
    (void)ctx;
    RET(ctx_len == 0u && prehash == kAlgorithm_SSS_MLDSA_Pure &&
        fake_verify(c->keyObject->ctx, msg, len, sig, sig_len));
}
sss_status_t sss_sscp_key_store_get_property(sss_sscp_key_store_t *k, sss_sscp_key_store_property_t p, uint32_t *out)
{
    (void)k;
    (void)p;
    *out = 0u;
    RET(true);
}
sss_status_t sss_sscp_asymmetric_context_free(sss_sscp_asymmetric_t *c) { (void)c; RET(true); }

/* The device, for Rust. */
static sscp_context_t sscp;
device_t *host_new(void) { return calloc(1, sizeof(device_t)); }
void host_free(device_t *d) { free(d); }
size_t host_start(device_t *d) { return device_start(d, &sscp, NULL); }
uint8_t *host_frame(device_t *d) { return d->frame; }
/* Bytes of the last request or answer still lying around. */
size_t host_leftovers(const device_t *d)
{
    size_t n = 0;
    for (size_t i = 0; i < FRAME_MAX; i++)
        n += (d->plain[i] != 0u) + (d->answer[i] != 0u);
    return n;
}

/* The bench image's work, without its main(). */
uint32_t bench_us(void) { return 0u; }
bool host_bench(char log[BENCH_LOG])
{
    enclave_t *e = calloc(1, sizeof *e);
    bool ok = e != NULL && enclave_open(e, &sscp) == ENC_OK;
    if (ok)
        bench(e, log);
    free(e);
    return ok;
}
