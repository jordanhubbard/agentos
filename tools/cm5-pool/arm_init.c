// SPDX-License-Identifier: BSD-2-Clause
// PID 1 for the disposable QEMU Linux test fixture only.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <net/if.h>
#include <netinet/tcp.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>
#if defined(CM5_SPLIT_UART) && defined(__x86_64__)
#define FIXTURE_UART
static char receipt[80];
#endif
static void halt(int rc) {
  if (getpid() != 1)
    _exit(rc);
  printf("CM5_EXIT %d\n", rc);
#if defined(CM5_MIXED) && !defined(CM5_SEL4)
  // A console write can return with the newline still queued. Keep the
  // following kernel shutdown messages from overtaking our exit record.
  if (!rc && tcdrain(STDOUT_FILENO)) {
    perror("drain exit record");
    puts("CM5_EXIT 99"); // A second exit record fails the host check.
#ifdef FIXTURE_UART
  } else if (!rc) {
    int fd = open("/dev/kmsg", O_WRONLY | O_CLOEXEC);
    if (fd < 0 || write(fd, receipt, strlen(receipt)) != (ssize_t)strlen(receipt))
      puts("CM5_EXIT 99");
    if (fd >= 0)
      close(fd);
#endif
  }
#endif
  reboot(RB_POWER_OFF);
  _exit(1);
}
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      perror(#x);                                                              \
      halt(99);                                                                \
    }                                                                          \
  } while (0)
static void configure(int fd, unsigned i, int server, char *remote,
                      unsigned role) {
  struct ifreq nic = {0};
  snprintf(nic.ifr_name, IFNAMSIZ, "eth%u", i);
  for (unsigned retry = 0; retry < 300 && ioctl(fd, SIOCGIFHWADDR, &nic);
       retry++)
    usleep(10000);
  CHECK(!ioctl(fd, SIOCGIFHWADDR, &nic));
  unsigned subnet = (unsigned char)nic.ifr_hwaddr.sa_data[5];
#ifdef CM5_SIX
  // Each private agentOS link presents the same virtual MAC. Use the
  // provisioned role for the worker subnet, never for TLS authorization.
  if (!server)
    subnet = role + 1;
  CHECK(server || (unsigned char)nic.ifr_hwaddr.sa_data[5] == 3);
#else
  CHECK(server || subnet == role + 1);
#endif
  CHECK(subnet >= 1 && subnet <= 6);
  char local[32];
  snprintf(local, sizeof(local), "10.90.%u.%u", subnet, server ? 1 : 2);
  if (!server)
    snprintf(remote, 32, "10.90.%u.1", subnet);
  struct sockaddr_in addr = {.sin_family = AF_INET};
  CHECK(inet_pton(AF_INET, local, &addr.sin_addr) == 1);
  memcpy(&nic.ifr_addr, &addr, sizeof(addr));
  CHECK(!ioctl(fd, SIOCSIFADDR, &nic));
  addr.sin_addr.s_addr = htonl(0xffffff00);
  memcpy(&nic.ifr_netmask, &addr, sizeof(addr));
  CHECK(!ioctl(fd, SIOCSIFNETMASK, &nic));
  nic.ifr_flags = IFF_UP;
  CHECK(!ioctl(fd, SIOCSIFFLAGS, &nic));
  printf("CM5_LINK %s %s\n", nic.ifr_name, local);
}
#if defined(CM5_SIX) || (defined(CM5_MIXED) && !defined(CM5_SEL4))
#define CM5_LINK_BARRIER
#ifndef CM5_SIX
static unsigned long long link_ms(void) {
  struct timespec now;
  CHECK(!clock_gettime(CLOCK_MONOTONIC, &now));
  return (unsigned long long)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}
