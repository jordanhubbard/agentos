// SPDX-License-Identifier: BSD-2-Clause
// Direct mixed Linux QEMU only. Console observations are not identities.
// Report every slot even when the first one lacks evidence.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum { KERNEL, UART, SMP, INIT, CLOCK, ARCH, BOOT, READY, STAGES };
static const char *const names[] = {"linux", "early_uart", "four_cpus",
                                    "init",  "clock",      "arch",
                                    "boot",  "links"};
static const char *const markers[] = {
    "Linux version 7.0.0-14-generic ",
    "printk: legacy bootconsole [uart8250] enabled",
    "smp: Brought up 1 node, 4 CPUs", "Run /init as init process"};

static const char *kernel_text(const char *s) {
  if (*s++ != '[')
    return NULL;
  s += strspn(s, " ");
  size_t n = strspn(s, "0123456789");
  if (!n || s[n] != '.')
    return NULL;
  s += n + 1;
  if (strspn(s, "0123456789") != 6 || strncmp(s + 6, "] ", 2))
    return NULL;
  return s + 8;
}

static bool clock_fields(const char *s, const char *epoch) {
  size_t digits = strspn(s, "0123456789");
  if (!digits || strncmp(s + digits, " issued=", 8))
    return false;
  s += digits + 8;
  if (epoch)
    return !strcmp(s, epoch);
  return *s >= '1' && *s <= '9' && !s[strspn(s, "0123456789")];
}

static bool boot_id(const char *s) {
  if (strlen(s) != 36)
    return false;
  for (int i = 0; i < 36; ++i) {
    bool dash = i == 8 || i == 13 || i == 18 || i == 23;
    if (dash ? s[i] != '-' : !strchr("0123456789abcdef", s[i]))
      return false;
  }
  return true;
}

// Bind the reported Linux boot arguments to the requested test.
// Match the entire line so a second override cannot hide after nohz=off.
static bool command_matches(const char *text, bool periodic,
                            const char *epoch) {
  const char *prefix =
      "Kernel command line: console=ttyS0 rdinit=/init panic=-1 "
      "earlycon=uart8250,io,0x3f8,115200n8 loglevel=7 ";
  const char *suffix = "softlockup_all_cpu_backtrace=1 cm5_epoch=";
  if (strncmp(text, prefix, strlen(prefix)))
    return false;
  text += strlen(prefix);
  if (periodic) {
    if (strncmp(text, "nohz=off ", 9))
      return false;
    text += 9;
  }
  if (strncmp(text, suffix, strlen(suffix)))
    return false;
  text += strlen(suffix);
  return !strcmp(text, epoch);
}

struct dial {
  unsigned attempts, timeouts, ms, error;
  bool pending, success;
};

static bool number(const char **p, unsigned *out, char end) {
  const char *s = *p;
  unsigned n = 0;
  if (*s < '0' || *s > '9' || (*s == '0' && s[1] != end))
    return false;
  while (*s >= '0' && *s <= '9') {
    n = n * 10 + (*s++ - '0');
    if (n >= 90000) // All fields fit within the fixture's 90 s horizon.
      return false;
  }
  if (*s != end)
    return false;
  *out = n;
  *p = s + (end != 0);
  return true;
}

// Elapsed milliseconds are local to the worker. Never compare clocks
// between guests. Preserve a pending attempt when the guest stops.
static bool observe_dial(struct dial *d, const char *line) {
  const char *prefix = d->pending ? "CM5_LINKS_RESULT " : "CM5_LINKS_DIAL ";
  if (d->success || strncmp(line, prefix, strlen(prefix)))
    return false;
  line += strlen(prefix);
  unsigned seq, ms, error;
  if (!number(&line, &seq, ' ') || !number(&line, &ms, d->pending ? ' ' : 0) ||
      ms < d->ms)
    return false;
  if (d->pending) {
    if (seq != d->attempts || !number(&line, &error, 0) || error > 4095)
      return false;
    d->error = error;
    d->timeouts += error == ETIMEDOUT;
    d->success = error == 0;
  } else {
    if (seq != d->attempts + 1 || (d->attempts && ms - d->ms < 200))
      return false;
    d->attempts = seq;
  }
  d->pending = !d->pending;
  d->ms = ms;
  return true;
}

