// SPDX-License-Identifier: BSD-2-Clause
// Disposable single-vCPU Arm lab only. Log execution of five HINTs
// without reading customer memory or relying on the service under test.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static uintptr_t next_stage = 104;

static void stage(unsigned cpu, void *data)
{
    uintptr_t id = (uintptr_t)data;
    if (cpu || id != next_stage++ ||
        fprintf(out, "%u\n", (unsigned)id) < 0 || fflush(out))
        _exit(81);
}

static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb)
{
    (void)plugin;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uint32_t word;
        if (qemu_plugin_insn_data(insn, &word, 4) != 4 ||
            (word & ~0xe0u) != (0xd503201fu | (104u << 5)))
            continue;
        uintptr_t id = (word >> 5) & 127u;
        if (id > 108) continue;
        qemu_plugin_register_vcpu_insn_exec_cb(insn, stage, QEMU_PLUGIN_CB_NO_REGS,
                                              (void *)id);
    }
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
                                          const qemu_info_t *info, int argc,
                                          char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_SCHED_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx")))
        return -1;
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
