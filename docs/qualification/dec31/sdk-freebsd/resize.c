// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include <poll.h>
#include <pty.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <unistd.h>
int main(void) {
  int master, slave, status, phase = 0;
  struct termios a = {0}, b = {0};
  struct winsize size = {12, 32, 0, 0};
  if (openpty(&master, &slave, NULL, NULL, &size) || tcgetattr(slave, &a))
    return 2;
  pid_t parent = getpid(), child = fork();
  if (child < 0)
    return 3;
  if (!child) {
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != parent)
      _exit(126);
    close(master);
    for (int i = 0; i < 3; i++)
      if (dup2(slave, i) < 0)
        _exit(126);
    close(slave);
    setenv("TERM", "xterm-256color", 1);
    execl("./sample_host", "sample_host", NULL);
    _exit(127);
  }
  char buf[65536];
  size_t n = 0;
  for (int i = 0; i < 400; i++) {
    struct pollfd p = {master, POLLIN, 0};
    if (poll(&p, 1, 20) > 0) {
      ssize_t r = read(master, buf + n, sizeof buf - n);
      if (r <= 0)
        break;
      n += r;
      const char *want = phase == 1 ? "space: fireworks" : "Terminal too small";
      if (phase < 3 && memmem(buf, n, want, strlen(want))) {
        printf("geometry %ux%u observed %s\n", size.ws_col, size.ws_row, want);
        fflush(stdout);
        n = 0;
        phase++;
        if (phase == 3) {
          if (write(master, "q", 1) != 1)
            break;
        } else {
          size.ws_col = phase == 1 ? 80 : 32;
          size.ws_row = phase == 1 ? 24 : 12;
          if (ioctl(slave, TIOCSWINSZ, &size))
            break;
        }
      }
    }
    if (waitpid(child, &status, WNOHANG) == child) {
      if (tcgetattr(slave, &b))
        return 4;
      printf("phase=%d status=%d restored=%d\n", phase, status,
             !memcmp(&a, &b, sizeof a));
      return phase != 3 || status || memcmp(&a, &b, sizeof a);
    }
  }
  kill(child, SIGKILL);
  waitpid(child, &status, 0);
  printf("timeout phase=%d bytes=%zu\n", phase, n);
  return 1;
}
