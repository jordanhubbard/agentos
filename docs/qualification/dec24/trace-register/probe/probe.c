// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic for the pinned seL4 ELF and a single AArch64 TCG vCPU.
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active, window;
static uintptr_t last;

static void record(unsigned cpu, void *arg)
{
    if (cpu) abort();
    uintptr_t pc = (uintptr_t)arg;
    if (pc == 1) {
        if (active || ++window > 200) abort();
        active = 1;
        last = 0;
        fprintf(out, "%u,begin,0\n", window);
    } else if (pc == 2) {
        if (!active) abort();
        active = 0;
        fprintf(out, "%u,end,0\n", window);
        if (fflush(out)) abort();
    } else if (active) {
        switch (pc) {
        case 0xffc0010a00: fprintf(out, "%u,call,0\n", window); break;
        case 0xffc0010d40: fprintf(out, "%u,reply,0\n", window); break;
        case 0xffc0010afc: fprintf(out, "%u,call-slow,%lx\n", window, (unsigned long)last); break;
        case 0xffc0010ef0: fprintf(out, "%u,reply-slow,%lx\n", window, (unsigned long)last); break;
        case 0xffc0010cc8: fprintf(out, "%u,call-fast,0\n", window); break;
        case 0xffc00110a8: fprintf(out, "%u,reply-fast,0\n", window); break;
        }
        last = pc;
    }
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); i++) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uintptr_t pc = qemu_plugin_insn_vaddr(insn);
        if (pc < 0xffc0010a00 || pc >= 0xffc00111a0) {
            uint32_t op;
            if (qemu_plugin_insn_data(insn, &op, 4) != 4) continue;
            if (op == 0xd5032c5f) pc = 1;       // HINT 98
            else if (op == 0xd5032c7f) pc = 2;  // HINT 99
            else continue;
        }
        qemu_plugin_register_vcpu_insn_exec_cb(insn, record, QEMU_PLUGIN_CB_NO_REGS, (void *)pc);
    }
}
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_SCHED_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx"))) return -1;
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
