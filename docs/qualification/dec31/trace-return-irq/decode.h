// SPDX-License-Identifier: BSD-2-Clause
// Single-vCPU QEMU only. No callbacks write to guest memory.
static struct {
    uint64_t begin, end, sleep;
    unsigned count[5];
} decode;

static void mark(unsigned cpu, void *arg)
{
    if (cpu || (next % 8 != 1 && next % 8 != 3) || idle_at || tid != gettid())
        abort();
    if (!arg) {
        if (decode.begin) abort();
        memcpy(decode.count, events, sizeof(events));
        decode.sleep = idle_ns;
        decode.begin = ns();
    } else {
        if (!decode.begin || decode.end) abort();
        decode.end = ns();
        decode.sleep = idle_ns - decode.sleep;
        for (unsigned i = 0; i < 5; i++) decode.count[i] = events[i] - decode.count[i];
    }
}

static void observe_decode(struct qemu_plugin_insn *insn, uint64_t addr)
{
    uint32_t word;
    if (addr != 0x4020d0 && addr != 0x402180) return;
    if (qemu_plugin_insn_data(insn, &word, 4) == 4 &&
        word == (addr == 0x4020d0 ? 0x9240182e : 0xd53be030))
        qemu_plugin_register_vcpu_insn_exec_cb(insn, mark,
            QEMU_PLUGIN_CB_NO_REGS, (void *)(uintptr_t)(addr == 0x402180));
}

static void emit_decode(unsigned site)
{
    if ((site == 1) != (decode.begin && decode.end)) abort();
    if (fprintf(out, " %"PRIu64" %"PRIu64" %"PRIu64, decode.begin, decode.end,
                decode.sleep) < 0) abort();
    for (unsigned i = 0; i < 5; i++)
        if (fprintf(out, " %u", decode.count[i]) < 0) abort();
    memset(&decode, 0, sizeof(decode));
}
