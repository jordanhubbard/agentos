// SPDX-License-Identifier: BSD-2-Clause
// Private x86 UEFI service media only. PID 1 and the local/SSH installer.
#define _GNU_SOURCE
#include <dirent.h>
#include <err.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static pid_t spawn(char *const args[]) {
  pid_t p = fork();
  if (p < 0)
    err(1, "fork");
  if (!p) {
    execv(args[0], args);
    _exit(127);
  }
  return p;
}

static int run(char *const args[]) {
  pid_t p = spawn(args);
  int status;
  return waitpid(p, &status, 0) == p && WIFEXITED(status) ? WEXITSTATUS(status)
                                                          : 1;
}

static int line(char *buf, size_t n) {
  if (!fgets(buf, n, stdin))
    return 0;
  size_t end = strcspn(buf, "\n");
  if (buf[end] != '\n')
    return 0;
  buf[end] = 0;
  return 1;
}

static void claim_writer(void) {
  int lock = open("/run/writer.lock", O_CREAT | O_RDWR, 0600);
  if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB))
    errx(1, "Installer busy");
}

static int attribute(char letter, const char *name, unsigned long long *value) {
  char path[80];
  snprintf(path, sizeof path, "/sys/block/sd%c/%s", letter, name);
  FILE *f = fopen(path, "r");
  if (!f)
    return 0;
  int ok = fscanf(f, "%llu", value) == 1;
  fclose(f);
  return ok;
}

static unsigned scan(unsigned long long bytes, char sequence[26][32]) {
  unsigned candidates = 0;
  for (char c = 'a'; c <= 'z'; c++) {
    unsigned long long seq, removable, sectors;
    if (!attribute(c, "diskseq", &seq) || !seq ||
        !attribute(c, "removable", &removable) || removable != 1 ||
        !attribute(c, "size", &sectors) || !sectors ||
        sectors > ~0ULL / 512 || (bytes && sectors != bytes / 512))
      continue;
    char device[] = "/dev/sda", size[32];
    device[7] = c;
    snprintf(size, sizeof size, "%llu", sectors * 512);
    char *id = sequence[c - 'a'];
    snprintf(id, 32, "%llu", seq);
    if (!run((char *[]){"/bin/agentos-write", "--inspect", device, id, size,
                        NULL}))
      candidates |= 1u << (c - 'a');
  }
  return candidates;
}

