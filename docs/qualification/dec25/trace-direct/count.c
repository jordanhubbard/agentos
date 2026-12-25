// SPDX-License-Identifier: BSD-2-Clause
// Count uninterrupted Arm serial service paths only. No payload capture.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *output;
static uint8_t text[65536];
static size_t length;
static uint64_t reply;
static unsigned count;
static struct qemu_plugin_register *reg[4];
static GByteArray *buf;

static void init(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu) abort();
    GArray *list = qemu_plugin_get_registers();
    for (unsigned i = 0; i < list->len; ++i) {
        qemu_plugin_reg_descriptor r = g_array_index(list, qemu_plugin_reg_descriptor, i);
        if (r.name[0]=='x' && r.name[1]>='0' && r.name[1]<='3' && !r.name[2])
            reg[r.name[1]-'0'] = r.handle;
    }
    g_array_free(list, TRUE);
    for (unsigned i = 1; i <= 3; ++i) if (!reg[i]) abort();
    buf = g_byte_array_new();
}

static uint64_t get(unsigned i)
{
    uint64_t v;
    g_byte_array_set_size(buf, 0);
    if (qemu_plugin_read_register(reg[i], buf) != 8 || buf->len != 8) abort();
    memcpy(&v,buf->data,8);
    return v;
}

static void step(unsigned cpu, void *arg)
{
    (void)cpu;
    uintptr_t n = (uintptr_t)arg;
    if (!n) count = 0;
    else if (count) count += n;
}

static void start(unsigned cpu, void *arg)
{
    (void)cpu;
    // MessageInfo label, caps, length, MR0 and MR1.
    count = get(1) == ((0x2005u << 12) | 8u) && get(2) == 0x2005 && get(3) == 4
        ? (unsigned)(uintptr_t)arg : 0;
}

static void finish(unsigned cpu, void *arg)
{
    (void)cpu; (void)arg;
    if (!count) return;
    uint64_t rc = get(2);
    if (get(1) != ((rc << 12) | 8) || !((rc==0 && get(3)==20) || (rc==4 && get(3)==4)))
        abort();
    if (fprintf(output,"%u,%u\n",(unsigned)rc,count)<0 || fflush(output)) abort();
    count = 0;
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
    if (n && pc == reply+4)
        qemu_plugin_register_vcpu_tb_exec_cb(tb,start,QEMU_PLUGIN_CB_R_REGS,(void *)n);
    else
        qemu_plugin_register_vcpu_tb_exec_cb(tb,step,QEMU_PLUGIN_CB_NO_REGS,(void *)n);
    if (n && pc+4*n == reply+4)
        qemu_plugin_register_vcpu_insn_exec_cb(qemu_plugin_tb_get_insn(tb,n-1),
                                               finish,QEMU_PLUGIN_CB_R_REGS,NULL);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *file=getenv("AOS_TEXT"), *out=getenv("AOS_COUNT"), *site=getenv("AOS_SITE");
    if (!file || !out || !site || argc || !info->system_emulation ||
        info->system.max_vcpus!=1 || strcmp(info->target_name,"aarch64")) return -1;
    reply=strtoull(site,NULL,0);
    FILE *input=fopen(file,"rb");
    if (!input) return -1;
    length=fread(text,1,sizeof(text),input);
    if (!feof(input) || ferror(input) || fclose(input) || length < 8 ||
        reply < 0x400000 || reply > 0x400000+length-8 || reply%4 ||
        memcmp(text+(reply-0x400000),"\x01\x00\x00\xd4",4)) return -1;
    output=fopen(out,"wx");
    if (!output) return -1;
    qemu_plugin_register_vcpu_init_cb(id,init);
    qemu_plugin_register_vcpu_tb_trans_cb(id,translate);
    return 0;
}
