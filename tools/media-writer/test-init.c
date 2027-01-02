// SPDX-License-Identifier: BSD-2-Clause
// Disposable QEMU initrd. The test host supplies the console input.
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/sendfile.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

// Wait until the writer holds the target, after its initial trusted digest.
// The host withholds confirmation until the first body byte has changed.
static int change_raw(pid_t pid) {
  if (mount("proc", "/proc", "proc", 0, NULL))
    return -1;
  for (int attempt = 0; attempt < 2000; ++attempt) {
    for (int i = 3; i < 32; ++i) {
      char path[80], link[64] = {0};
      snprintf(path, sizeof path, "/proc/%d/fd/%d", pid, i);
      if (readlink(path, link, sizeof link - 1) != 8 || strcmp(link, "/dev/sda"))
        continue;
      unsigned char byte;
      int fd = open("/raw", O_RDWR);
      if (fd < 0 || pread(fd, &byte, 1, 4096) != 1)
        return -1;
      byte ^= 0xff;
      if (pwrite(fd, &byte, 1, 4096) != 1 || close(fd))
        return -1;
      printf("Changed raw byte 4096 to %02x after target open\n", byte);
      fflush(stdout);
      return 0;
    }
    usleep(5000);
  }
  return -1;
}

// The setup ESP ends at 127 MiB. A newc entry cannot hold a 4 GiB
// image. Restore the zero gap before the 33-sector backup GPT on tmpfs
// so reads of holes do not consume the entire guest RAM. The real writer
// checks every byte against the independent full-image digest before open.
static int fitted_source(const char *value) {
  char *end;
  long long bytes = strtoll(value, &end, 10);
  const int prefix = 127 << 20, tail = 33 * 512;
  if (*end || bytes < (128LL << 20) || bytes > (128LL << 30) ||
      bytes % 512 || mount("tmpfs", "/stage", "tmpfs", 0, "size=160M"))
    return -1;
  int in = open("/raw", O_RDONLY);
  int out = open("/stage/image", O_WRONLY | O_CREAT | O_EXCL, 0600);
  if (in < 0 || out < 0 || sendfile(out, in, NULL, prefix) != prefix ||
      lseek(out, bytes - tail, SEEK_SET) != bytes - tail ||
      sendfile(out, in, NULL, tail) != tail || close(in) || close(out))
    return -1;
  return 0;
}

// This isolated QEMU fixture uses three different capacities so host USB
// enumeration order is immaterial. Operators must explicitly assign roles.
static void verify_preparation(void) {
  const char *paths[] = {"/dev/sda", "/dev/sdb", "/dev/sdc"};
  const char *sizes[] = {getenv("PC_SIZE"), getenv("PI_SIZE"), getenv("SETUP_SIZE")};
  const char *roles[3] = {0};
  for (int i = 0; i < 3; ++i) {
    char attr[64], bytes[32];
    snprintf(attr, sizeof attr, "/sys/block/%s/size", paths[i] + 5);
    FILE *f = fopen(attr, "r");
    unsigned long long sectors;
    if (!f || fscanf(f, "%llu", &sectors) != 1 || fclose(f))
      _exit(125);
    snprintf(bytes, sizeof bytes, "%llu", sectors * 512);
    for (int j = 0; j < 3; ++j)
      if (sizes[j] && !strcmp(sizes[j], bytes))
        roles[j] = paths[i];
  }
  if (!roles[0] || !roles[1] || !roles[2])
    _exit(126);
  execl("/agentos-media-plan", "agentos-media-plan", "--verify",
        roles[0], roles[1], roles[2], getenv("PC_PIN"), getenv("PI_PIN"),
        getenv("SETUP_PIN"), NULL);
  _exit(127);
}