static int menu(void) {
  if (!isatty(0) || !isatty(1))
    errx(1, "Installer requires a terminal");
  char answer[32];
#ifdef AOS_USB_ADMISSION
#ifdef AOS_PRIMARY_UART
#define ARM_LABEL "Arm virt admission (single UART)"
#else
#define ARM_LABEL "Arm virt admission"
#endif
  const char *arm = "arm-virt", *pc_label = "PC99 admission",
             *arm_label = ARM_LABEL;
  puts("\nagentOS  |  QEMU ONLY - prepare an admission disk\n"
       "Use a separate, blank virtual USB drive. All target bytes will be replaced.\n"
       "  1   PC99 admission\n  2   " ARM_LABEL "\n"
#elif defined(AOS_PI_CONTROL)
  const char *arm = "pi5b", *pc_label = "PC x86-64 UEFI",
             *arm_label = "Pi 5B UART control";
  puts("\nagentOS  |  Lab boot media - trusted cable only\n"
       "Use a blank USB drive. All target bytes will be replaced.\n"
       "  1   PC x86-64 UEFI diagnostic\n"
       "  2   Pi 5B UART control (rpi5b_2gb)\n"
       "      Anyone on the debug UART can start and stop agents. No login.\n"
#else
  const char *arm = "pi5b", *pc_label = "PC x86-64 UEFI",
             *arm_label = "Raspberry Pi 5B";
  puts("\nagentOS  |  Prepare a diagnostic boot disk\n"
       "Use a separate, blank USB drive. All target bytes will be replaced.\n"
       "  1   PC x86-64 UEFI\n  2   Raspberry Pi 5B\n"
#endif
       "  i   Inspect removable USB disks (read only)\n"
       "  p   Power off installer (local console only)\n"
       "Enter cancels. Select a board");
  if (!line(answer, sizeof answer))
    return 2;
  char sequence[26][32];
  if (!strcmp(answer, "i")) {
    puts("USB inventory. Verify the reader and card separately.");
    if (!scan(0, sequence))
      puts("No writable candidates found.");
    puts("Inventory complete. Blankness was not checked.");
    return 0;
  }
  if (!strcmp(answer, "p") && getppid() == 1) {
    claim_writer();
    sync();
    reboot(RB_POWER_OFF);
    err(1, "power off");
  }
  if (strcmp(answer, "1") && strcmp(answer, "2"))
    return 2;
  const char *board = answer[0] == '1' ? "pc99" : arm;
  char image[64], digest[65];
  unsigned long long bytes;
  snprintf(image, sizeof image, "/etc/%s.info", board);
  FILE *f = fopen(image, "r");
  if (!f || fscanf(f, "%64[0-9a-f] %llu", digest, &bytes) != 2 ||
      strlen(digest) != 64)
    errx(1, "Missing disk identity");
  fclose(f);
  printf("\n%s requires %llu bytes. Removable disk candidates\n",
         answer[0] == '1' ? pc_label : arm_label, bytes);
#ifdef AOS_PI_CONTROL
  if (answer[0] == '2')
    puts("Use an isolated debug cable. The UART grants control without login.");
#endif
  unsigned candidates = scan(bytes, sequence);
  if (!candidates) {
    puts("No matching removable disk. Connect a blank USB drive of the exact "
         "size.\n"
         "Press Enter to return and select a board to scan again.");
    line(answer, sizeof answer);
    return 2;
  }
  puts("Enter whole target path or press Enter to cancel");
  if (!line(answer, sizeof answer) || !*answer) {
    puts("Selection cancelled. No write requested.");
    return 2;
  }
  if (strlen(answer) != 8 || strncmp(answer, "/dev/sd", 7) || answer[7] < 'a' ||
      answer[7] > 'z' || !(candidates & (1u << (answer[7] - 'a'))))
    errx(1, "Choose a listed disk");
  claim_writer();
  snprintf(image, sizeof image, "/etc/%s.zst", board);
  execl("/bin/agentos-write", "agentos-write", "--zstd-selected",
        sequence[answer[7] - 'a'], image, digest, answer, NULL);
  err(1, "writer");
}

#ifndef AOS_USB_LOCAL
static int pci_value(const char *path, unsigned expected) {
  FILE *f = fopen(path, "r");
  if (!f)
    return 0;
  unsigned actual;
  int ok = fscanf(f, "%x", &actual) == 1 && actual == expected;
  fclose(f);
  return ok;
}

// Never choose a management segment by probe order. The lab still requires
// a dedicated cable or isolated switch and an independently pinned host key.
static int management_port(void) {
  DIR *net = opendir("/sys/class/net");
  if (!net)
    return 0;
  int found = 0;
  struct dirent *entry;
  errno = 0;
  while ((entry = readdir(net))) {
    const char *name = entry->d_name;
    if (!strcmp(name, ".") || !strcmp(name, "..") || !strcmp(name, "lo"))
      continue;
    if (strcmp(name, "eth0") || found) {
      closedir(net);
      puts("Ambiguous network. Connect only one management adapter.");
      return 0;
    }
    found = 1;
  }
  int ok = !errno && found;
  closedir(net);
  if (!ok)
    return 0;
  const char *vendor = "/sys/class/net/eth0/device/vendor";
  const char *device = "/sys/class/net/eth0/device/device";
  return (pci_value(vendor, 0x8086) && pci_value(device, 0x100e)) ||
         (pci_value(vendor, 0x10ec) && pci_value(device, 0x8168));
}

#endif

int main(void) {
  setbuf(stdout, NULL);
  if (getpid() != 1)
    return menu();
  if (mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) ||
      mount("proc", "/proc", "proc", 0, NULL) ||
      mount("sysfs", "/sys", "sysfs", 0, NULL) ||
      (mkdir("/dev/pts", 0755) && errno != EEXIST) ||
      mount("devpts", "/dev/pts", "devpts", 0, NULL))
    err(1, "mount");
  setenv("PATH", "/bin", 1);
  if (run((char *[]){"/bin/busybox", "--install", "-s", "/bin", NULL}))
    errx(1, "busybox");
#ifdef AOS_USB_LOCAL
  const char *mods[] = {"hid", "hid-generic", "usbhid", "usb"};
#else
  const char *mods[] = {"hid", "hid-generic", "usbhid", "usb", "e1000",
                        "phylink", "realtek", "r8169"};
#endif
  int drivers_ready = 1;
  for (size_t i = 0; i < sizeof mods / sizeof mods[0]; ++i) {
    char path[64];
    snprintf(path, sizeof path, "/etc/%s.ko", mods[i]);
    if (run((char *[]){"/bin/insmod", path, NULL})) {
      warnx("driver unavailable: %s", mods[i]);
      drivers_ready = 0;
    }
  }
  pid_t ssh = -1;
#ifdef AOS_USB_LOCAL
  if (!drivers_ready)
    warnx("USB driver unavailable");
  puts("Local installer. SSH is disabled.");
#else
  if (drivers_ready && management_port() &&
      !run((char *[]){"/bin/ifconfig", "eth0", "10.0.2.15", "netmask",
                      "255.255.255.0", "up", NULL})) {
    if (run((char *[]){"/bin/syslogd", "-C128", NULL}))
      warnx("SSH log unavailable");
    ssh = spawn((char *[]){"/bin/dropbear", "-F", "-s", "-j", "-k", "-I", "300",
                           "-p", "10.0.2.15:22", "-r", "/etc/hostkey", NULL});
    puts("Private network SSH requested on 10.0.2.15. Run agentos-install.");
  } else {
    puts("Offline mode. Use the local keyboard and display. SSH is "
         "unavailable.");
  }
#endif
  sleep(2);
  for (;;) {
    pid_t local = spawn((char *[]){"/bin/agentos-install", NULL});
    int status;
    for (;;) {
      pid_t p = wait(&status);
      if (p == local)
        break;
      if (p == ssh && p > 0) {
        puts("SSH service stopped");
        ssh = -1;
      }
      if (p < 0 && errno != EINTR)
        err(1, "wait");
    }
    puts("Session ended.");
    sleep(2);
  }
}
