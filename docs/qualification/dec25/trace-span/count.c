// SPDX-License-Identifier: BSD-2-Clause
// Count uninterrupted Arm direct publications, magic load through head release.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *output;
static uint8_t text[65536];
static size_t length;
static uint64_t begin, end;
static unsigned count;

static void step(unsigned cpu, void *arg)
{
    (void)cpu;
    uintptr_t n = (uintptr_t)arg;
    if (!n) count = 0;
    else if (count) count += n;
}

static void point(unsigned cpu, void *arg)
{
    (void)cpu;
    uintptr_t pc = (uintptr_t)arg;
    if (pc == begin) count = 1;
    else if (count) {
        ++count;
        if (pc != end) return;
        if (fprintf(output, "%u\n", count) < 0 || fflush(output)) abort();
        count = 0;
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
    if ((pc <= begin && begin < pc + 4*n) || (pc <= end && end < pc + 4*n)) {
        for (size_t i = 0; i < n; ++i)
            qemu_plugin_register_vcpu_insn_exec_cb(qemu_plugin_tb_get_insn(tb,i),
                point,QEMU_PLUGIN_CB_NO_REGS,(void *)(uintptr_t)(pc+4*i));
    } else {
        qemu_plugin_register_vcpu_tb_exec_cb(tb,step,QEMU_PLUGIN_CB_NO_REGS,(void *)n);
    }
}
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *file=getenv("AOS_TEXT"), *out=getenv("AOS_COUNT"), *site=getenv("AOS_SITE");
    if (!file || !out || !site || argc || !info->system_emulation ||
        info->system.max_vcpus!=1 || strcmp(info->target_name,"aarch64")) return -1;
    if (sscanf(site,"%lx,%lx",&begin,&end)!=2) return -1;
    FILE *input=fopen(file,"rb");
    if (!input) return -1;
    length=fread(text,1,sizeof(text),input);
    if (!feof(input) || ferror(input) || fclose(input) || length < 8 ||
        begin < 0x400000 || end > 0x400000+length-4 || begin >= end || (begin|end)%4) return -1;
    output=fopen(out,"wx");
    if (!output) return -1;
    qemu_plugin_register_vcpu_tb_trans_cb(id,translate);
    return 0;
}