int main(void) {
  if (getpid() != 1)
    return 1;
  if (mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) ||
      mount("sysfs", "/sys", "sysfs", 0, NULL) ||
      syscall(SYS_finit_module, open("/usb.ko", O_RDONLY), "", 0)) {
    perror("setup");
    reboot(RB_POWER_OFF);
    return 1;
  }
  if (getenv("MEDIA_PLAN")) {
    if (mount("proc", "/proc", "proc", 0, NULL)) {
      perror("proc");
      reboot(RB_POWER_OFF);
      return 1;
    }
    for (int i = 0; i < 100 && access("/dev/sdc", F_OK); ++i)
      usleep(100000);
    pid_t child = fork();
    if (!child) {
      if (getenv("MEDIA_VERIFY"))
        verify_preparation();
      execl("/agentos-media-plan", "agentos-media-plan", "/dev/sdc",
            "/dev/sda", "/dev/sdb", NULL);
      _exit(127);
    }
    int result;
    if (child > 0 && waitpid(child, &result, 0) == child && WIFEXITED(result))
      printf("plan-exit=%d\n", WEXITSTATUS(result));
    fflush(NULL);
    reboot(RB_POWER_OFF);
    return 1;
  }
  for (int i = 0; i < 100 && access("/dev/sda", F_OK); ++i)
    usleep(100000);
  char sha[65] = {0};
  if (read(open("/sha", O_RDONLY), sha, 64) != 64)
    return 1;
  int status;
  const char *review = getenv("REVIEW");
  int capture = -1;
  if (review) {
    capture = !strcmp(review, "hidden")
                  ? open("/review", O_CREAT | O_RDWR | O_EXCL, 0600)
                  : open("/dev/tty1", O_WRONLY | O_NOCTTY);
    if (capture < 0) {
      perror("review output");
      reboot(RB_POWER_OFF);
      return 1;
    }
  }
  pid_t pid = fork();
  if (pid == 0) {
    if (getenv("CHECK_BYTES")) {
      char seq[32] = {0};
      int fd = open("/sys/block/sda/diskseq", O_RDONLY);
      if (fd < 0 || read(fd, seq, sizeof seq - 1) <= 0)
        _exit(125);
      close(fd);
      seq[strcspn(seq, "\n")] = 0;
      if (getenv("INSPECT_FIRST")) {
        int rc;
        pid_t child = fork();
        if (!child) {
          execl("/check", "check", "--inspect", "/dev/sda", seq,
                getenv("CHECK_BYTES"), NULL);
          _exit(127);
        }
        if (child < 0 || waitpid(child, &rc, 0) != child ||
            !WIFEXITED(rc) || WEXITSTATUS(rc) != 2)
          _exit(124);
      }
      execl("/check", "check", "/dev/sda", "AOS-SCRATCH",
            getenv("STALE") ? "0" : seq, getenv("CHECK_BYTES"), sha, NULL);
      _exit(127);
    }
    if (capture >= 0 && dup2(capture, STDOUT_FILENO) < 0)
      _exit(126);
    const char *size = getenv("FITTED_BYTES");
    if (size && fitted_source(size))
      _exit(123);
    execl("/write", "write", size ? "/stage/image" : "/raw", sha, "/dev/sda", NULL);
    _exit(127);
  }
  if (pid > 0 && getenv("CHANGE_RAW") && change_raw(pid)) {
    fprintf(stderr, "Raw mutation failed\n");
    reboot(RB_POWER_OFF);
    return 1;
  }
  // Expose a hidden prompt only to the disposable test driver. A vulnerable
  // writer will receive the exact answer even though the review is invisible.
  if (pid > 0 && review && !strcmp(review, "hidden")) {
    for (;;) {
      char buf[1024] = {0};
      if (pread(capture, buf, sizeof buf - 1, 0) > 0 &&
          strstr(buf, "Enter cancels. Type WRITE AOS-SCRATCH")) {
        puts("Hidden prompt: Enter cancels. Type WRITE AOS-SCRATCH");
        fflush(stdout);
        break;
      }
      siginfo_t info = {0};
      if (waitid(P_PID, pid, &info, WEXITED | WNOHANG | WNOWAIT) || info.si_pid)
        break;
      usleep(10000);
    }
  }
  if (pid > 0 && waitpid(pid, &status, 0) == pid && WIFEXITED(status))
    printf("writer-exit=%d\n", WEXITSTATUS(status));
  fflush(NULL);
  reboot(RB_POWER_OFF);
  return 1;
}