#endif
// Test-only rendezvous. The coordinator starts its admission clock only
// after all six isolated links carry traffic. No work or credentials
// cross this port. The pool still authenticates every participant.
static void rendezvous(int server, const char *address) {
  struct sockaddr_in addr = {.sin_family = AF_INET, .sin_port = htons(5307)};
  CHECK(inet_pton(AF_INET, address, &addr.sin_addr) == 1);
  alarm(90);
  if (server) {
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(listener >= 0);
    CHECK(!bind(listener, (struct sockaddr *)&addr, sizeof(addr)));
    CHECK(!listen(listener, 6));
#ifndef CM5_SIX
    puts("CM5_LINKS_LISTENING");
#endif
    int peers[6] = {0};
    for (int i = 0; i < 6; ++i) {
      socklen_t len = sizeof(addr);
      int fd = accept(listener, (struct sockaddr *)&addr, &len);
      CHECK(fd > 0 && len == sizeof(addr));
      unsigned ip = ntohl(addr.sin_addr.s_addr);
      unsigned link = (ip >> 8) & 255;
      CHECK((ip & 0xffff00ffu) == 0x0a5a0002u && link >= 1 && link <= 6);
      CHECK(!peers[link - 1]);
      peers[link - 1] = fd;
#ifndef CM5_SIX
      printf("CM5_LINKS_ACCEPT %u\n", link - 1);
#endif
    }
    close(listener);
    for (int i = 0; i < 6; ++i) {
      CHECK(write(peers[i], "R", 1) == 1);
#ifndef CM5_SIX
      printf("CM5_LINKS_RELEASE %d\n", i);
#endif
      close(peers[i]);
    }
  } else {
    int fd;
#ifndef CM5_SIX
    puts("CM5_LINKS_CONNECT");
    unsigned attempt = 0;
    unsigned long long origin = link_ms();
#endif
    for (;;) {
      fd = socket(AF_INET, SOCK_STREAM, 0);
      CHECK(fd >= 0);
#ifndef CM5_SIX
      // Limit SYN retransmission on this test-only rendezvous socket.
      // Retry only after the kernel reports failure. Abandoning a live
      // handshake on a poll timeout could duplicate a peer at accept.
      int retries = 1;
      CHECK(!setsockopt(fd, IPPROTO_TCP, TCP_SYNCNT, &retries, sizeof(retries)));
      printf("CM5_LINKS_DIAL %u %llu\n", ++attempt, link_ms() - origin);
#endif
      int rc = connect(fd, (struct sockaddr *)&addr, sizeof(addr));
#ifndef CM5_SIX
      int error = rc ? errno : 0;
      printf("CM5_LINKS_RESULT %u %llu %d\n", attempt, link_ms() - origin,
             error);
#endif
      if (!rc)
        break;
      close(fd);
      usleep(200000);
    }
#ifndef CM5_SIX
    puts("CM5_LINKS_CONNECTED");
#endif
    char ready;
    ssize_t n = read(fd, &ready, 1);
    CHECK(n >= 0);
    if (n != 1 || ready != 'R') {
      puts("CM5_LINKS_REFUSED");
      halt(99);
    }
#ifndef CM5_SIX
    puts("CM5_LINKS_ACK");
#endif
    close(fd);
  }
  alarm(0);
}
#endif

static const char *pool_port = "5306";

static pid_t launch(const char *exe, const char *address, const char *slot,
                    const char *shader) {
  pid_t p = fork();
  CHECK(p >= 0);
  if (!p) {
#ifdef CM5_ARM_CAPACITY
    const char *mode = "v3dv"; // CPU-only hardware policy, no shader.
#else
    const char *mode = "software";
#endif
    execl(exe, "pool", slot ? "worker" : "coordinator", address, pool_port,
          "/keys", mode, shader, slot, (char *)NULL);
    perror("exec");
    _exit(98);
  }
  return p;
}

#ifdef CM5_REJOIN
static void stopped(pid_t p) {
  int status;
  CHECK(waitpid(p, &status, WUNTRACED) == p && WIFSTOPPED(status) &&
        WSTOPSIG(status) == SIGSTOP);
}

