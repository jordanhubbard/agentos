// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic for the pinned seL4 ELF and a single AArch64 TCG vCPU.
#include <qemu-plugin.h>
#include <stdio.h>
#include <unistd.h>
#define REJECT()                                                               \
  do {                                                                         \
    fprintf(stderr, "invalid trace event at line %d\n", __LINE__);             \
    _exit(81);                                                                 \
  } while (0)
#include <stdlib.h>
#include <string.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;
static unsigned active;
static struct qemu_plugin_register *reg[2];
static GByteArray *buf;
static uint64_t tcb[3];
static unsigned pending;

static void init(qemu_plugin_id_t plugin, unsigned cpu) {
  (void)plugin;
  if (cpu)
    REJECT();
  GArray *list = qemu_plugin_get_registers();
  for (unsigned i = 0; i < list->len; ++i) {
    qemu_plugin_reg_descriptor r =
        g_array_index(list, qemu_plugin_reg_descriptor, i);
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

static uint64_t register_value(unsigned i) {
  uint64_t value;
  g_byte_array_set_size(buf, 0);
  if (qemu_plugin_read_register(reg[i], buf) != 8 || buf->len != 8)
    REJECT();
  memcpy(&value, buf->data, sizeof value);
  return value;
}

static uint64_t argval(unsigned i) {
  uint64_t value = register_value(i);
  if (!value)
    REJECT();
  return value;
}

// The callback can perturb timing. Buffer one full request before writing.
#include <time.h>
enum event {
  ENQUEUE,
  WAKE,
  SWITCH,
  IDLE,
  START,
  RETURNED,
  FINISH,
  FPU,
  BIND,
  ROLE0,
  ROLE1,
  ROLE2,
  BOUND
};
struct sample {
  unsigned event, role;
  uint64_t stamp;
};
#ifdef AOS_BATCH_OBSERVER
static struct sample samples[32768];
#else
static struct sample samples[512];
#endif
static unsigned used, request;
#ifdef AOS_THREAD_OBSERVER
#include "../trace-preempt/thread.h"
#define WINDOWS 400
#elif defined(AOS_FPU_OBSERVER)
#define WINDOWS 400
#else
#define WINDOWS 200
#endif
static const char *const names[] = {"enqueue", "wake",     "switch", "idle",
                                    "start",   "returned", "finish", "fpu"};

static uint64_t timestamp(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts))
    REJECT();
  return (uint64_t)ts.tv_sec * 1000000000u + ts.tv_nsec;
}

static void record(unsigned cpu, void *arg) {
  unsigned id = (uintptr_t)arg;
  if (cpu)
    REJECT();
  if (id == BIND) {
    if (!pending)
      return;
    if (tcb[pending - 1])
      REJECT();
    uint64_t value = argval(1);
    for (unsigned i = 0; i < 3; i++)
      if (tcb[i] == value)
        REJECT();
    tcb[pending - 1] = value;
    return;
  }
  if (id >= ROLE0) {
    if (active)
      REJECT();
    if (id == BOUND) {
      if (!pending || !tcb[pending - 1])
        REJECT();
      pending = 0;
    } else {
      if (pending || tcb[id - ROLE0])
        REJECT();
      pending = id - ROLE0 + 1;
    }
    return;
  }
  if (id == START) {
    if (active || pending || !tcb[0] || !tcb[1] || !tcb[2] || request == WINDOWS)
      REJECT();
    active = 1;
    ++request;
    used = 0;
#ifdef AOS_THREAD_OBSERVER
    before = snapshot();
#endif
  }
  if (!active) {
    if (id == RETURNED || id == FINISH)
      REJECT();
    return;
  }
  if (id == RETURNED) {
    if (active != 1)
      REJECT();
    active = 2;
#ifdef AOS_THREAD_PAUSE
    // Positive control only. Suspend the vCPU after the first plain reply.
    if (request == 2 && nanosleep(&(struct timespec){0, 25000000}, NULL))
      REJECT();
#endif
  }
  if (used == sizeof samples / sizeof samples[0])
    REJECT();
  uint64_t now = timestamp();
  unsigned role = 0;
  if (id <= SWITCH || id == FPU) {
    // switchLocalFpuOwner(NULL) releases the old owner. No TCB identity
    // leaves the plugin. Other kernel hooks still require a non-null TCB.
    uint64_t value = id == FPU ? register_value(0) : argval(0);
    if (value) {
      role = 1;
      while (role <= 3 && tcb[role - 1] != value)
        role++;
    }
  }
  samples[used++] = (struct sample){id, role, now};
  if (id == FINISH) {
    if (active != 2)
      REJECT();
    active = 0;
#ifdef AOS_THREAD_OBSERVER
    host_times();
#endif
    for (unsigned i = 0; i < used; ++i) {
      const struct sample *s = &samples[i];
      if (fprintf(out, "%u,%s,%u,%llu\n", request, names[s->event], s->role,
                  (unsigned long long)(s->stamp - samples[0].stamp)) < 0)
        REJECT();
    }
    if (fflush(out))
      REJECT();
  }
}

static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb) {
  (void)plugin;
  for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); ++i) {
    struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
    uintptr_t id;
    switch (qemu_plugin_insn_vaddr(insn)) {
#ifdef AOS_FPU_OBSERVER
    case 0xffc0014e10:
      id = FPU;
      break;
#endif
    case 0xffc001a5d0:
      id = BIND;
      break;
    case 0xffc001a320:
      id = ENQUEUE;
      break;
    case 0xffc0018be4:
      id = WAKE;
      break; // awaken's call to tcbReleaseRemove
    case 0xffc0018390:
      id = SWITCH;
      break;
    case 0xffc00111cc:
      id = IDLE;
      break;
    default: {
      uint32_t ins;
      if (qemu_plugin_insn_data(insn, &ins, 4) != 4 ||
          (ins & ~0xe0u) != 0xd5032c1fu)
        continue;
      unsigned hint = (ins >> 5) & 7u;
      if (hint == 3)
        continue;
      id = hint < 3 ? START + hint : ROLE0 + hint - 4;
    }
    }
    qemu_plugin_register_vcpu_insn_exec_cb(insn, record,
                                           (id <= SWITCH || id == BIND || id == FPU)
                                               ? QEMU_PLUGIN_CB_R_REGS
                                               : QEMU_PLUGIN_CB_NO_REGS,
                                           (void *)id);
  }
}
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
                                           const qemu_info_t *info, int argc,
                                           char **argv) {
  (void)argv;
  const char *path = getenv("AOS_SCHED_OUT");
  if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
      strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx")))
    return -1;
  qemu_plugin_register_vcpu_init_cb(id, init);
  qemu_plugin_register_vcpu_tb_trans_cb(id, translate);
  return 0;
}
