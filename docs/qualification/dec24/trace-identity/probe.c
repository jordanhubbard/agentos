// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic for the pinned seL4 ELF and a single AArch64 TCG vCPU.
#include <qemu-plugin.h>
#include <stdio.h>
#include <unistd.h>
#define REJECT()                                                                                   \
    do {                                                                                           \
        fprintf(stderr, "invalid trace event at line %d\n", __LINE__);                             \
        _exit(81);                                                                                 \
    } while (0)
#include <stdlib.h>
#include <string.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active, events[4];
static struct qemu_plugin_register *reg[2];
static GByteArray *buf;
static uint64_t tcb[3];
static unsigned pending, counts[4];

static void init(qemu_plugin_id_t plugin, unsigned cpu)
{
    (void)plugin;
    if (cpu)
        REJECT();
    GArray *list = qemu_plugin_get_registers();
    for (unsigned i = 0; i < list->len; ++i) {
        qemu_plugin_reg_descriptor r = g_array_index(list, qemu_plugin_reg_descriptor, i);
        if (!strcmp(r.name, "x0"))
            reg[0] = r.handle;
        if (!strcmp(r.name, "x1"))
            reg[1] = r.handle;
    }
    g_array_free(list, TRUE);
    if (!reg[0] || !reg[1])
        REJECT();
    buf = g_byte_array_new();
}

static uint64_t argval(unsigned i)
{
    uint64_t value;
    g_byte_array_set_size(buf, 0);
    if (qemu_plugin_read_register(reg[i], buf) != 8 || buf->len != 8)
        REJECT();
    memcpy(&value, buf->data, sizeof value);
    if (!value)
        REJECT();
    return value;
}
static void record(unsigned cpu, void *arg)
{
    uintptr_t id = (uintptr_t)arg;
    if (cpu)
        REJECT();
    if (id == 12) {
        if (pending) {
            if (tcb[pending - 1])
                REJECT();
            uint64_t value = argval(1);
            for (unsigned i = 0; i < 3; i++)
                if (tcb[i] == value)
                    REJECT();
            tcb[pending - 1] = value;
        }
        return;
    }
    if (id >= 8) {
        if (active)
            REJECT();
        if (id == 11) {
            if (!pending || !tcb[pending - 1])
                REJECT();
            pending = 0;
        } else {
            if (pending || tcb[id - 8])
                REJECT();
            pending = id - 7;
        }
        return;
    }
    if (id == 0 && active) {
        uint64_t value = argval(0);
        unsigned i = 0;
        while (i < 3 && tcb[i] != value)
            i++;
        counts[i]++;
    }
    if (id < 4) {
        if (active)
            events[id]++;
    } else if (!(id & 1)) {
        if (active)
            REJECT();
        active = id;
        if (pending || !tcb[0] || !tcb[1] || !tcb[2])
            REJECT();
        memset(counts, 0, sizeof counts);
        memset(events, 0, sizeof events);
    } else {
        if (active + 1 != id)
            REJECT();
        fprintf(out, "%s,%u,%u,%u,%u,%u,%u,%u,%u\n", active == 4 ? "batch" : "direct", events[0],
                events[1], events[2], events[3], counts[0], counts[1], counts[2], counts[3]);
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
        case 0xffc001a5d0:
            id = 12;
            break; // schedContext_bindTCB
        case 0xffc001a320:
            id = 0;
            break; // tcbReleaseEnqueue
        case 0xffc00111cc:
            id = 1;
            break; // idle_thread WFI
        case 0xffc0010940:
            id = 2;
            break; // c_handle_interrupt
        case 0xffc001ba84:
            id = 3;
            break; // endTimeslice
        default: {
            uint32_t ins;
            if (qemu_plugin_insn_data(insn, &ins, 4) != 4 || (ins & ~0xe0u) != 0xd5032c1fu)
                continue;
            id = 4 + ((ins >> 5) & 7u); // HINT 96..103
        }
        }
        qemu_plugin_register_vcpu_insn_exec_cb(
            insn, record, (id == 0 || id == 12) ? QEMU_PLUGIN_CB_R_REGS : QEMU_PLUGIN_CB_NO_REGS,
            (void *)id);
    }
}
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc,
                                           char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_SCHED_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx")))
        return -1;
    qemu_plugin_register_vcpu_init_cb(id, init);
    qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
    return 0;
}
