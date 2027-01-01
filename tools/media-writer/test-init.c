// SPDX-License-Identifier: BSD-2-Clause
// Disposable QEMU initrd. The test host supplies the console input.
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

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
  for (int i = 0; i < 100 && access("/dev/sda", F_OK); ++i)
    usleep(100000);
  char sha[65] = {0};
  if (read(open("/sha", O_RDONLY), sha, 64) != 64)
    return 1;
  int status;
  pid_t pid = fork();
  if (pid == 0) {
    execl("/write", "write", "/raw", sha, "/dev/sda", NULL);
    _exit(127);
  }
  if (pid > 0 && waitpid(pid, &status, 0) == pid && WIFEXITED(status))
    printf("writer-exit=%d\n", WEXITSTATUS(status));
  fflush(NULL);
  reboot(RB_POWER_OFF);
  return 1;
}