static void exited(pid_t p, int code) {
  int status;
  CHECK(waitpid(p, &status, WUNTRACED) == p && WIFEXITED(status) &&
        WEXITSTATUS(status) == code);
}
#endif

static int execute(const char *exe, const char *address, const char *slot,
                   const char *shader) {
  pid_t p = launch(exe, address, slot, shader);
#ifdef CM5_REJOIN
  if (slot && slot[0] == '1') {
    // Keep the old process and its retired TLS stream until the new
    // process has received the first assignment on a fresh connection.
    stopped(p);
    CHECK(!unsetenv("CM5_SUPERVISOR_FAULT"));
    exited(launch("/wrong", address, slot, shader), 2);
    puts("CM5_REJOIN wrong-binary rejected");
    pid_t replacement = launch(exe, address, slot, shader);
    CHECK(p != replacement);
    stopped(replacement);
    printf("CM5_REJOIN overlap %d %d\n", p, replacement);
    CHECK(!kill(p, SIGCONT));
    exited(p, 0);
    puts("CM5_REJOIN retired");
    CHECK(!kill(replacement, SIGCONT));
    exited(replacement, 0);
    puts("CM5_REJOIN finished");
    return 0;
  }
#endif
  int status;
  CHECK(waitpid(p, &status, WUNTRACED) == p);
#ifdef CM5_BOARD_LOSS
  if (slot && slot[0] == '2' && WIFSTOPPED(status) &&
      WSTOPSIG(status) == SIGSTOP) {
    // Leave the entire guest running until the host removes the board.
    puts("CM5_WAIT_BOARD_LOSS");
    for (;;)
      pause();
  }
#elif defined(CM5_ARM_LOSS)
  if (slot && slot[0] == '1' && WIFSTOPPED(status) &&
      WSTOPSIG(status) == SIGSTOP) {
    puts("CM5_POWER_OFF partial");
    halt(0);
  }
#endif
  CHECK(WIFEXITED(status));
  return WEXITSTATUS(status);
}
#ifdef CM5_MIXED_RESUME
static void select_job(const char *address, const char *shader, char job[65]) {
  char original = job[0];
  job[0] = original == '0' ? '1' : '0';
  CHECK(!setenv("CM5_CHECKPOINT_JOB", job, 1));
  CHECK(execute("/pool", address, NULL, shader) == 2);
  puts("CM5_RESUME wrong job denied");
  job[0] = original;
  CHECK(!setenv("CM5_CHECKPOINT_JOB", job, 1));
}
#endif

