// SPDX-License-Identifier: BSD-2-Clause
#include <poll.h>
#include <pty.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>
int main(int argc, char **argv) {
  if (argc < 2) return 2;
  int m, s, rc;
  struct termios a = {0}, b = {0};
  struct winsize ws = {24, 80, 0, 0};
  if (openpty(&m, &s, 0, 0, &ws) || tcgetattr(s, &a))
    return 2;
  int pid = fork();
  if (pid < 0)
    return 3;
  if (!pid) {
    close(m);
    for (int i = 0; i < 3; i++)
      dup2(s, i);
    close(s);
    setenv("TERM", "xterm-256color", 1);
    execv(argv[1], argv + 1);
    _exit(127);
  }
  char data[4096];
  int n = 0, sent = 0;
  for (int i = 0; i < 250; i++) {
    struct pollfd p = {m, POLLIN, 0};
    if (poll(&p, 1, 20) > 0)
      n += read(m, data, sizeof data);
    if (n > 100 && !sent) {
      sent = kill(pid, SIGTERM) == 0;
    }
    if (waitpid(pid, &rc, WNOHANG) == pid) {
      if (tcgetattr(s, &b))
        return 5;
      int eq = !memcmp(&a, &b, sizeof a);
      printf("bytes=%d SIGTERM=%d restored=%d canonical=%d echo=%d\n", n, sent, eq, !!(b.c_lflag & ICANON), !!(b.c_lflag & ECHO));
      if (tcsetattr(s, TCSANOW, &a) || tcgetattr(s, &b) || memcmp(&a, &b, sizeof a)) return 6;
      puts("supervisor restored terminal");
      return !(sent == 1 && WIFSIGNALED(rc) && WTERMSIG(rc) == SIGTERM);
    }
  }
  kill(pid, SIGKILL);
  waitpid(pid, &rc, 0);
  printf("timeout bytes=%d sent=%d\n", n, sent);
  return 1;
}
