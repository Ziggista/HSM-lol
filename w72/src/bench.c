#include "bench.h"

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#define OK(x) ((x) == kStatus_SSS_Success)
#define MAX_KEY (4896u + 2592u)
#define ROUNDS 16u

/* Any use, and readable: for these throw-away keys only (as in NXP's
 * example). */
#define OPEN_KEY 0x1Fu
#define KEPT_KEY                                                                           \
    (kSSS_KeyProp_NoImportExport | kSSS_KeyProp_NoPlainRead | kSSS_KeyProp_NoPlainWrite |  \
     kSSS_KeyProp_NoEncrypt | kSSS_KeyProp_NoDecrypt | kSSS_KeyProp_CryptoAlgo_AsymSignVerify)

static const struct
{
    const char *name;
    sss_cipher_type_t cipher;
    uint32_t secret, public, signature;
} SETS[] = {
    {"44", kSSS_CipherType_MLDSA44, 2560u, 1312u, 2420u},
    {"65", kSSS_CipherType_MLDSA65, 4032u, 1952u, 3309u},
    {"87", kSSS_CipherType_MLDSA87, 4896u, 2592u, 4627u},
};

static uint8_t buffer[MAX_KEY + BLOB_EXTRA], signature[MAX_SIGNATURE];
static char *at;
static size_t room;

static void say(const char *format, ...)
{
    va_list args;
    va_start(args, format);
    int n = vsnprintf(at, room, format, args);
    va_end(args);
    if (n > 0 && (size_t)n < room)
    {
        at += n;
        room -= (size_t)n;
    }
}

static bool new_slot(enclave_t *e, sss_sscp_object_t *k, size_t i, uint32_t properties)
{
    memset(k, 0, sizeof *k);
    return OK(sss_sscp_key_object_init(k, &e->store)) &&
           OK(sss_sscp_key_object_allocate_handle(k, 0u, kSSS_KeyPart_Pair, SETS[i].cipher,
                                                  SETS[i].secret + SETS[i].public, properties));
}

static bool use(enclave_t *e, sss_sscp_object_t *k, size_t i, sss_mode_t mode)
{
    static uint8_t message[] = "bench";
    sss_sscp_asymmetric_t c = {0};
    size_t len = SETS[i].signature;
    if (!OK(sss_sscp_asymmetric_context_init(&c, &e->session, k, kAlgorithm_SSS_PQC_MLDSA, mode)))
        return false;
    bool ok = mode == kMode_SSS_Sign
                  ? OK(sss_sscp_asymmetric_sign_pqc(&c, message, sizeof message, signature, &len,
                                                    NULL, 0u, kAlgorithm_SSS_MLDSA_Pure,
                                                    (uint8_t *)e->work, sizeof e->work))
                  : OK(sss_sscp_asymmetric_verify_pqc(&c, message, sizeof message, signature, len,
                                                      NULL, 0u, kAlgorithm_SSS_MLDSA_Pure));
    (void)sss_sscp_asymmetric_context_free(&c);
    return ok;
}