int main(void) {
  if (getpid() != 1)
    return 1;
  setbuf(stdout, NULL);
  CHECK(!mount("proc", "/proc", "proc", 0, NULL));
  CHECK(!mount("devtmpfs", "/dev", "devtmpfs", 0, NULL));
#ifdef FIXTURE_UART
  int console = open("/dev/ttyS1", O_RDWR | O_NOCTTY);
  struct termios tty;
  CHECK(console >= 0 && !tcgetattr(console, &tty));
  cfmakeraw(&tty);
  tty.c_cflag |= CLOCAL | CREAD;
  CHECK(!cfsetispeed(&tty, B115200) && !cfsetospeed(&tty, B115200));
  CHECK(!tcsetattr(console, TCSANOW, &tty));
#else
  int console = open("/dev/console", O_RDWR);
  CHECK(console >= 0);
#endif
  for (int i = 0; i < 3; i++)
    CHECK(dup2(console, i) == i);
  if (console > 2)
    close(console);
  CHECK(!mount("sysfs", "/sys", "sysfs", 0, NULL));
  // The kernel may start at the Unix epoch. Use the host timestamp
  // after issuing all certificates. TLS validity checks remain enabled.
  const char *stamp = getenv("cm5_epoch");
#ifdef CM5_SEL4
  // Keep the measured guest DTB independent of the test certificate date.
  char epoch[32];
  if (!stamp) {
    FILE *ef = fopen("/epoch", "r");
    CHECK(ef && fgets(epoch, sizeof(epoch), ef));
    fclose(ef);
    stamp = epoch;
  }
#endif
  CHECK(stamp);
  struct timespec issued = {.tv_sec = atol(stamp)};
  CHECK(issued.tv_sec > 0);
  printf("CM5_CLOCK rtc=%ld issued=%ld\n", time(NULL), issued.tv_sec);
  CHECK(!clock_settime(CLOCK_REALTIME, &issued));
  FILE *f = fopen("/role", "r");
  char slot[2] = {0}, id[37] = {0};
  CHECK(f && fscanf(f, "%1[0-6]", slot) == 1);
  fclose(f);
  int server = slot[0] == '6';
  f = fopen("/proc/sys/kernel/random/boot_id", "r");
  CHECK(f && fscanf(f, "%36s", id) == 1);
  fclose(f);
#ifdef FIXTURE_UART
  CHECK(getenv("cm5_slot") && !strcmp(getenv("cm5_slot"), slot));
  snprintf(receipt, sizeof(receipt), "<5>CM5_DRAINED %s %s\n", slot, id);
#endif
  struct utsname machine;
  CHECK(!uname(&machine));
  printf("CM5_ARCH %s\n", machine.machine);
  printf("CM5_BOOT %s %s\n", slot, id);
#ifdef CM5_ARM_DISK
  if (!server) {
    // Only the disposable per-slot virtio disk supplies this directory.
    // A missing or swapped volume must never trigger fresh provisioning.
    char path[32];
    snprintf(path, sizeof(path), "/policy/worker-%c", slot[0]);
    CHECK(!mkdir("/policy", 0700));
    for (unsigned tries = 0; access("/dev/vda", F_OK) && tries < 100; ++tries)
      usleep(100000);
    CHECK(!mount("/dev/vda", "/policy", "ext4",
                 MS_NODEV | MS_NOSUID | MS_NOEXEC | MS_NOATIME, NULL));
    CHECK(!access(path, F_OK));
    CHECK(!setenv("CM5_CRL_STATE", path, 1));
    printf("CM5_DISK mounted %s\n", slot);
  }
#endif
  int fd = socket(AF_INET, SOCK_DGRAM, 0);
  CHECK(fd >= 0);
  char address[32] = "0.0.0.0";
  for (unsigned i = 0; i < (server ? 6u : 1u); i++)
    configure(fd, i, server, address, slot[0] - '0');
  close(fd);
#ifdef CM5_LINK_BARRIER
#ifdef CM5_SIX
  CHECK((stamp == epoch) == !server);
#endif
  // PID 1 ignores default-fatal signals. Run the alarm-bounded check
  // in a child and require its successful exit before launching the pool.
  pid_t link = fork();
  CHECK(link >= 0);
  if (!link) {
    rendezvous(server, address);
    _exit(0);
  }
  int status;
  CHECK(waitpid(link, &status, 0) == link);
  if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
    printf("CM5_LINKS_FAILED signal=%d exit=%d\n",
           WIFSIGNALED(status) ? WTERMSIG(status) : 0,
           WIFEXITED(status) ? WEXITSTATUS(status) : -1);
    halt(99);
  }
#ifdef CM5_ARM_CRL
  CHECK(!setenv("CM5_CRL", "/keys/current.der", 1));
#endif
#ifdef CM5_ARM_SYNC
  CHECK(!setenv("CM5_CRL_SYNC", "1", 1));
#endif
  puts("CM5_LINKS_READY");
#endif
#if defined(CM5_LINK_BARRIER) && !defined(CM5_SEL4)
  if (!server)
    sleep(2);
#elif defined(CM5_SEL4)
  // Let the emulated link settle before starting the timed TLS exchange.
  if (stamp == epoch) {
#ifndef CM5_SIX
    CHECK(!strcmp(slot, "2"));
#endif
    sleep(2);
  }
