/* The W72's EdgeLock enclave, as this firmware uses it.  Everything here
 * goes through NXP's SSS API, so the host tests run the same calls against
 * a stand-in (host/src/enclave.rs). */
#ifndef HSM_ENCLAVE_H
#define HSM_ENCLAVE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "fsl_sss_mgmt.h"
#include "fsl_sss_sscp.h"

#define KEY32 32u
#define BLOB_EXTRA 24u /* die-unique blob = key slot + 24 bytes */
#define PAIR_BLOB (KEY32 + BLOB_EXTRA)
#define MAX_BLOB (4896u + 2592u + BLOB_EXTRA)
#define MAX_PUBLIC 2592u
#define MAX_SIGNATURE 4627u

typedef enum
{
    ENC_OK = 0,
    ENC_FAILED,     /* the enclave refused or did not answer */
    ENC_BAD_BLOB,   /* not a blob of this chip, or of another kind of key */
    ENC_BAD_RIGHTS, /* the key's properties are not the ones we give */
} enc_t;

typedef struct
{
    uint8_t set; /* 44, 65, 87 */
    sss_cipher_type_t cipher;
    uint16_t secret, public, signature;
} mldsa_t;

typedef struct
{
    sss_sscp_session_t session;
    sss_sscp_key_store_t store;
    uint32_t work[ELE_MLDSA_WORK_AREA_BUFFER_SIZE / 4u];
} enclave_t;

const mldsa_t *mldsa(uint8_t set); /* NULL: not offered */

/* `sscp` is ready and NXP's enclave firmware is loaded. */
enc_t enclave_open(enclave_t *e, sscp_context_t *sscp);
enc_t enclave_random(enclave_t *e, uint8_t *out, size_t len);
enc_t enclave_lifecycle(enclave_t *e, uint32_t *out);

/* A 32-byte secret that stays loaded.  The caller zeroes `key` first and
 * wipes `data` after. */
enc_t enclave_load_mac(enclave_t *e, sss_sscp_object_t *key, const uint8_t data[KEY32]);
enc_t enclave_load_aead(enclave_t *e, sss_sscp_object_t *key, const uint8_t data[KEY32]);
void enclave_drop(sss_sscp_object_t *key);
enc_t enclave_export_mac(enclave_t *e, sss_sscp_object_t *key, uint8_t blob[PAIR_BLOB]);
enc_t enclave_import_mac(enclave_t *e, sss_sscp_object_t *key, const uint8_t blob[PAIR_BLOB]);
enc_t enclave_hmac(enclave_t *e, sss_sscp_object_t *key, const uint8_t *msg, size_t len,
                   uint8_t mac[32]);
/* AES-256-GCM.  `out` and `in` must not overlap.  When opening, `out` is
 * wiped unless the tag was right. */
enc_t enclave_seal(enclave_t *e, sss_sscp_object_t *key, uint8_t nonce[12], const uint8_t *aad,
                   size_t aad_len, const uint8_t *in, uint8_t *out, size_t len, uint8_t tag[16]);
enc_t enclave_unseal(enclave_t *e, sss_sscp_object_t *key, uint8_t nonce[12], const uint8_t *aad,
                     size_t aad_len, const uint8_t *in, uint8_t *out, size_t len, uint8_t tag[16]);

/* Make a key inside the enclave: its blob (secret + public + 24 bytes) and
 * its public key come out, the key itself is dropped. */
enc_t enclave_generate(enclave_t *e, const mldsa_t *m, uint8_t *blob, uint8_t *public);
/* Pure ML-DSA.  `sig` is m->signature long. */
enc_t enclave_sign(enclave_t *e, const mldsa_t *m, const uint8_t *blob, const uint8_t *msg,
                   size_t msg_len, const uint8_t *ctx, size_t ctx_len, uint8_t *sig);

void wipe(void *p, size_t len);

#endif