static void one_set(enclave_t *e, size_t i)
{
    sss_sscp_object_t a = {0}, b = {0};
    uint32_t p = 0u, slot = SETS[i].secret + SETS[i].public;

    /* A key as the product makes it. */
    uint32_t t = bench_us();
    bool ok = new_slot(e, &a, i, KEPT_KEY) &&
              OK(sss_sscp_key_store_generate_key(&e->store, &a, 0u, NULL));
    say("%s generate: %d, %lu us\n", SETS[i].name, ok, (unsigned long)(bench_us() - t));
    if (!ok)
        goto end;
    (void)sss_sscp_key_object_get_properties(&a, &p);
    say("%s properties: %08lx\n", SETS[i].name, (unsigned long)p);
    size_t len = SETS[i].public, bits = len * 8u;
    ok = OK(sss_sscp_key_store_get_key(&e->store, &a, buffer, &len, &bits, kSSS_KeyPart_Public));
    say("%s public key can be read: %d, %u bytes\n", SETS[i].name, ok, (unsigned)len);
    len = sizeof buffer;
    bits = len * 8u;
    ok = OK(sss_sscp_key_store_get_key(&e->store, &a, buffer, &len, &bits, kSSS_KeyPart_Pair));
    say("%s SECRET key can be read (must be 0): %d\n", SETS[i].name, ok);

    uint32_t least = UINT32_MAX, most = 0u, good = 0u;
    for (uint32_t n = 0; n < ROUNDS; n++)
    {
        t = bench_us();
        ok = use(e, &a, i, kMode_SSS_Sign);
        t = bench_us() - t;
        least = t < least ? t : least;
        most = t > most ? t : most;
        good += ok && use(e, &a, i, kMode_SSS_Verify);
    }
    say("%s signed and verified: %lu of %u, %lu to %lu us\n", SETS[i].name, (unsigned long)good,
        ROUNDS, (unsigned long)least, (unsigned long)most);

    /* Out as a blob and in again, into both kinds of slot. */
    len = sizeof buffer;
    ok = OK(sss_sscp_key_store_export_key(&e->store, &a, buffer, &len, kSSS_blobType_ELKE_blob));
    say("%s blob: %d, %u bytes (expected %lu)\n", SETS[i].name, ok, (unsigned)len,
        (unsigned long)(slot + BLOB_EXTRA));
    enclave_drop(&a);
    static const uint32_t INTO[] = {kSSS_KeyProp_CryptoAlgo_AsymSignVerify, KEPT_KEY};
    for (size_t n = 0; ok && n < 2u; n++)
    {
        p = 0u;
        bool in = new_slot(e, &a, i, INTO[n]) &&
                  OK(sss_sscp_key_store_import_key(&e->store, &a, buffer, len, slot * 8u,
                                                   kSSS_blobType_ELKE_blob));
        (void)sss_sscp_key_object_get_properties(&a, &p);
        say("%s blob into slot %08lx: %d, properties %08lx, signs %d\n", SETS[i].name,
            (unsigned long)INTO[n], in, (unsigned long)p, in && use(e, &a, i, kMode_SSS_Sign));
        enclave_drop(&a);
    }

    /* Could a key be made elsewhere and brought in?  That would allow
     * backups.  Read a throw-away key in the clear and write it back. */
    len = slot;
    bits = len * 8u;
    ok = new_slot(e, &a, i, OPEN_KEY) &&
         OK(sss_sscp_key_store_generate_key(&e->store, &a, 0u, NULL)) &&
         OK(sss_sscp_key_store_get_key(&e->store, &a, buffer, &len, &bits, kSSS_KeyPart_Pair));
    say("%s throw-away key in the clear: %d, %u bytes, starts", SETS[i].name, ok, (unsigned)len);
    for (size_t n = 0; ok && n < 8u; n++)
        say(" %02x", buffer[n]);
    say("\n");
    if (ok)
    {
        bool in = use(e, &a, i, kMode_SSS_Sign);
        enclave_drop(&a);
        in = in && new_slot(e, &b, i, OPEN_KEY) &&
             OK(sss_sscp_key_store_set_key(&e->store, &b, buffer, len, (uint32_t)bits,
                                           kSSS_KeyPart_Pair));
        say("%s written back: %d, verifies the old signature %d, signs %d\n", SETS[i].name, in,
            in && use(e, &b, i, kMode_SSS_Verify), in && use(e, &b, i, kMode_SSS_Sign));
    }
end:
    enclave_drop(&a);
    enclave_drop(&b);
    wipe(buffer, sizeof buffer);
}

void bench(enclave_t *e, char log[BENCH_LOG])
{
    uint32_t cycle = 0u, total = 0u, left = 0u;
    at = log;
    room = BENCH_LOG;
    bool ok = enclave_lifecycle(e, &cycle) == ENC_OK;
    say("life cycle: %d, %02lx\n", ok, (unsigned long)cycle);
    (void)sss_sscp_key_store_get_property(&e->store, kSSS_key_store_prop_totalAllocatedMemory,
                                          &total);
    (void)sss_sscp_key_store_get_property(&e->store, kSSS_key_store_prop_availableMemory, &left);
    say("key store: %lu bytes, %lu free\n", (unsigned long)total, (unsigned long)left);
    for (size_t i = 0; i < sizeof SETS / sizeof SETS[0]; i++)
        one_set(e, i);
    say("done\n");
}
