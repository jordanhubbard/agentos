// SPDX-License-Identifier: BSD-2-Clause
// Direct mixed Linux QEMU only. Console observations are not identities.
// Report every slot even when the first one lacks evidence.
#define _GNU_SOURCE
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

static bool clock_fields(const char *s) {
  size_t digits = strspn(s, "0123456789");
  if (!digits || strncmp(s + digits, " issued=", 8))
    return false;
  s += digits + 8;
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

static bool inspect(unsigned slot) {
  char path[16], boot[32], line[4096];
  snprintf(path, sizeof(path), "%u.log", slot);
  snprintf(boot, sizeof(boot), "CM5_BOOT %u ", slot);
  bool x86 = slot == 6 || slot % 2;
  const char *arch = x86 ? "CM5_ARCH x86_64" : "CM5_ARCH aarch64";
  unsigned stage[STAGES] = {0}, row = 0, panic = 0, link_failure = 0;
  unsigned stall = 0;
  bool invalid = false;
  int fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
  struct stat st;
  FILE *f = NULL;
  if (fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) &&
      st.st_size <= 4 * 1024 * 1024)
    f = fdopen(fd, "r");
  bool opened = f != NULL;
  if (!opened && fd >= 0)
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
    if (text) {
      if (strstr(text, "Kernel panic"))
        panic = row;
      if (!stall && !strncmp(text, "rcu:", 4) &&
          (strstr(text, "detected stall") || strstr(text, "kthread starved") ||
           strstr(text, "kthread timer wakeup")))
        stall = row;
      for (int i = KERNEL; x86 && i <= INIT; ++i)
        if (i == KERNEL ? !strncmp(text, markers[i], strlen(markers[i]))
                        : !strcmp(text, markers[i]))
          step = i;
    } else if (!strncmp(line, "CM5_CLOCK ", 10)) {
      invalid |=
          strncmp(line, "CM5_CLOCK rtc=", 14) || !clock_fields(line + 14);
      step = CLOCK;
    } else if (!strncmp(line, "CM5_ARCH ", 9)) {
      invalid |= strcmp(line, arch) != 0;
      step = ARCH;
    } else if (!strncmp(line, "CM5_BOOT ", 9)) {
      invalid |=
          strncmp(line, boot, strlen(boot)) || !boot_id(line + strlen(boot));
      step = BOOT;
    } else if (!strcmp(line, "CM5_LINKS_READY")) {
      step = READY;
    } else if (!strncmp(line, "CM5_LINKS_FAILED ", 17)) {
      link_failure = row;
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
  bool ordered = true;
  unsigned previous = 0;
  for (int i = x86 ? KERNEL : CLOCK; i < STAGES; ++i) {
    ordered &= stage[i] > previous;
    previous = stage[i];
  }
  bool ok = opened && !invalid && ordered && !stall && !panic && !link_failure;
  printf("{\"slot\":%u,\"source\":\"%s\",\"panic\":%u,\"link_failure\":%u",
         slot,
         !opened   ? "unavailable"
         : invalid ? "invalid"
                   : "read",
         panic, link_failure);
  printf(",\"rcu_stall\":%u", stall);
  for (int i = 0; i < STAGES; ++i)
    printf(",\"%s\":%u", names[i], stage[i]);
  printf(",\"startup\":%s}\n", ok ? "true" : "false");
  return ok;
}

int main(void) {
  bool ok = true;
  for (unsigned i = 0; i < 7; ++i)
    ok &= inspect(i);
  return fflush(stdout) || ferror(stdout) || !ok;
}
