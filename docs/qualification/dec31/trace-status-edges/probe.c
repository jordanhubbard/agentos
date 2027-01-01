// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic only. x9 holds CNTPCT at four private Arm hint sites.
#define _GNU_SOURCE
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static struct qemu_plugin_register *counter;
static GByteArray *buf;
static unsigned phase, calls;

static void init(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu || buf) abort();
    GArray *list = qemu_plugin_get_registers();
    for (unsigned i = 0; i < list->len; i++) {
        qemu_plugin_reg_descriptor d = g_array_index(list, qemu_plugin_reg_descriptor, i);
        if (!strcmp(d.name, "x9")) counter = d.handle;
    }
    g_array_free(list, TRUE);
    if (!counter) abort();
    buf = g_byte_array_new();
}

static uint64_t ns(clockid_t clock)
{
    struct timespec t;
    if (clock_gettime(clock, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void edge(unsigned cpu, void *arg)
{
    unsigned site = (uintptr_t)arg;
    // Direct and setup STATUS operations occur outside the batch window.
    if (!phase && (site == 1 || site == 2)) return;
    if (cpu || site != phase || calls >= 12800) abort();
    static uint64_t row[4][3];
    row[site][1] = ns(CLOCK_MONOTONIC);
    row[site][2] = ns(CLOCK_THREAD_CPUTIME_ID);
    g_byte_array_set_size(buf, 0);
    if (qemu_plugin_read_register(counter, buf) != 8 || buf->len != 8) abort();
    memcpy(&row[site][0], buf->data, 8);
    if (++phase != 4) return;
    phase = 0;
    if (fprintf(out, "%u", ++calls) < 0) abort();
    for (unsigned i = 0; i < 4; i++)
        for (unsigned j = 0; j < 3; j++)
            if (fprintf(out, " %"PRIu64, row[i][j]) < 0) abort();
    if (fputc('\n', out) == EOF || (!(calls % 128) && fflush(out))) abort();
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uint32_t word;
        if (qemu_plugin_insn_data(insn, &word, 4) != 4 ||
            (word & ~0x60u) != 0xd5032c1f) continue;
        qemu_plugin_register_vcpu_insn_exec_cb(insn, edge,
            QEMU_PLUGIN_CB_R_REGS, (void *)(uintptr_t)((word >> 5) & 3));
    }
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_INTERVAL_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx"))) return -1;
    qemu_plugin_register_vcpu_init_cb(id, init);
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
