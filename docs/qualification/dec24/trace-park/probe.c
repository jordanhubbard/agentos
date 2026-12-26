// SPDX-License-Identifier: BSD-2-Clause
// Single-vCPU lab only. HINT 96..99 bound the original timing windows.
// 100 tags a child about to signal, 101 tags each successful idle iteration.
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active, signals, between, during;

static void record(unsigned cpu, void *arg)
{
    uintptr_t id = (uintptr_t)arg;
    if (cpu) abort();
    if (id == 100) {
        signals++;
    } else if (id == 101) {
        if (active) during++;
        else between++;
    } else if (!(id & 1)) {
        if (active) abort();
        active = id;
    } else {
        if (active + 1 != id) abort();
        fprintf(out, "%s,%u,%u,%u\n", active == 96 ? "batch" : "direct",
                signals, between, during);
        active = between = during = 0;
        fflush(out);
    }
}

static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb)
{
    (void)plugin;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uint32_t word;
        if (qemu_plugin_insn_data(insn, &word, 4) != 4 ||
            (word & ~0xfe0u) != 0xd503201fu) continue;
        uintptr_t id = (word >> 5) & 127;
        if (id >= 96 && id <= 101)
            qemu_plugin_register_vcpu_insn_exec_cb(insn, record,
                QEMU_PLUGIN_CB_NO_REGS, (void *)id);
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
