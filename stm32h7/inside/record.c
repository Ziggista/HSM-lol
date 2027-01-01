// For ../inside_profile.py: which function runs when, and what follows from it.
//
// With -DPLUGIN it goes into QEMU, and writes the number of each function that
// starts or goes on, 2 bytes each.  Without, Python uses it to work on that.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef PLUGIN
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

static uint16_t *map;       // the function of every 4 bytes of the image
static uint32_t base, len;
static FILE *f;
static uint16_t last = 0xffff;
static uint64_t n, most;

static void ran(unsigned cpu, void *function)
{
    uint16_t id = (uintptr_t)function;
    (void)cpu;
    if (id == last || n >= most)
        return;
    last = id;
    fwrite(&id, 2, 1, f);
    n++;
}

static void block(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    uint32_t at = qemu_plugin_tb_vaddr(tb) - base;
    (void)id;
    if (at < len)
        qemu_plugin_register_vcpu_tb_exec_cb(tb, ran, QEMU_PLUGIN_CB_NO_REGS, (void *)(uintptr_t)map[at >> 2]);
}

static void end(qemu_plugin_id_t id, void *p)
{
    (void)id, (void)p;
    fclose(f);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int c, char **v)
{
    (void)info;
    for (int i = 0; i < c; i++) {
        if (!strncmp(v[i], "map=", 4)) {
            FILE *g = fopen(v[i] + 4, "rb");
            if (!g)
                return 1;
            fseek(g, 0, SEEK_END);
            len = ftell(g);
            rewind(g);
            map = malloc(len);
            if (fread(map, 1, len, g) != len)
                return 1;
            fclose(g);
            len *= 2;
        }
        if (!strncmp(v[i], "base=", 5))
            base = strtoul(v[i] + 5, 0, 16);
        if (!strncmp(v[i], "most=", 5))
            most = strtoull(v[i] + 5, 0, 10);
        if (!strncmp(v[i], "out=", 4))
            f = fopen(v[i] + 4, "wb");
    }
    if (!map || !f)
        return 1;
    setvbuf(f, malloc(1 << 20), _IOFBF, 1 << 20);
    qemu_plugin_register_vcpu_tb_trans_cb(id, block);
    qemu_plugin_register_atexit_cb(id, end, 0);
    return 0;
}

#endif

// How often each follows each other: out[k * c + j]
void follows(const uint16_t *s, long count, int c, uint32_t *out)
{
    for (long i = 1; i < count; i++)
        if (s[i] < c && s[i - 1] < c)
            out[(long)s[i - 1] * c + s[i]]++;
}

// The same with pieces instead of functions; 0xffff: always there.
long squash(const uint16_t *s, long count, const uint16_t *m, uint16_t *o)
{
    long k = 0;
    uint16_t l = 0xffff;
    for (long i = 0; i < count; i++) {
        uint16_t c = m[s[i]];
        if (c == 0xffff || c == l)
            continue;
        o[k++] = l = c;
    }
    return k;
}

// Who is in whose way: for each time a piece runs again, one more for all
// that ran since, if these take less than `room`.
void between(const uint16_t *s, long count, int c, const uint32_t *size, uint32_t room, uint32_t *out)
{
    int *next = malloc(c * sizeof(int)), *prev = malloc(c * sizeof(int)), head = -1;
    char *in = calloc(c, 1);
    for (long i = 0; i < count; i++) {
        int p = s[i];
        if (in[p]) {
            uint32_t sum = 0;
            int x = head;
            while (x != p && sum < room)
                sum += size[x], x = next[x];
            if (x == p)
                for (x = head; x != p; x = next[x])
                    out[(long)p * c + x]++;
        }
        if (head == p)
            continue;
        if (in[p]) {
            next[prev[p]] = next[p];
            if (next[p] >= 0)
                prev[next[p]] = prev[p];
        }
        in[p] = 1, next[p] = head, prev[p] = -1;
        if (head >= 0)
            prev[head] = p;
        head = p;
    }
    free(next), free(prev), free(in);
}

// Play it: how often each piece comes in; the bytes of all that.
long play(const uint16_t *s, long count, int c, const uint32_t *at, const uint32_t *size, uint32_t unit, uint32_t *loads)
{
    int own[8192];
    long bytes = 0;
    char *up = calloc(c, 1);
    memset(own, -1, sizeof own);
    for (long i = 0; i < count; i++) {
        int p = s[i];
        if (up[p])
            continue;
        for (uint32_t u = at[p] / unit; u < (at[p] + size[p] + unit - 1) / unit; u++) {
            if (own[u] >= 0)
                up[own[u]] = 0;
            own[u] = p;
        }
        up[p] = 1, loads[p]++, bytes += size[p];
    }
    free(up);
    return bytes;
}
