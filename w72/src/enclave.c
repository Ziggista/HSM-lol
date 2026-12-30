#include "enclave.h"

#define OK(x) ((x) == kStatus_SSS_Success)

/* A signing key can never be read, written or cloned to another chip, and
 * does nothing but sign.  NoImportExport leaves the die-unique blob alone
 * (NXP's security manual, key object properties). */
#define SIGNING_KEY                                                                        \
    (kSSS_KeyProp_NoImportExport | kSSS_KeyProp_NoPlainRead | kSSS_KeyProp_NoPlainWrite |  \
     kSSS_KeyProp_NoEncrypt | kSSS_KeyProp_NoDecrypt | kSSS_KeyProp_CryptoAlgo_AsymSignVerify)
/* The rest is set by the enclave itself: access level, domain, trusted. */
#define OURS                                                                               \
    (kSSS_KeyProp_NoImportExport | kSSS_KeyProp_NoPlainRead | kSSS_KeyProp_NoPlainWrite |  \
     kSSS_KeyProp_NoVerify | kSSS_KeyProp_NoSign | kSSS_KeyProp_NoEncrypt |                \
     kSSS_KeyProp_NoDecrypt | 0x3Fu)

/* Lengths of FIPS 204, table 2.  44 is left out: NXP's code names it, but
 * NXP's example never runs it (bench.c tries it). */
static const mldsa_t SETS[] = {
    {65u, kSSS_CipherType_MLDSA65, 4032u, 1952u, 3309u},
    {87u, kSSS_CipherType_MLDSA87, 4896u, 2592u, 4627u},
};

const mldsa_t *mldsa(uint8_t set)
{
    for (size_t i = 0; i < sizeof SETS / sizeof SETS[0]; i++)
        if (SETS[i].set == set)
            return &SETS[i];
    return NULL;
}

void wipe(void *p, size_t len)
{
    volatile uint8_t *b = p;
    while (len--)
        *b++ = 0;
}

enc_t enclave_open(enclave_t *e, sscp_context_t *sscp)
{
    if (!OK(sss_sscp_open_session(&e->session, CONFIG_MCUX_SECURE_SUBSYSTEM_SESSION_ID,
                                  kType_SSS_Ele200, sscp)) ||
        !OK(sss_sscp_key_store_init(&e->store, &e->session)))
        return ENC_FAILED;
    /* Starts the noise source, which key generation needs. */
    return enclave_random(e, NULL, 0);
}

enc_t enclave_random(enclave_t *e, uint8_t *out, size_t len)
{
    sss_sscp_rng_t rng = {0};
    /* 1: high quality */
    if (!OK(sss_sscp_rng_context_init(&e->session, &rng, 1u)))
        return ENC_FAILED;
    bool ok = OK(sss_sscp_rng_get_random(&rng, out, len));
    ok = OK(sss_sscp_rng_free(&rng)) && ok;
    return ok ? ENC_OK : ENC_FAILED;
}

enc_t enclave_lifecycle(enclave_t *e, uint32_t *out)
{
    sss_mgmt_t mgmt = {0};
    if (!OK(sss_mgmt_context_init(&mgmt, &e->session)))
        return ENC_FAILED;
    bool ok = OK(sss_mgmt_get_lifecycle(&mgmt, out));
    ok = OK(sss_mgmt_context_free(&mgmt)) && ok;
    return ok ? ENC_OK : ENC_FAILED;
}

static bool slot(enclave_t *e, sss_sscp_object_t *key, sss_key_part_t part,
                 sss_cipher_type_t cipher, uint32_t len, uint32_t properties)
{
    if (!OK(sss_sscp_key_object_init(key, &e->store)))
        return false;
    if (OK(sss_sscp_key_object_allocate_handle(key, 0u, part, cipher, len, properties)))
        return true;
    enclave_drop(key);
    return false;
}

void enclave_drop(sss_sscp_object_t *key)
{
    if (key->keyStore != NULL)
        (void)sss_sscp_key_object_free(key, kSSS_keyObjFree_KeysStoreDefragment);
    wipe(key, sizeof *key);
}

