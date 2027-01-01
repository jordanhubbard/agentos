// SPDX-License-Identifier: BSD-2-Clause
// Compiled into the private single-vCPU QEMU interval observer only.
static uint64_t idle_at, idle_ns, cpu_start, cpu_end;
static unsigned events[5];

static uint64_t cpu_ns(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void idle(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (!(next & 1)) return;
    if (cpu || idle_at || tid != gettid()) abort();
    idle_at = ns();
}

static void resume(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (!(next & 1)) return;
    if (cpu || !idle_at || tid != gettid()) abort();
    idle_ns += ns() - idle_at;
    idle_at = 0;
    events[4]++;
}

static void hit(unsigned cpu, void *arg)
{
    if (cpu) abort();
    if (next & 1) events[(uintptr_t)arg]++;
}

static void observe_kernel(struct qemu_plugin_insn *insn, uint64_t addr)
{
    uintptr_t index;
    switch (addr) {
    case 0xffc00111cc: index = 0; break; // idle thread WFI
    case 0xffc001a320: index = 1; break; // tcbReleaseEnqueue
    case 0xffc0010940: index = 2; break; // c_handle_interrupt
    case 0xffc001ba84: index = 3; break; // endTimeslice
    default: return;
    }
    qemu_plugin_register_vcpu_insn_exec_cb(insn, hit, QEMU_PLUGIN_CB_NO_REGS, (void *)index);
}

#ifdef AOS_INTERVAL_PARK
// Count execution from the first observed post-signal WFE to the
// interrupt leaving this two-instruction loop. Discard no partial span.
static uint64_t parked_at, parked_ns;
static unsigned spans;

static void park_entry(unsigned cpu, void *arg)
{
    (void)arg;
    if (cpu) abort();
    if ((next & 1) && !parked_at) parked_at = cpu_ns();
}

static void interrupt(qemu_plugin_id_t id, unsigned cpu,
                      enum qemu_plugin_discon_type type, uint64_t from, uint64_t to)
{
    (void)id;
    (void)to;
    if (!parked_at) return;
    if (cpu || type != QEMU_PLUGIN_DISCON_INTERRUPT ||
        (from != 0x400114 && from != 0x400118)) abort();
    parked_ns += cpu_ns() - parked_at;
    parked_at = 0;
    spans++;
}
#endif
