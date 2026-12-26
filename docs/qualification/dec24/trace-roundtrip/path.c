// SPDX-License-Identifier: BSD-2-Clause
// Lab only. Count kernel instruction entries without inspecting guest data.
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active, count;
enum event { CALL_FALLBACK, CALL_FAST, REPLY_FALLBACK, REPLY_FAST, START, END };
static unsigned hits[START];

static void observe(unsigned cpu, void *arg)
{
    uintptr_t event = (uintptr_t)arg;
    if (cpu) _exit(80);
    if (event == START) {
        if (active || ++count > 12800) _exit(81);
        active = 1;
        memset(hits, 0, sizeof hits);
    } else if (event == END) {
        if (!active || fprintf(out, "%u,%u,%u,%u,%u\n", count,
            hits[0], hits[1], hits[2], hits[3]) < 0 ||
            (count % 128 == 0 && fflush(out))) _exit(82);
        active = 0;
    } else if (active) {
        if (++hits[event] == 0) _exit(83);
    }
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        uintptr_t event;
        uint32_t word;
        if (qemu_plugin_insn_data(insn, &word, 4) != 4) continue;
        switch (qemu_plugin_insn_vaddr(insn)) {
        case 0xffc0010b00: event = CALL_FALLBACK; break;
        case 0xffc0010cc8: event = CALL_FAST; break;
        case 0xffc0010ef4: event = REPLY_FALLBACK; break;
        case 0xffc00110a8: event = REPLY_FAST; break;
        default:
            if (word == 0xd5032c1f) event = START;       // hint #96
            else if (word == 0xd5032c3f) event = END;    // hint #97
            else continue;
        }
        qemu_plugin_register_vcpu_insn_exec_cb(insn, observe,
            QEMU_PLUGIN_CB_NO_REGS, (void *)event);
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
