// SPDX-License-Identifier: BSD-2-Clause
// Private Arm TCG diagnostic for the pinned MCS kernel only.
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "budget probe failed at %d\n", __LINE__);                \
      _exit(81);                                                               \
    }                                                                          \
  } while (0)
static FILE *out;
static struct qemu_plugin_register *reg[27];
static GByteArray *buf;
static void init(qemu_plugin_id_t plugin, unsigned cpu) {
  (void)plugin;
  CHECK(!cpu);
  GArray *list = qemu_plugin_get_registers();
  for (unsigned i = 0; i < list->len; i++) {
    qemu_plugin_reg_descriptor r =
        g_array_index(list, qemu_plugin_reg_descriptor, i);
    if (r.name[0] == 'x' && r.name[1] >= '0' && r.name[1] <= '7' && !r.name[2])
      reg[r.name[1] - '0'] = r.handle;
#ifdef VERIFY_RETURN
    if (!strcmp(r.name, "x9")) reg[9] = r.handle;
    if (!strcmp(r.name, "x8"))
      reg[8] = r.handle;
    if (!strcmp(r.name, "x19"))
      reg[19] = r.handle;
    if (!strcmp(r.name, "x25"))
      reg[25] = r.handle;
    if (!strcmp(r.name, "x26"))
      reg[26] = r.handle;
#endif
  }
  g_array_free(list, TRUE);
  for (unsigned i = 0; i < 8; i++)
    CHECK(reg[i]);
#ifdef VERIFY_RETURN
  CHECK(reg[9] && reg[8] && reg[19] && reg[25] && reg[26]);
#endif
  buf = g_byte_array_new();
}
static uint64_t read_reg(unsigned i) {
  uint64_t v;
  g_byte_array_set_size(buf, 0);
  CHECK(qemu_plugin_read_register(reg[i], buf) == 8 && buf->len == 8);
  memcpy(&v, buf->data, 8);
  return v;
}
// A single synchronous request, possibly restarted on both sides.
enum {
  BIND = 1,
  CALL,
  REPLY,
  COMPARE,
  CHARGE,
  ACCEPT,
  QUEUE,
  TRANSFER,
  BEGIN = 96,
  END,
  CLIENT_START,
  CLIENT_END,
  SERVICE_START,
  SERVICE_END
};
struct sample {
  uint64_t head, used, first, last;
  unsigned attempts, queued;
};
static struct sample samples[2];
static uint64_t tcb[2], sc[2];
static unsigned binding, active, phase, side, windows;
struct step { uint64_t begin, elapsed, head, used; unsigned calls, shortfalls; };
static struct step steps[2];
static unsigned arm;
static uint64_t entry;
#ifdef VERIFY_RETURN
static int transferred;
#endif
static void event(unsigned cpu, void *data) {
  CHECK(!cpu);
  uintptr_t id = (uintptr_t)data;
  if (id == CLIENT_START || id == SERVICE_START) {
    CHECK(!binding && !active);
    binding = id == CLIENT_START ? 1 : 2;
    CHECK(!tcb[binding - 1]);
  }
  if (id == BIND && binding) {
    CHECK(!tcb[binding - 1]);
    tcb[binding - 1] = read_reg(1);
    sc[binding - 1] = read_reg(0);
  }
  if (id == CLIENT_END || id == SERVICE_END) {
    CHECK(binding == (id == CLIENT_END ? 1 : 2));
    CHECK(tcb[binding - 1] && sc[binding - 1]);
    binding = 0;
  }
  if (id == 102) {
    CHECK(!phase && !active && !arm && windows % 2 == 0);
    arm = 1;
    memset(steps, 0, sizeof steps);
    entry = read_reg(9);
  }
  if (id >= 103 && id <= 106) {
    CHECK(arm && !active && !phase && arm == id - 102);
    struct step *s = steps + (arm - 1) / 2;
    uint64_t now = read_reg(9);
    if (arm & 1) {
      CHECK(now >= entry);
      s->begin = now - entry;
    } else {
      CHECK(s->calls && now >= entry + s->begin && s->head >= s->used + 1250);
      s->elapsed = now - entry - s->begin;
    }
    arm++;
  }
  if ((arm == 2 || arm == 4) && id == COMPARE && read_reg(5) == sc[0]) {
    CHECK(read_reg(0) == UINT64_MAX);
    struct step *s = steps + (arm - 1) / 2;
    s->calls++;
    s->head = read_reg(3);
    s->used = read_reg(2);
    if (s->used + 1250 > s->head) s->shortfalls++;
  }
  if (id == BEGIN) {
    CHECK(!binding && !active && !phase);
    CHECK(tcb[0] && tcb[1] && tcb[0] != tcb[1] && sc[0] != sc[1]);
    active = 1;
    side = 0;
    memset(samples, 0, sizeof samples);
  }
  if (!active)
    return;
  if (id == QUEUE) {
    uint64_t who = read_reg(0);
    for (unsigned j = 0; j < 2; j++)
      if (tcb[j] == who)
        samples[j].queued++;
  }
#ifdef VERIFY_RETURN
  if (id == TRANSFER && read_reg(0) == tcb[1]) {
    CHECK(side == 2 && !transferred && read_reg(19) == tcb[0]);
    transferred = 1;
  }
#endif
  if (id == END) {
    CHECK(!phase && side == 2);
    struct sample a = samples[0], b = samples[1];
    CHECK(a.first <= a.last && a.last <= b.first && b.first <= b.last);
    fprintf(out, "%u", ++windows);
    for (unsigned j = 0; j < 2; j++) {
      struct sample s = samples[j];
      fprintf(out, ",%" PRIu64 ",%" PRIu64 ",%u,%u,%" PRIu64, s.head, s.used,
              s.attempts, s.queued, s.last - s.first);
    }
    fprintf(out, ",%" PRIu64, b.first - a.last);
#ifdef VERIFY_RETURN
    uint64_t end = read_reg(8), elapsed = read_reg(25), returned = read_reg(26);
    CHECK(transferred && elapsed <= end && end - elapsed <= a.first &&
          b.last <= returned && returned <= end);
    transferred = 0;
    fprintf(out, ",%" PRIu64 ",%" PRIu64 ",%" PRIu64, a.first - (end - elapsed),
            returned - b.last, end - returned);
#endif
    if (windows & 1) {
      CHECK(arm == 5 && end - elapsed >= entry);
      fprintf(out, ",%" PRIu64, end - elapsed - entry);
      for (unsigned k = 0; k < 2; ++k) {
        struct step s = steps[k];
        fprintf(out, ",%" PRIu64 ",%" PRIu64 ",%u,%u,%" PRIu64 ",%" PRIu64,
                s.begin, s.elapsed, s.calls, s.shortfalls, s.head, s.used);
      }
      arm = 0;
    }
    fputc(0x0a, out);
    CHECK(!fflush(out));
    active = 0;
    return;
  }
  if (side >= 2)
    return;
  if ((!side && id == CALL && read_reg(7) == tcb[0]) ||
      (side && id == REPLY && read_reg(6) == tcb[1])) {
    CHECK(!phase);
    phase = 1;
  }
  if (id == COMPARE && phase == 1) {
    CHECK(read_reg(0) == UINT64_MAX - side && read_reg(5) == sc[side] &&
          read_reg(1));
    struct sample *s = &samples[side];
    uint64_t used = read_reg(2), head = read_reg(3), now = read_reg(4);
    if (!s->attempts) {
      s->head = head;
      s->used = used;
      s->first = now;
    }
    CHECK(now >= s->last);
    s->last = now;
    s->attempts++;
    phase = (head < used || head - used < 1250) ? 2 : 3;
  }
  if ((id == CHARGE || id == ACCEPT) && phase) {
    CHECK((phase == 2 && id == CHARGE) || (phase == 3 && id == ACCEPT));
    if (id == ACCEPT)
      side++;
    phase = 0;
  }
}
static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb) {
  (void)plugin;
  for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); i++) {
    struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
    uintptr_t id;
    switch (qemu_plugin_insn_vaddr(insn)) {
#ifdef VERIFY_RETURN
    case 0xffc001c590:
      id = TRANSFER;
      break;
#endif
    case 0xffc001a5d0:
      id = BIND;
      break;
    case 0xffc0010d60:
      id = REPLY;
      break;
    case 0xffc0010a24:
      id = CALL;
      break;
    case 0xffc001f2dc:
      id = COMPARE;
      break;
    case 0xffc001f308:
      id = CHARGE;
      break;
    case 0xffc001f344:
      id = ACCEPT;
      break;
    case 0xffc001a320:
      id = QUEUE;
      break;
    default: {
      uint32_t word;
      if (qemu_plugin_insn_data(insn, &word, 4) != 4 ||
          (word & ~0x1e0u) != 0xd5032c1fu)
        continue;
      id = 96 + ((word >> 5) & 15);
    }
    }
    qemu_plugin_register_vcpu_insn_exec_cb(insn, event, QEMU_PLUGIN_CB_R_REGS,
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
