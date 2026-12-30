#include <stdio.h>
#include <string.h>
#include "se05x_APDU_apis.h"
#define OK(x) do { int r_ = (x); if (r_ != 0x9000) { printf("FAILED line %d: %s = %04X\n", __LINE__, #x, r_); return 1; } } while (0)
int ex_se05x_rotate_scp03_keys(void);
int ex_se05x_mandate_scp03(void);
void ex_set_scp03_keys(pSe05xSession_t);
int main(void) {
    Se05xSession_t s = {0}; uint8_t v[16], out[1024], in[600]; size_t n; SE05x_Result_t e;
    ex_set_scp03_keys(&s);
    OK(Se05x_API_SessionOpen(&s));
    n = sizeof v; OK(Se05x_API_GetVersion(&s, v, &n));
    for (int i = 0; i < 600; i++) in[i] = i * 7;
    OK(Se05x_API_WriteBinary(&s, NULL, 0x1234, 0, 600, in, 100));
    n = sizeof out; OK(Se05x_API_ReadObject(&s, 0x1234, 0, 300, out, &n));
    if (n != 300 || memcmp(in, out, 100)) { puts("FAILED data"); return 1; }
    OK(Se05x_API_CheckObjectExists(&s, 0x1234, &e)); if (e != kSE05x_Result_SUCCESS) { puts("FAILED exists"); return 1; }
    uint8_t more; n = sizeof out; OK(Se05x_API_ReadIDList(&s, 0, 0xFF, &more, out, &n));
    if (n != 4 || more != 1) { puts("FAILED list"); return 1; }
    OK(Se05x_API_DeleteSecureObject(&s, 0x1234));
    OK(Se05x_API_CheckObjectExists(&s, 0x1234, &e)); if (e == kSE05x_Result_SUCCESS) { puts("FAILED deleted"); return 1; }
    OK(Se05x_API_SessionClose(&s));
    puts("objects ok");
    if (WHAT()) return 1;
    puts("example ok");
    return 0;
}
