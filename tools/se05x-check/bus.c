// NXP's I2C port, talking to the model over a socket.
#include "sm_i2c.h"
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
static int fd = -1;
static int all(int w, uint8_t *p, size_t n) {
    while (n) { ssize_t r = w ? write(fd, p, n) : read(fd, p, n); if (r <= 0) abort(); p += r; n -= r; }
    return 0;
}
i2c_error_t axI2CInit(void **c, const char *d) {
    struct sockaddr_un a = {.sun_family = AF_UNIX}; (void)d;
    strncpy(a.sun_path, getenv("SE05X_SOCKET"), sizeof a.sun_path - 1);
    fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (connect(fd, (void *)&a, sizeof a)) return I2C_FAILED;
    *c = &fd; return I2C_OK;
}
void axI2CTerm(void *c, int m) { (void)c; (void)m; close(fd); }
static i2c_error_t op(char k, uint8_t *p, unsigned short n) {
    uint8_t h[3] = {k, n >> 8, n}, a;
    all(1, h, 3); if (k == 'W') all(1, p, n);
    all(0, &a, 1); if (k == 'R') all(0, p, n);
    return a ? I2C_NACK_ON_ADDRESS : I2C_OK;
}
i2c_error_t axI2CWrite(void *c, unsigned char b, unsigned char ad, unsigned char *p, unsigned short n) { (void)c;(void)b;(void)ad; return op('W', p, n); }
i2c_error_t axI2CRead(void *c, unsigned char b, unsigned char ad, unsigned char *p, unsigned short n) { (void)c;(void)b;(void)ad; return op('R', p, n); }