static enc_t load(enclave_t *e, sss_sscp_object_t *key, const uint8_t data[KEY32], uint32_t use)
{
    if (!slot(e, key, kSSS_KeyPart_Default, kSSS_CipherType_SYMMETRIC, KEY32, use))
        return ENC_FAILED;
    if (OK(sss_sscp_key_store_set_key(&e->store, key, data, KEY32, KEY32 * 8u,
                                      kSSS_KeyPart_Default)) &&
        OK(sss_sscp_key_object_set_properties(key, use | kSSS_KeyProp_NoPlainRead |
                                                       kSSS_KeyProp_NoPlainWrite)))
        return ENC_OK;
    enclave_drop(key);
    return ENC_FAILED;
}

enc_t enclave_load_mac(enclave_t *e, sss_sscp_object_t *key, const uint8_t data[KEY32])
{
    return load(e, key, data, kSSS_KeyProp_CryptoAlgo_MAC);
}

enc_t enclave_load_aead(enclave_t *e, sss_sscp_object_t *key, const uint8_t data[KEY32])
{
    return load(e, key, data, kSSS_KeyProp_CryptoAlgo_AEAD);
}

static enc_t export_key(enclave_t *e, sss_sscp_object_t *key, uint8_t *blob, size_t want)
{
    size_t len = want;
    return OK(sss_sscp_key_store_export_key(&e->store, key, blob, &len,
                                            kSSS_blobType_ELKE_blob)) &&
                   len == want
               ? ENC_OK
               : ENC_FAILED;
}

enc_t enclave_export_mac(enclave_t *e, sss_sscp_object_t *key, uint8_t blob[PAIR_BLOB])
{
    return export_key(e, key, blob, PAIR_BLOB);
}

/* Open a blob, and accept it only if the key may do exactly `rights`: they
 * travel in the blob, and the host must not be able to bring a key that was
 * made with other ones. */
static enc_t import_key(enclave_t *e, sss_sscp_object_t *key, sss_key_part_t part,
                        sss_cipher_type_t cipher, const uint8_t *blob, uint32_t slot_len,
                        uint32_t use, uint32_t rights)
{
    uint32_t got = 0;
    if (!slot(e, key, part, cipher, slot_len, use))
        return ENC_FAILED;
    if (!OK(sss_sscp_key_store_import_key(&e->store, key, blob, slot_len + BLOB_EXTRA,
                                          slot_len * 8u, kSSS_blobType_ELKE_blob)))
    {
        enclave_drop(key);
        return ENC_BAD_BLOB;
    }
    if (!OK(sss_sscp_key_object_get_properties(key, &got)) || (got & OURS) != rights)
    {
        enclave_drop(key);
        return ENC_BAD_RIGHTS;
    }
    return ENC_OK;
}

enc_t enclave_import_mac(enclave_t *e, sss_sscp_object_t *key, const uint8_t blob[PAIR_BLOB])
{
    return import_key(e, key, kSSS_KeyPart_Default, kSSS_CipherType_SYMMETRIC, blob, KEY32,
                      kSSS_KeyProp_CryptoAlgo_MAC,
                      kSSS_KeyProp_CryptoAlgo_MAC | kSSS_KeyProp_NoPlainRead |
                          kSSS_KeyProp_NoPlainWrite);
}

enc_t enclave_hmac(enclave_t *e, sss_sscp_object_t *key, const uint8_t *msg, size_t len,
                   uint8_t mac[32])
{
    sss_sscp_mac_t ctx = {0};
    size_t mac_len = 32u;
    if (!OK(sss_sscp_mac_context_init(&ctx, &e->session, key, kAlgorithm_SSS_HMAC_SHA256,
                                      kMode_SSS_Mac)))
        return ENC_FAILED;
    bool ok = OK(sss_sscp_mac_one_go(&ctx, msg, len, mac, &mac_len)) && mac_len == 32u;
    ok = OK(sss_sscp_mac_context_free(&ctx)) && ok;
    return ok ? ENC_OK : ENC_FAILED;
}

