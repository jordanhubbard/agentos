// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic for the pinned seL4 ELF and a single AArch64 TCG vCPU.
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active, events[4];
static void record(unsigned cpu, void *arg)
{
    uintptr_t id = (uintptr_t)arg;
    if (cpu) abort();
    if (id < 4) {
        if (active) events[id]++;
    } else if (!(id & 1)) {
        if (active) abort();
        active = id;
        memset(events, 0, sizeof events);
    } else {
        if (active + 1 != id) abort();
        fprintf(out, "%s,%u,%u,%u,%u\n", active == 4 ? "batch" : "direct",
                events[0], events[1], events[2], events[3]);
        active = 0;
        fflush(out);
    }
}
static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb)
{
    (void)plugin;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uintptr_t id;
        switch (qemu_plugin_insn_vaddr(insn)) {
        case 0xffc001a320: id = 0; break; // tcbReleaseEnqueue
        case 0xffc00111cc: id = 1; break; // idle_thread WFI
        case 0xffc0010940: id = 2; break; // c_handle_interrupt
        case 0xffc001ba84: id = 3; break; // endTimeslice
        default: {
            uint32_t ins;
            if (qemu_plugin_insn_data(insn, &ins, 4) != 4 ||
                (ins & ~0x60u) != 0xd5032c1fu) continue;
            id = 4 + ((ins >> 5) & 3u); // HINT 96..99
        }
        }
        qemu_plugin_register_vcpu_insn_exec_cb(insn, record, QEMU_PLUGIN_CB_NO_REGS,
                                               (void *)id);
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
