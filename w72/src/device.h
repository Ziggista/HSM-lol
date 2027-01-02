/* The signing chip: one session per boot, one frame in, one frame out.
 * The protocol is described in ../README.md. */
#ifndef HSM_DEVICE_H
#define HSM_DEVICE_H

#include "enclave.h"

#define FW_VERSION 2u
#define PROTOCOL 1u
#define HEADER 4u /* type, protocol, body length (LE) */
#define TAG 16u
#define FRAME_MAX 12288u

enum frame
{
    F_GREETING = 1, /* < pairing, lifecycle (LE32), firmware (LE16), nonce(32) */
    F_PAIR = 2,     /* > key(32)       < F_PAIR, HMAC(key, "hsm4 paired" | nonce) */
    F_SESSION = 3,  /* > nonce(32)     < F_SEALED, an answer without data */
    F_SEALED = 4,   /* sealed request or answer, tag(16) at the end */
    F_ERROR = 5,    /* < code; nothing is answered after it until a reset */
};

enum pairing
{
    P_NONE = 0,
    P_PAIRED = 1,
    P_UNREADABLE = 2, /* a pairing key this chip can't open (any more) */
    P_BROKEN = 3,     /* the enclave does not work */
};

enum op
{
    O_INFO = 1,     /* < lifecycle (LE32), firmware (LE16) */
    O_RANDOM = 2,   /* > count         < that many bytes */
    O_GENERATE = 3, /* > set           < blob | public key */
    O_SIGN = 4,     /* > set, context length, context | blob | message
                     * < signature */
    O_FORGET = 5,   /* the pairing key goes; then only a reset helps */
};

enum status
{
    S_OK = 0,
    S_BAD_REQUEST = 1,
    S_BAD_BLOB = 2,
    S_BAD_RIGHTS = 3,
    S_ENCLAVE = 4,
};

/* The pairing key's blob in the W72's own flash.  Provided by the target
 * (target/board.c) and by the host tests. */
bool pairing_read(void *port, uint8_t blob[PAIR_BLOB]); /* false: none */
bool pairing_write(void *port, const uint8_t blob[PAIR_BLOB]);
bool pairing_erase(void *port);

typedef struct
{
    enclave_t enclave;
    void *port;
    sss_sscp_object_t pair, from_host, to_host;
    uint64_t received, sent;
    uint32_t lifecycle;
    uint8_t nonce[32];
    uint8_t pairing;
    bool session, dead;
    uint8_t frame[FRAME_MAX]; /* what the link receives into and sends from */
    uint8_t plain[FRAME_MAX];
    uint8_t answer[FRAME_MAX];
} device_t;

/* Both leave a frame to send in d->frame and return its length. */
size_t device_start(device_t *d, sscp_context_t *sscp, void *port);
size_t device_handle(device_t *d, size_t len);
/* For a chip whose enclave never came up. */
size_t device_broken(device_t *d);

/* Length of the frame that starts with these four bytes, 0 if it is none. */
size_t frame_length(const uint8_t header[HEADER]);

#endif