// Direct QEMU fixtures only. A bit identifies a zero-based worker slot,
// independent of Linux interface enumeration and TCP arrival order.
struct barrier {
  unsigned nics, subnets, accepted, released;
  bool started, connected, ack;
};

static bool observe_link(struct barrier *b, unsigned slot, const char *line) {
  bool server = slot == 6;
  if (!b->started) {
    if (!strcmp(line, server ? "CM5_LINKS_LISTENING" : "CM5_LINKS_CONNECT")) {
      if (b->subnets != (server ? 63u : 1u << slot))
        return false;
      b->started = true;
      return true;
    }
    char expected[40];
    for (unsigned i = 0; i < (server ? 6u : 1u); i++)
      for (unsigned j = 0; j < 6; j++) {
        if (!server && j != slot)
          continue;
        snprintf(expected, sizeof(expected), "CM5_LINK eth%u 10.90.%u.%u", i,
                 j + 1, server ? 1 : 2);
        if (strcmp(line, expected))
          continue;
        if ((b->nics & (1u << i)) || (b->subnets & (1u << j)))
          return false;
        b->nics |= 1u << i;
        b->subnets |= 1u << j;
        return true;
      }
    return false;
  }
  if (!server) {
    if (!b->connected && !strcmp(line, "CM5_LINKS_CONNECTED")) {
      b->connected = true;
      return true;
    }
    if (b->connected && !b->ack && !strcmp(line, "CM5_LINKS_ACK")) {
      b->ack = true;
      return true;
    }
    return false;
  }
  for (unsigned i = 0; i < 6; i++) {
    char expected[32];
    unsigned bit = 1u << i;
    if (b->accepted != 63) {
      snprintf(expected, sizeof(expected), "CM5_LINKS_ACCEPT %u", i);
      if (!(b->accepted & bit) && !strcmp(line, expected)) {
        b->accepted |= bit;
        return true;
      }
    } else {
      // The sender walks the array in slot order after all six accepts.
      snprintf(expected, sizeof(expected), "CM5_LINKS_RELEASE %u", i);
      if (b->released == bit - 1 && !strcmp(line, expected)) {
        b->released |= bit;
        return true;
      }
    }
  }
  return false;
}

