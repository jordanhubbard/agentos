// SPDX-License-Identifier: BSD-2-Clause
// Disposable Linux PID 1. Only two private QEMU guest forwards exist.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void halt(int rc) {
  if (getpid() == 1) {
    printf("CM5_EXIT %d\n", rc);
    reboot(RB_POWER_OFF);
  }
  _exit(99);
}
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      perror(#x);                                                              \
      halt(99);                                                                \
    }                                                                          \
  } while (0)

static void interface(int fd, const char *name, const char *ip) {
  struct ifreq nic = {0};
  strcpy(nic.ifr_name, name);
  struct sockaddr_in addr = {.sin_family = AF_INET};
  CHECK(inet_pton(AF_INET, ip, &addr.sin_addr) == 1);
  memcpy(&nic.ifr_addr, &addr, sizeof(addr));
  CHECK(!ioctl(fd, SIOCSIFADDR, &nic));
  addr.sin_addr.s_addr = htonl(0xffffff00);
  memcpy(&nic.ifr_netmask, &addr, sizeof(addr));
  CHECK(!ioctl(fd, SIOCSIFNETMASK, &nic));
  nic.ifr_flags = IFF_UP;
  CHECK(!ioctl(fd, SIOCSIFFLAGS, &nic));
}

static void pump(int from, int to) {
  char buf[8192];
  ssize_t n;
  while ((n = read(from, buf, sizeof(buf))) > 0) {
    for (ssize_t pos = 0; pos < n;) {
      ssize_t sent = write(to, buf + pos, n - pos);
      if (sent <= 0)
        _exit(1);
      pos += sent;
    }
  }
  shutdown(to, SHUT_WR);
  _exit(0);
}

int main(void) {
  if (getpid() != 1)
    return 1;
  setvbuf(stdout, NULL, _IOLBF, 0);
  CHECK(!mount("proc", "/proc", "proc", 0, NULL));
  CHECK(!mount("devtmpfs", "/dev", "devtmpfs", 0, NULL));
  const char *shader = "-";
#ifdef CM5_ARM_VULKAN
  CHECK(!mount("sysfs", "/sys", "sysfs", 0, NULL));
  shader = "/mandelbrot.spv";
  CHECK(!setenv("VK_DRIVER_FILES", "/lvp_icd.json", 1) &&
        !setenv("LP_NUM_THREADS", "1", 1) &&
        !setenv("GALLIVM_PERF", "nopt", 1) &&
        !setenv("MESA_SHADER_CACHE_DISABLE", "true", 1));
#endif
  char id[37] = {0};
  FILE *f = fopen("/proc/sys/kernel/random/boot_id", "r");
  CHECK(f && fread(id, 1, 36, f) == 36 && !fclose(f));
  printf("CM5_BOOT %s\n", id);
  struct utsname kernel;
  CHECK(!uname(&kernel));
  printf("CM5_ARCH %s\n", kernel.machine);
  char slot[2] = {0};
  f = fopen("/slot", "r");
  CHECK(f && fread(slot, 1, 1, f) == 1 && slot[0] >= '0' && slot[0] <= '5' &&
        !fclose(f));
#ifdef __aarch64__
  // QEMU virt can start at the Unix epoch. Seed from the trusted lab host.
  struct timespec issued = {0};
  f = fopen("/epoch", "r");
  CHECK(f && fscanf(f, "%ld", &issued.tv_sec) == 1 && !fclose(f));
  CHECK(!clock_settime(CLOCK_REALTIME, &issued));
#endif
  int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
  CHECK(fd >= 0);
  interface(fd, "lo", "127.0.0.1");
  interface(fd, "eth0", "10.0.2.15");
  // Keep the etcd voter certificate's original loopback address. Forward
  // opaque TLS bytes only. Neither relay holds an issuer credential.
  struct sockaddr_in a = {.sin_family = AF_INET,
                          .sin_port = htons(2379),
                          .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
  CHECK(!bind(fd, (struct sockaddr *)&a, sizeof(a)) && !listen(fd, 1));
  pid_t relay = fork();
  CHECK(relay >= 0);
  if (!relay) {
    int local = accept(fd, NULL, NULL),
        remote = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(local >= 0 && remote >= 0 &&
          inet_pton(AF_INET, "10.0.2.100", &a.sin_addr) == 1);
    CHECK(!connect(remote, (struct sockaddr *)&a, sizeof(a)));
    pid_t reverse = fork();
    CHECK(reverse >= 0);
    if (!reverse)
      pump(remote, local);
    pump(local, remote);
  }
  close(fd);
  pid_t worker = fork();
  CHECK(worker >= 0);
  if (!worker) {
#ifdef CM5_FLEET_CONFIRM
    CHECK(!setenv("CM5_FINISH_ACK", "1", 1));
#endif
#ifdef CM5_DAMAGE
    if (slot[0] == '2')
      CHECK(!setenv("CM5_SUPERVISOR_FAULT", "wrong-field", 1));
#endif
#ifdef CM5_BOARD_LOSS
    if (slot[0] == '2')
      CHECK(!setenv("CM5_SUPERVISOR_FAULT",
                    shader[0] == '/' ? "pause-compute" : "pause", 1));
#endif
    CHECK(!setenv("CM5_CRL", "/current.der", 1) &&
          !setenv("CM5_CRL_STATE", "/state", 1) &&
          !setenv("CM5_CRL_SYNC", "1", 1) &&
          !setenv("CM5_WORKER_PERMIT_DIR", "/permit", 1));
    execl("/pool", "pool", "worker", "10.0.2.100", "5306", "/keys", "software",
          shader, slot, (char *)NULL);
    halt(99);
  }
  int status;
  CHECK(waitpid(worker, &status, WUNTRACED) == worker);
#ifdef CM5_BOARD_LOSS
  if (slot[0] == '2' && WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP) {
    puts("CM5_WAIT_BOARD_LOSS");
    for (;;)
      pause();
  }
#endif
  CHECK(WIFEXITED(status));
  halt(WEXITSTATUS(status));
}
