// SPDX-License-Identifier: BSD-2-Clause
// Private single-vCPU lab only. Sites belong to the pinned child_spawn_parent.
#define _GNU_SOURCE
#include <fcntl.h>
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static struct qemu_plugin_register *regs[5];
static GByteArray *buf;
static int fd = -1;
static pid_t tid;
static unsigned next;
struct stamp {
    uint64_t before, wait, after;
};
static struct stamp start;

static uint64_t ns(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

#ifdef AOS_INTERVAL_CPU
#include "../trace-interval-cpu/cpu.h"
#endif

static struct stamp sample(void)
{
    char line[128];
    struct stamp s = {.before = ns()};
    ssize_t n = pread(fd, line, sizeof(line)-1, 0);
    s.after = ns();
    if (n <= 0 || n >= (ssize_t)sizeof(line)-1) abort();
    line[n] = 0;
    uint64_t run, slices;
    if (sscanf(line, "%"SCNu64" %"SCNu64" %"SCNu64, &run, &s.wait, &slices) != 3 ||
        !run || !slices) abort();
    return s;
}

static void init(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu || buf) abort();
    const char *names[] = {"x13", "x16", "x17", "x18", "x8"};
    GArray *list = qemu_plugin_get_registers();
    for (unsigned i = 0; i < list->len; i++) {
        qemu_plugin_reg_descriptor d = g_array_index(list, qemu_plugin_reg_descriptor, i);
        for (unsigned j = 0; j < 5; j++)
            if (!strcmp(d.name, names[j])) regs[j] = d.handle;
    }
    g_array_free(list, TRUE);
    for (unsigned j = 0; j < 5; j++) if (!regs[j]) abort();
    buf = g_byte_array_new();
}

static uint64_t tick(unsigned i)
{
    uint64_t value;
    g_byte_array_set_size(buf, 0);
    if (qemu_plugin_read_register(regs[i], buf) != 8 || buf->len != 8) abort();
    memcpy(&value, buf->data, sizeof(value));
    return value;
}

static void edge(unsigned cpu, void *arg)
{
    unsigned site = (uintptr_t)arg;
    // Each generation runs two direct requests, then two batches.
    unsigned expected = (next % 8) / 4 * 2 + next % 2;
    if (expected == 3 && ((next / 8 + 1 + next / 2) % 2) == 0) expected = 5;
    if (cpu || next >= 800 || site != expected) abort();
    if (!next) {
        tid = gettid();
        fd = open("/proc/thread-self/schedstat", O_RDONLY | O_CLOEXEC);
    }
    if (fd < 0 || gettid() != tid) abort();
    next++;
    if (!(site & 1)) {
        start = sample();
#ifdef AOS_INTERVAL_CPU
        memset(events, 0, sizeof(events));
        idle_ns = 0;
#ifdef AOS_INTERVAL_PARK
        spans = 0;
        parked_ns = 0;
#endif
        cpu_start = cpu_ns();
#endif
        return;
    }
#ifdef AOS_INTERVAL_CPU
    cpu_end = cpu_ns();
    if (idle_at) abort();
#endif
    struct stamp end = sample();
    uint64_t a = tick(site == 1 ? 0 : 3), b = tick(site == 1 ? 2 : 4);
    uint64_t ipc = site == 1 ? tick(1) - a : 0;
    if (fprintf(out, "%d %d %u %u %"PRIu64" %"PRIu64" %"PRIu64
                " %"PRIu64" %"PRIu64" %"PRIu64" %"PRIu64" %"PRIu64" %"PRIu64,
                getpid(), tid, next/2, site, a, ipc, b,
                start.before, start.wait, start.after, end.before, end.wait, end.after) < 0)
        abort();
#ifdef AOS_INTERVAL_CPU
    if (fprintf(out, " %"PRIu64" %"PRIu64" %"PRIu64" %u %u %u %u %u",
                cpu_start, cpu_end, idle_ns, events[0], events[1], events[2], events[3], events[4]) < 0)
        abort();
#endif
#ifdef AOS_INTERVAL_PARK
    if (parked_at || fprintf(out, " %u %"PRIu64, spans, parked_ns) < 0) abort();
#endif
    if (fputc('\n', out) == EOF) abort();
    if (!(next % 8) && fflush(out)) abort();
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    const uint64_t pc[] = {0x402080, 0x402350, 0x402430, 0x4027a0, 0x4025e0};
    const uint32_t word[] = {0xd53be02d, 0xcb0d020f, 0xd53be032, 0xcb120109, 0xcb120109};
    for (size_t j = 0; j < qemu_plugin_tb_n_insns(tb); j++) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, j);
        uint64_t addr = qemu_plugin_insn_vaddr(insn);
#ifdef AOS_INTERVAL_CPU
        observe_kernel(insn, addr);
#ifdef AOS_INTERVAL_PARK
        uint32_t wfe;
        if (addr == 0x400114 && qemu_plugin_insn_data(insn, &wfe, 4) == 4 && wfe == 0xd503205f)
            qemu_plugin_register_vcpu_insn_exec_cb(insn, park_entry, QEMU_PLUGIN_CB_NO_REGS, NULL);
#endif
#endif
        for (uintptr_t i = 0; i < 5; i++) {
            uint32_t op;
            if (pc[i] == addr && qemu_plugin_insn_data(insn, &op, 4) == 4 && op == word[i])
                qemu_plugin_register_vcpu_insn_exec_cb(insn, edge,
                    i == 1 || i >= 3 ? QEMU_PLUGIN_CB_R_REGS : QEMU_PLUGIN_CB_NO_REGS, (void *)(i == 4 ? 5 : i));
        }
    }
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_INTERVAL_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64")) return -1;
    out = fopen(path, "wx");
    if (!out) return -1;
#ifdef AOS_INTERVAL_CPU
    qemu_plugin_register_vcpu_idle_cb(id, idle);
    qemu_plugin_register_vcpu_resume_cb(id, resume);
#endif
#ifdef AOS_INTERVAL_PARK
    qemu_plugin_register_vcpu_discon_cb(id, QEMU_PLUGIN_DISCON_INTERRUPT, interrupt);
#endif
    qemu_plugin_register_vcpu_init_cb(id, init);
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
