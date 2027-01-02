// SPDX-License-Identifier: BSD-2-Clause
// Private QEMU 10.2.1 single Arm vCPU, pinned stock port.img only.
#define _GNU_SOURCE
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
struct site {
    uint32_t pc, opcode, address;
    char kind;
};
static const struct site sites[] = {
    {0x2000b8, 0xf9000293, 0x4000000, 'W'},
    {0x200060, 0xf9000109, 0x4002000, 'D'},
    {0x200450, 0xf9400108, 0x4000000, 'R'},
};
struct row {
    uint64_t wall, cpu, idle, value;
    char kind;
};
static struct row rows[131072];
static unsigned used, reads;
static uint64_t sleeping, idle_ns;
static FILE *out;

static uint64_t now(clockid_t clock)
{
    struct timespec t;
    if (clock_gettime(clock, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void idle(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu || sleeping) abort();
    sleeping = now(CLOCK_MONOTONIC);
}

static void resume(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu) abort();
    if (sleeping) idle_ns += now(CLOCK_MONOTONIC) - sleeping;
    sleeping = 0;
}

static void access_event(unsigned cpu, qemu_plugin_meminfo_t info,
                         uint64_t address, void *arg)
{
    const struct site *s = arg;
    qemu_plugin_mem_value val = qemu_plugin_mem_get_value(info);
    if (cpu || sleeping || address != s->address || val.type != QEMU_PLUGIN_MEM_VALUE_U64 ||
        qemu_plugin_mem_is_store(info) != (s->kind != 'R') ||
        used == G_N_ELEMENTS(rows) || reads == 6) abort();
    struct row *r = &rows[used++];
    r->wall = now(CLOCK_MONOTONIC);
    r->cpu = now(CLOCK_THREAD_CPUTIME_ID);
    r->idle = idle_ns;
    r->value = val.data.u64;
    r->kind = s->kind;
    // QEMU is killed after inspection. Flush only after the last STOP sample.
    if (r->kind == 'R' && ++reads == 6) {
        if (fprintf(out, "%d %d %u\n", getpid(), gettid(), used) < 0) abort();
        for (unsigned i = 0; i < used; ++i) {
            const struct row *p = &rows[i];
            if (fprintf(out, "%c %"PRIu64" %"PRIu64" %"PRIu64" %"PRIu64"\n",
                        p->kind, p->value, p->wall, p->cpu, p->idle) < 0) abort();
        }
        if (fclose(out)) abort();
    }
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        for (size_t j = 0; j < G_N_ELEMENTS(sites); ++j) {
            uint32_t op;
            if (qemu_plugin_insn_vaddr(insn) == sites[j].pc &&
                qemu_plugin_insn_data(insn, &op, sizeof(op)) == sizeof(op) && op == sites[j].opcode)
                qemu_plugin_register_vcpu_mem_cb(insn, access_event, QEMU_PLUGIN_CB_NO_REGS,
                                                QEMU_PLUGIN_MEM_RW, (void *)&sites[j]);
        }
    }
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    if (argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64")) return -1;
    out = fopen("stores.txt", "wx");
    if (!out) return -1;
    qemu_plugin_register_vcpu_idle_cb(id, idle);
    qemu_plugin_register_vcpu_resume_cb(id, resume);
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
