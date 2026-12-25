// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic for single-vCPU Arm collector WRITE, excluding kernel and driver.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *output;
static uint8_t text[65536];
static size_t length;
static enum { IDLE, REQUEST, WAIT, RESPONSE } phase;
static uint64_t resume;
static unsigned pre, post;

static void outside(unsigned cpu, void *arg)
{
    (void)cpu;
    (void)arg;
    if (phase != WAIT) phase = IDLE;
}

static void step(unsigned cpu, void *arg)
{
    (void)cpu;
    uintptr_t pc = (uintptr_t)arg;
    uint32_t op;
    memcpy(&op, text + (pc - 0x400000), sizeof(op));
    if (op == 0xd5032ddf) {
        pre = post = 0;
        phase = REQUEST;
        return;
    }
    if (phase == WAIT && pc == resume) phase = RESPONSE;
    if (phase == REQUEST) {
        ++pre;
        if (op == 0xd4000001) {
            phase = WAIT;
            resume = pc + 4;
        }
    } else if (phase == RESPONSE) {
        if (op == 0xd5032dff) {
            if (fprintf(output,"%u,%u\n",pre,post)<0 || fflush(output)) abort();
            phase = IDLE;
        } else if (op == 0xd4000001) phase = IDLE;
        else ++post;
    }
}

static void translate(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    uint64_t pc = qemu_plugin_tb_vaddr(tb);
    size_t n = qemu_plugin_tb_n_insns(tb);
    // Every other domain, including kernel entry, cancels a partial sample.
    // Other PDs share virtual addresses so compare the linked bytes too.
    if (pc < 0x400000 || pc >= 0x400000 + length || n > (0x400000 + length-pc)/4)
        n = 0;
    for (size_t i = 0; i < n; ++i) {
        uint8_t word[4];
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb,i);
        if (qemu_plugin_insn_vaddr(insn) != pc+4*i ||
            qemu_plugin_insn_data(insn,word,4) != 4 ||
            memcmp(word,text+(pc-0x400000)+4*i,4)) { n=0; break; }
    }
    if (!n) qemu_plugin_register_vcpu_tb_exec_cb(tb,outside,QEMU_PLUGIN_CB_NO_REGS,NULL);
    for (size_t i = 0; i < n; ++i)
        qemu_plugin_register_vcpu_insn_exec_cb(qemu_plugin_tb_get_insn(tb,i),
            step,QEMU_PLUGIN_CB_NO_REGS,(void *)(uintptr_t)(pc+4*i));
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *file=getenv("AOS_TEXT"), *out=getenv("AOS_COUNT");
    if (!file || !out || argc || !info->system_emulation ||
        info->system.max_vcpus!=1 || strcmp(info->target_name,"aarch64")) return -1;
    FILE *input=fopen(file,"rb");
    if (!input) return -1;
    length=fread(text,1,sizeof(text),input);
    if (!feof(input) || ferror(input) || fclose(input) || length < 8) return -1;
    output=fopen(out,"wx");
    if (!output) return -1;
    qemu_plugin_register_vcpu_tb_trans_cb(id,translate);
    return 0;
}