#endif
  const char *shader = "-";
#ifdef CM5_ARM_CAPACITY
  if (!server) {
    cpu_set_t original;
    CHECK(!sched_getaffinity(0, sizeof(original), &original));
    CHECK(CPU_COUNT(&original) == 4);
    cpu_set_t limited = original;
    CPU_CLR(3, &limited);
    CHECK(CPU_COUNT(&limited) == 3);
    CHECK(!sched_setaffinity(0, sizeof(limited), &limited));
    CHECK(execute("/pool", address, slot, shader) == 2);
    CHECK(!sched_setaffinity(0, sizeof(original), &original));
    puts("CM5_ATTEMPT restricted-cpu");
  }
#endif
#ifdef CM5_ARM_VULKAN
  shader = "/mandelbrot.spv";
  CHECK(!setenv("VK_DRIVER_FILES", "/lvp_icd.json", 1));
  CHECK(!setenv("LP_NUM_THREADS", "1", 1));
  // Software Vulkan in this disposable guest compiles each shader anew.
  CHECK(!setenv("GALLIVM_PERF", "nopt", 1));
  CHECK(!setenv("MESA_SHADER_CACHE_DISABLE", "true", 1));
  if (slot[0] == '0') {
    CHECK(execute("/pool", address, slot, "-") == 2);
    puts("CM5_ATTEMPT wrong-program");
  }
#endif
#ifdef CM5_MIXED
  if (server)
    CHECK(!setenv("CM5_WORKER_DIGESTS", "/pins", 1));
  if (slot[0] == '0') {
    CHECK(execute("/wrong", address, slot, shader) == 2);
    puts("CM5_ATTEMPT wrong-binary");
  }
#endif
  if (slot[0] == '0') {
    CHECK(execute("/pool", address, "5", shader) == 2);
    puts("CM5_ATTEMPT wrong-slot");
  }
#ifdef CM5_DAMAGE
  if (slot[0] == '2')
    CHECK(!setenv("CM5_SUPERVISOR_FAULT", "wrong-field", 1));
#elif defined(CM5_LATE_TILE)
  if (slot[0] == '2')
    CHECK(!setenv("CM5_SUPERVISOR_FAULT", "late-field", 1));
#elif defined(CM5_BOARD_LOSS) || defined(CM5_ARM_LOSS)
#ifdef CM5_BOARD_LOSS
  const char victim = '2';
#else
  const char victim = '1';
#endif
  if (slot[0] == victim) {
    const char *fault = !strcmp(shader, "-") ? "pause" : "pause-compute";
    CHECK(!setenv("CM5_SUPERVISOR_FAULT", fault, 1));
  }