static enc_t aead(enclave_t *e, sss_sscp_object_t *key, sss_mode_t mode, uint8_t nonce[12],
                  const uint8_t *aad, size_t aad_len, const uint8_t *in, uint8_t *out, size_t len,
                  uint8_t tag[16])
{
    sss_sscp_aead_t ctx = {0};
    size_t tag_len = 16u;
    if (!OK(sss_sscp_aead_context_init(&ctx, &e->session, key, kAlgorithm_SSS_AES_GCM, mode)))
        return ENC_FAILED;
    bool ok = OK(sss_sscp_aead_one_go(&ctx, in, out, len, nonce, 12u, aad, aad_len, tag,
                                      &tag_len)) &&
              (mode == kMode_SSS_Decrypt || tag_len == 16u);
    ok = OK(sss_sscp_aead_context_free(&ctx)) && ok;
    if (!ok)
        wipe(out, len);
    return ok ? ENC_OK : ENC_FAILED;
}

enc_t enclave_seal(enclave_t *e, sss_sscp_object_t *key, uint8_t nonce[12], const uint8_t *aad,
                   size_t aad_len, const uint8_t *in, uint8_t *out, size_t len, uint8_t tag[16])
{
    return aead(e, key, kMode_SSS_Encrypt, nonce, aad, aad_len, in, out, len, tag);
}

enc_t enclave_unseal(enclave_t *e, sss_sscp_object_t *key, uint8_t nonce[12], const uint8_t *aad,
                     size_t aad_len, const uint8_t *in, uint8_t *out, size_t len, uint8_t tag[16])
{
    return aead(e, key, kMode_SSS_Decrypt, nonce, aad, aad_len, in, out, len, tag);
}

enc_t enclave_generate(enclave_t *e, const mldsa_t *m, uint8_t *blob, uint8_t *public)
{
    sss_sscp_object_t key = {0};
    uint32_t slot_len = (uint32_t)m->secret + m->public;
    size_t len = m->public, bits = (size_t)m->public * 8u;
    if (!slot(e, &key, kSSS_KeyPart_Pair, m->cipher, slot_len, SIGNING_KEY))
        return ENC_FAILED;
    enc_t r = ENC_FAILED;
    if (OK(sss_sscp_key_store_generate_key(&e->store, &key, 0u, NULL)) &&
        OK(sss_sscp_key_store_get_key(&e->store, &key, public, &len, &bits,
                                      kSSS_KeyPart_Public)) &&
        len == m->public)
        r = export_key(e, &key, blob, slot_len + BLOB_EXTRA);
    enclave_drop(&key);
    return r;
}

enc_t enclave_sign(enclave_t *e, const mldsa_t *m, const uint8_t *blob, const uint8_t *msg,
                   size_t msg_len, const uint8_t *ctx, size_t ctx_len, uint8_t *sig)
{
    sss_sscp_object_t key = {0};
    sss_sscp_asymmetric_t op = {0};
    size_t len = m->signature;
    enc_t r = import_key(e, &key, kSSS_KeyPart_Pair, m->cipher, blob,
                         (uint32_t)m->secret + m->public,
                         kSSS_KeyProp_CryptoAlgo_AsymSignVerify, SIGNING_KEY);
    if (r != ENC_OK)
        return r;
    r = ENC_FAILED;
    if (OK(sss_sscp_asymmetric_context_init(&op, &e->session, &key, kAlgorithm_SSS_PQC_MLDSA,
                                            kMode_SSS_Sign)))
    {
        /* NXP's API takes non-const pointers for its inputs. */
        bool ok = OK(sss_sscp_asymmetric_sign_pqc(
                      &op, (uint8_t *)(uintptr_t)msg, msg_len, sig, &len,
                      ctx_len != 0u ? (uint8_t *)(uintptr_t)ctx : NULL, ctx_len,
                      kAlgorithm_SSS_MLDSA_Pure, (uint8_t *)e->work, sizeof e->work)) &&
                  len == m->signature;
        ok = OK(sss_sscp_asymmetric_context_free(&op)) && ok;
        r = ok ? ENC_OK : ENC_FAILED;
    }
    enclave_drop(&key);
    wipe(e->work, sizeof e->work);
    if (r != ENC_OK)
        wipe(sig, m->signature);
    return r;
}
