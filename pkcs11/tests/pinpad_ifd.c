/* A PC/SC driver for tests: vsmartcard's vpcd with a PIN pad.  It listens
 * where vpcd does and speaks its protocol, for emulator_bridge.py; a
 * verify or modify from the PC/SC PIN features goes over as FF 69 and then
 * the CCID message that libccid 1.5.5 makes of it.
 *   gcc -shared -fPIC -I/usr/include/PCSC pinpad_ifd.c -o pinpad_ifd.so
 *   reader.conf.d: FRIENDLYNAME "pico2hsm emulated"  LIBPATH …  CHANNELID 0x8C7B
 */
#include <arpa/inet.h>
#include <ifdhandler.h>
#include <reader.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#define VERIFY SCARD_CTL_CODE(3506)
#define MODIFY SCARD_CTL_CODE(3507)

static int door = -1, link_ = -1;
static UCHAR atr[MAX_ATR_SIZE];
static DWORD atr_len;

static int all(int out, UCHAR *p, size_t n) {
    while (n) {
        ssize_t k = out ? send(link_, p, n, MSG_NOSIGNAL) : recv(link_, p, n, 0);
        if (k <= 0) { close(link_); link_ = -1; return 0; }
        p += k; n -= k;
    }
    return 1;
}
static int say(const UCHAR *head, size_t h, const UCHAR *p, size_t n) {
    UCHAR len[2] = {(h + n) >> 8, h + n};
    return link_ >= 0 && all(1, len, 2) && all(1, (UCHAR *)head, h) && all(1, (UCHAR *)p, n);
}
static long hear(UCHAR *p, size_t room) {
    UCHAR len[2];
    if (!all(0, len, 2)) return -1;
    size_t n = len[0] << 8 | len[1];
    if (n > room) { close(link_); link_ = -1; return -1; }
    return all(0, p, n) ? (long)n : -1;
}

RESPONSECODE IFDHCreateChannel(DWORD lun, DWORD port) {
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port),
                            .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    int on = 1;
    (void)lun;
    door = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    setsockopt(door, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
    return bind(door, (void *)&a, sizeof a) || listen(door, 1) ? IFD_COMMUNICATION_ERROR : IFD_SUCCESS;
}
RESPONSECODE IFDHCreateChannelByName(DWORD lun, LPSTR name) { (void)name; return IFDHCreateChannel(lun, 35963); }
RESPONSECODE IFDHCloseChannel(DWORD lun) { (void)lun; close(link_); close(door); link_ = -1; return IFD_SUCCESS; }

RESPONSECODE IFDHICCPresence(DWORD lun) {
    (void)lun;
    if (link_ < 0) link_ = accept(door, 0, 0);
    return link_ < 0 ? IFD_ICC_NOT_PRESENT : IFD_ICC_PRESENT;
}
RESPONSECODE IFDHPowerICC(DWORD lun, DWORD action, PUCHAR out, PDWORD len) {
    UCHAR ask = 4;
    long n;
    (void)lun;
    *len = 0;
    if (action == IFD_POWER_DOWN) return IFD_SUCCESS;
    if (!say(&ask, 1, 0, 0) || (n = hear(atr, sizeof atr)) < 0) return IFD_COMMUNICATION_ERROR;
    memcpy(out, atr, *len = atr_len = n);
    return IFD_SUCCESS;
}
RESPONSECODE IFDHGetCapabilities(DWORD lun, DWORD tag, PDWORD len, PUCHAR v) {
    (void)lun;
    if (tag == TAG_IFD_ATR || tag == SCARD_ATTR_ATR_STRING) {
        if (*len < atr_len) return IFD_ERROR_INSUFFICIENT_BUFFER;
        memcpy(v, atr, *len = atr_len);
        return IFD_SUCCESS;
    }
    if (tag == TAG_IFD_SLOTS_NUMBER || tag == TAG_IFD_SIMULTANEOUS_ACCESS) { *len = 1; *v = 1; return IFD_SUCCESS; }
    return IFD_ERROR_TAG;
}
RESPONSECODE IFDHSetCapabilities(DWORD l, DWORD t, DWORD n, PUCHAR v) { (void)l; (void)t; (void)n; (void)v; return IFD_NOT_SUPPORTED; }
RESPONSECODE IFDHSetProtocolParameters(DWORD l, DWORD p, UCHAR f, UCHAR a, UCHAR b, UCHAR c) {
    (void)l; (void)p; (void)f; (void)a; (void)b; (void)c;
    return IFD_SUCCESS;
}
RESPONSECODE IFDHTransmitToICC(DWORD lun, SCARD_IO_HEADER s, PUCHAR tx, DWORD n, PUCHAR rx, PDWORD rn, PSCARD_IO_HEADER r) {
    long got;
    (void)lun; (void)s; (void)r;
    if (!say(0, 0, tx, n) || (got = hear(rx, *rn)) < 0) { *rn = 0; return IFD_COMMUNICATION_ERROR; }
    *rn = got;
    return IFD_SUCCESS;
}

/* The answer: a bError, or 0 and SW1 SW2, as libccid reports them. */
RESPONSECODE IFDHControl(DWORD lun, DWORD code, PUCHAR tx, DWORD n, PUCHAR rx, DWORD room, LPDWORD rn) {
    UCHAR m[600] = {0xFF, 0x69}, r[3];
    size_t head = code == MODIFY ? 24 : 19, k = 2;
    (void)lun;
    *rn = 0;
    if (code == CM_IOCTL_GET_FEATURE_REQUEST) {
        PCSC_TLV_STRUCTURE t[2] = {{FEATURE_VERIFY_PIN_DIRECT, 4, htonl(VERIFY)}, {FEATURE_MODIFY_PIN_DIRECT, 4, htonl(MODIFY)}};
        if (room < sizeof t) return IFD_ERROR_INSUFFICIENT_BUFFER;
        memcpy(rx, t, *rn = sizeof t);
        return IFD_SUCCESS;
    }
    if ((code != VERIFY && code != MODIFY) || n < head + 4 || n > 500 || room < 2) return IFD_ERROR_NOT_SUPPORTED;
    m[k++] = code == MODIFY;
    for (size_t b = 0; b < n; b++) {
        if (b == 1 || (b >= head - 4 && b < head)) continue; /* bTimeOut2, ulDataLength */
        if (code == MODIFY && ((b == 15 && tx[11] == 0) || (b == 16 && tx[11] < 3))) continue;
        m[k++] = tx[b];
    }
    if (!say(0, 0, m, k) || hear(r, sizeof r) < 1) return IFD_COMMUNICATION_ERROR;
    if (r[0] == 0) { rx[0] = r[1]; rx[1] = r[2]; }
    else if (r[0] == 0xEF) { rx[0] = 0x64; rx[1] = 0x01; }
    else if (r[0] == 0xF0) { rx[0] = 0x64; rx[1] = 0x00; }
    else return IFD_COMMUNICATION_ERROR;
    *rn = 2;
    return IFD_SUCCESS;
}