#endif
#ifdef CM5_MIXED_RESUME
  if (server) {
#ifdef CM5_COLD
    CHECK(!mkdir("/volume", 0700));
    for (unsigned n = 0; n < 100 && access("/dev/vda", F_OK); n++)
      usleep(100000);
    CHECK(!mount("/dev/vda", "/volume", "ext4", MS_NODEV | MS_NOSUID | MS_NOEXEC, NULL));
    CHECK(!setenv("CM5_CHECKPOINT", "/volume/job", 1));
    char selector[65] = {0};
    FILE *input = fopen("/round", "r");
    CHECK(input && fscanf(input, "%64s", selector) == 1 && !fclose(input));
    if (strcmp(selector, "new")) {
      CHECK(strlen(selector) == 64 && strspn(selector, "0123456789abcdef") == 64);
      char pinned[65];
      memcpy(pinned, selector, sizeof(pinned));
      CHECK(!setenv("CM5_CHECKPOINT_JOB", pinned, 1));
      CHECK(execute("/pool", address, NULL, shader) == 2);
      puts("CM5_COLD default scope denied");
      CHECK(!setenv("CM5_CHECKPOINT_SCOPE", "job", 1));
      select_job(address, shader, pinned);
      int recovered = execute("/pool", address, NULL, shader);
#ifdef CM5_FIELD_RECOVERY
      if (!access("/damaged", F_OK)) {
        CHECK(recovered == 2 && !umount("/volume"));
        puts("CM5_FIELD damaged rejected");
        halt(0);
      }
#endif
      CHECK(!umount("/volume"));
      puts("CM5_COLD recovered unmounted");
      halt(recovered);
    }
    CHECK(!setenv("CM5_CHECKPOINT_SCOPE", "job", 1));
    CHECK(!mkdir("/volume/job", 0700));
#else
    CHECK(!mkdir("/job", 0700));
    CHECK(!setenv("CM5_CHECKPOINT", "/job", 1));
#endif
    CHECK(!setenv("CM5_CHECKPOINT_JOB", "new", 1));
#ifdef CM5_FIELD_RECOVERY
    CHECK(!setenv("CM5_KILL_AFTER_SAVE", "2/3", 1));
#else
    CHECK(!setenv("CM5_KILL_AFTER_SAVE", "5/3", 1));
#endif
    pid_t first = launch("/pool", address, NULL, shader);
    int result;
    CHECK(waitpid(first, &result, 0) == first && WIFSIGNALED(result) &&
          WTERMSIG(result) == SIGKILL);
    puts("CM5_RESUME coordinator killed");
#ifdef CM5_COLD
    CHECK(!umount("/volume"));
    puts("CM5_COLD cut unmounted");
    halt(0);
#else
    CHECK(!unsetenv("CM5_KILL_AFTER_SAVE"));
    char job[65] = {0};
    FILE *saved = fopen("/selector", "r");
    CHECK(saved && fread(job, 1, 64, saved) == 64 && fgetc(saved) == EOF &&
          !ferror(saved) && !fclose(saved));
    select_job(address, shader, job);
#endif
  } else {
#ifdef CM5_COLD
    char round[6] = {0};
    FILE *input = fopen("/round", "r");
    CHECK(input && fscanf(input, "%5s", round) == 1 && !fclose(input));
    if (!strcmp(round, "cold")) {
#ifdef CM5_FIELD_RETRY
      if (!strcmp(slot, "2")) {
        CHECK(!setenv("CM5_SUPERVISOR_FAULT", "pause-compute", 1));
        pid_t victim = launch("/pool", address, slot, shader);
        int status;
        CHECK(waitpid(victim, &status, WUNTRACED) == victim &&
              WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP);
        CHECK(!kill(victim, SIGKILL));
        CHECK(waitpid(victim, &status, 0) == victim && WIFSIGNALED(status) &&
              WTERMSIG(status) == SIGKILL);
        puts("CM5_FIELD killed partial supervisor 2");
        halt(0);
      }
#endif
      halt(execute("/pool", address, slot, shader));
    }
#ifdef CM5_FIELD_RECOVERY
    if (!strcmp(round, "bad")) {
      CHECK(execute("/pool", address, slot, shader) == 2);
      puts("CM5_FIELD damaged disconnect");
      halt(0);
    }
#endif
    CHECK(!strcmp(round, "first"));
#endif
    CHECK(execute("/pool", address, slot, shader) == 2);
    puts("CM5_RESUME disconnected");
#ifdef CM5_COLD
    halt(0);
#endif
    sleep(2);
  }
  pool_port = "5308";
#endif
  int rc = execute("/pool", address, server ? NULL : slot, shader);
#ifdef CM5_ARM_DISK
  if (!server) {
    CHECK(!umount("/policy"));
    printf("CM5_DISK unmounted %s\n", slot);
  }
#endif
#ifdef CM5_SHUTDOWN_PANIC
  // A successful job followed by PID 1 failure must fail qualification.
  if (server && !rc) {
    puts("CM5_EXIT 0");
    _exit(1);
  }
#endif
  halt(rc);
}
