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
static struct qemu_plugin_register *reg[8];
static GByteArray *buf;
static uint64_t requester, sc;
static int binding, active, phase;
static unsigned windows, attempts, charges, accepted, queued;
static uint64_t first_used, first_head;

static void init(qemu_plugin_id_t plugin, unsigned cpu) {
  (void)plugin;
  CHECK(!cpu);
  GArray *list = qemu_plugin_get_registers();
  for (unsigned i = 0; i < list->len; i++) {
    qemu_plugin_reg_descriptor r =
        g_array_index(list, qemu_plugin_reg_descriptor, i);
    if (r.name[0] == 'x' && r.name[1] >= '0' && r.name[1] <= '7' && !r.name[2])
      reg[r.name[1] - '0'] = r.handle;
  }
  g_array_free(list, TRUE);
  for (unsigned i = 0; i < 8; i++)
    CHECK(reg[i]);
  buf = g_byte_array_new();
}
static uint64_t read_reg(unsigned i) {
  uint64_t v;
  g_byte_array_set_size(buf, 0);
  CHECK(qemu_plugin_read_register(reg[i], buf) == 8 && buf->len == 8);
  memcpy(&v, buf->data, 8);
  return v;
}
enum {
  BIND = 1,
  CALL,
  COMPARE,
  CHARGE,
  ACCEPT,
  QUEUE,
  BEGIN = 96,
  END,
  BIND_START,
  BIND_END
};
static void event(unsigned cpu, void *data) {
  CHECK(!cpu);
  uintptr_t id = (uintptr_t)data;
  if (id == BIND_START) {
    CHECK(!binding && !requester);
    binding = 1;
  }
  if (id == BIND && binding) {
    CHECK(!requester);
    requester = read_reg(1);
    sc = read_reg(0);
  }
  if (id == BIND_END) {
    CHECK(binding && requester && sc);
    binding = 0;
  }
  if (id == BEGIN) {
    CHECK(!binding && requester && !active && !phase);
    active = 1;
    attempts = charges = accepted = queued = 0;
  }
  if (!active)
    return;
  if (id == CALL && read_reg(7) == requester) {
    CHECK(!phase);
    phase = 1;
  }
  if (id == COMPARE && phase == 1) {
    CHECK(read_reg(0) == UINT64_MAX && read_reg(5) == sc);
    uint64_t used = read_reg(2), head = read_reg(3);
    if (!attempts) {
      first_used = used;
      first_head = head;
    }
    attempts++;
    CHECK(read_reg(1) != 0);
    phase = (head < used || head - used < 1250) ? 2 : 3;
  }
  if ((id == CHARGE || id == ACCEPT) && phase) {
    CHECK((phase == 2 && id == CHARGE) || (phase == 3 && id == ACCEPT));
    if (id == CHARGE)
      charges++;
    else
      accepted++;
    phase = 0;
  }
  if (id == QUEUE && read_reg(0) == requester)
    queued++;
  if (id == END) {
    CHECK(!phase && accepted == 1 && attempts == charges + 1);
    fprintf(out, "%u,%" PRIu64 ",%" PRIu64 ",%u,%u,%u\n", ++windows, first_head,
            first_used, attempts, charges, queued);
    CHECK(!fflush(out));
    active = 0;
  }
}
static void translate(qemu_plugin_id_t plugin, struct qemu_plugin_tb *tb) {
  (void)plugin;
  for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); i++) {
    struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
    uintptr_t id;
    switch (qemu_plugin_insn_vaddr(insn)) {
    case 0xffc001a5d0:
      id = BIND;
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
          (word & ~0x60u) != 0xd5032c1fu)
        continue;
      id = 96 + ((word >> 5) & 3);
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