struct launch {
  bool links;
  bool dial;
  bool split;
  bool kvm;
  const char *cut;
  const char *profile, *epoch;
  char ids[7][37];
};
static bool inspect(unsigned slot, struct launch *run) {
  const char *profile = run->profile;
  struct barrier barrier = {0};
  struct dial dial = {0};
  char path[16], boot[32], line[4096];
  snprintf(boot, sizeof(boot), "CM5_BOOT %u ", slot);
  bool x86 = slot == 6 || slot % 2;
  const char *arch = x86 ? "CM5_ARCH x86_64" : "CM5_ARCH aarch64";
  unsigned stage[STAGES] = {0}, row = 0, panic = 0, link_failure = 0;
  unsigned stall = 0;
  unsigned command = 0;
  unsigned hypervisor = 0, platform = 0;
  static const char detection[] = "Hypervisor detected:";
  static const char boot_mode[] = "Booting paravirtualized kernel on ";
  bool invalid = false;
  bool split = x86 && run->split, opened = true, cut = false;
  unsigned drained = 0, poweroff = 0, exited = 0;
  char args[64], receipt[80] = {0};
  if (split && snprintf(args, sizeof(args), "%s cm5_slot=%u", run->epoch,
                        slot) >= (int)sizeof(args))
    invalid = true;
  for (int kernel = split; kernel >= 0; --kernel) {
    row = 0;
    snprintf(path, sizeof(path), "%u.%s", slot, kernel ? "kernel" : "log");
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    struct stat st;
    FILE *f = NULL;
    if (fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) &&
        st.st_size <= 4 * 1024 * 1024)
      f = fdopen(fd, "r");
    opened &= f != NULL;
    if (!f && fd >= 0)
      close(fd);
    // Retain complete lines preceding a truncated or malformed record.
    long bytes = 0;
    while (f && fgets(line, sizeof(line), f)) {
      long end = ftell(f);
      size_t len = strlen(line);
      if (!len || line[len - 1] != '\n' || end - bytes != (long)len ||
          end > st.st_size) {
        invalid = true;
        break;
      }
      bytes = end;
      ++row;
      line[--len] = 0;
      if (len && line[len - 1] == '\r')
        line[--len] = 0;
      const char *text = kernel_text(line);
      int step = -1;
      if (split) {
        invalid |= strstr(line, "Kernel panic") ||
                   strstr(line, "BUG: soft lockup") || strstr(line, "Oops:");
        if (kernel) {
          invalid |= !strncmp(line, "CM5_", 4);
          if (text && !strncmp(text, "CM5_DRAINED", 11)) {
            invalid |=
                drained || !stage[INIT] || strlen(text) >= sizeof(receipt);
            if (strlen(text) < sizeof(receipt))
              strcpy(receipt, text);
            drained = row;
          }
          if (text && !strcmp(text, "reboot: Power down")) {
            invalid |= !drained || poweroff;
            poweroff = row;
          }
        } else {
          invalid |= text != NULL || exited || cut;
          if (!strncmp(line, "CM5_CRASH", 9)) {
            invalid |= !run->cut || strcmp(line, run->cut) || slot != 6 ||
                       !stage[READY];
            cut = true;
          }
          if (!strncmp(line, "CM5_EXIT", 8)) {
            invalid |= !stage[READY] || strcmp(line, "CM5_EXIT 0");
            exited = row;
          }
        }
      }
      if (text) {
        if (split && !strncmp(text, detection, sizeof(detection) - 1)) {
          invalid |= !run->kvm || hypervisor ||
                     strcmp(text, "Hypervisor detected: KVM");
          hypervisor = row;
        }
        if (split && !strncmp(text, boot_mode, sizeof(boot_mode) - 1)) {
          invalid |= platform || strcmp(text + sizeof(boot_mode) - 1,
                                        run->kvm ? "KVM" : "bare hardware");
          platform = row;
        }
        if (profile && x86 && !strncmp(text, "Kernel command line:", 20)) {
          invalid |= command != 0 ||
                     !command_matches(text, !strcmp(profile, "periodic"),
                                      split ? args : run->epoch);
          command = row;
        }
        if (profile && x86 &&
            !strncmp(text, "Unknown kernel command line parameters", 38) &&
            strstr(text, "nohz"))
          invalid = true;
        if (strstr(text, "Kernel panic"))
          panic = row;
        if (!stall && !strncmp(text, "rcu:", 4) &&
            (strstr(text, "detected stall") ||
             strstr(text, "kthread starved") ||
             strstr(text, "kthread timer wakeup")))
          stall = row;
        for (int i = KERNEL; x86 && i <= INIT; ++i)
          if (i == KERNEL ? !strncmp(text, markers[i], strlen(markers[i]))
                          : !strcmp(text, markers[i]))
            step = i;
      } else if (!strncmp(line, "CM5_CLOCK ", 10)) {
        invalid |= strncmp(line, "CM5_CLOCK rtc=", 14) ||
                   !clock_fields(line + 14, run->epoch);
        step = CLOCK;
      } else if (!strncmp(line, "CM5_ARCH ", 9)) {
        invalid |= strcmp(line, arch) != 0;
        step = ARCH;
      } else if (!strncmp(line, "CM5_BOOT ", 9)) {
        invalid |=
            strncmp(line, boot, strlen(boot)) || !boot_id(line + strlen(boot));
        if (profile && !invalid) {
          const char *uuid = line + strlen(boot);
          for (unsigned i = 0; i < slot; i++)
            invalid |= !strcmp(run->ids[i], uuid);
          memcpy(run->ids[slot], uuid, 37);
        }
        step = BOOT;
      } else if (!strcmp(line, "CM5_LINKS_READY")) {
        if (run->links)
          invalid |= slot == 6 ? barrier.released != 63 : !barrier.ack;
        step = READY;
      } else if (!strncmp(line, "CM5_LINKS_FAILED ", 17)) {
        link_failure = row;
      } else if (run->links && !strcmp(line, "CM5_LINKS_REFUSED")) {
        link_failure = row;
      } else if (run->links && !strncmp(line, "CM5_LINK", 8)) {
        invalid |= !stage[BOOT] || stage[READY] || link_failure ||
                   (run->dial && slot != 6 && barrier.started && !dial.success
                        ? !observe_dial(&dial, line)
                        : !observe_link(&barrier, slot, line));
      }
      if (step >= 0) {
        if (stage[step])
          invalid = true;
        else
          stage[step] = row;
      }
    }
    if (f) {
      invalid |= ferror(f) || bytes != st.st_size;
      invalid |= fclose(f) != 0;
    }
  }
  if (split) {
    char expected[80];
    snprintf(expected, sizeof(expected), "CM5_DRAINED %u %s", slot,
             run->ids[slot]);
    if (run->cut && slot == 6)
      invalid |= exited || poweroff || drained || !cut;
    else
      invalid |= !exited || !poweroff || strcmp(receipt, expected);
  }
  bool ordered = true;
  unsigned previous = 0;
  for (int i = x86 ? KERNEL : CLOCK; i < STAGES; ++i) {
    if (split && i == CLOCK)
      previous = 0;
    ordered &= stage[i] > previous;
    previous = stage[i];
  }
  if (profile && x86)
    ordered &= stage[UART] < command && command < stage[SMP];
  if (split) {
    ordered &= stage[UART] < platform && platform < command;
    if (run->kvm)
      ordered &= stage[UART] < hypervisor && hypervisor < platform;
  }
  bool ok = opened && !invalid && ordered && !stall && !panic && !link_failure;
  printf("{\"slot\":%u,\"source\":\"%s\",\"panic\":%u,\"link_failure\":%u",
         slot,
         !opened   ? "unavailable"
         : invalid ? "invalid"
                   : "read",
         panic, link_failure);
  if (split)
    printf(",\"drained\":%u,\"poweroff\":%u,\"exit\":%u", drained, poweroff,
           exited);
  if (split && run->kvm)
    printf(",\"kvm_detected\":%u,\"kvm_boot\":%u", hypervisor, platform);
  printf(",\"rcu_stall\":%u", stall);
  if (profile)
    printf(",\"requested_ticks\":\"%s\",\"command\":%u",
           x86 ? profile : "unchanged", command);
  if (run->links)
    printf(",\"subnets\":%u,\"started\":%u,\"connected\":%u,\"ack\":%u,"
           "\"accepted\":%u,\"released\":%u",
           barrier.subnets, (unsigned)barrier.started,
           (unsigned)barrier.connected, (unsigned)barrier.ack, barrier.accepted,
           barrier.released);
  if (run->dial && slot != 6)
    printf(",\"attempts\":%u,\"timeouts\":%u,\"elapsed_ms\":%u,"
           "\"last_errno\":%u,\"pending\":%u",
           dial.attempts, dial.timeouts, dial.ms, dial.error,
           (unsigned)dial.pending);
  for (int i = 0; i < STAGES; ++i)
    printf(",\"%s\":%u", names[i], stage[i]);
  printf(",\"startup\":%s}\n", ok ? "true" : "false");
  return ok;
}

int main(int argc, char **argv) {
  // No arguments replay the original cm5-early records.
  struct launch run = {0};
  if (argc != 1) {
    if ((argc != 3 &&
         (argc != 4 || (strcmp(argv[3], "links") && strcmp(argv[3], "dial") &&
                        strcmp(argv[3], "split") && strcmp(argv[3], "kvm") &&
                        strcmp(argv[3], "kvm-cut") &&
                        strcmp(argv[3], "kvm-field-cut")))) ||
        (strcmp(argv[1], "stock") && strcmp(argv[1], "periodic")) ||
        *argv[2] < '1' || *argv[2] > '9' ||
        argv[2][strspn(argv[2], "0123456789")])
      return 2;
    run.links = argc == 4;
    if (run.links && !strcmp(argv[3], "kvm-cut"))
      run.cut = "CM5_CRASH saved 5/3";
    if (run.links && !strcmp(argv[3], "kvm-field-cut"))
      run.cut = "CM5_CRASH saved 2/3";
    run.kvm = run.cut || (run.links && !strcmp(argv[3], "kvm"));
    if (run.kvm && strcmp(argv[1], "stock"))
      return 2;
    run.split = run.kvm || (run.links && !strcmp(argv[3], "split"));
    run.dial = run.split || (run.links && !strcmp(argv[3], "dial"));
    run.profile = argv[1];
    run.epoch = argv[2];
  }
  bool ok = true;
  for (unsigned i = 0; i < 7; ++i)
    ok &= inspect(i, &run);
  return fflush(stdout) || ferror(stdout) || !ok;
}
