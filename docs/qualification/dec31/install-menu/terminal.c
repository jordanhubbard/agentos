#include <poll.h>
#include <pty.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>
int main(void) {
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
    execl("./sample_host", "sample_host", NULL);
    _exit(127);
  }
  char data[4096];
  int n = 0, sent = 0;
  for (int i = 0; i < 250; i++) {
    struct pollfd p = {m, POLLIN, 0};
    if (poll(&p, 1, 20) > 0)
      n += read(m, data, sizeof data);
    if (n > 100 && !sent) {
      sent = write(m, "q", 1);
    }
    if (waitpid(pid, &rc, WNOHANG) == pid) {
      if (tcgetattr(s, &b))
        return 5;
      int eq = !memcmp(&a, &b, sizeof a);
      printf("bytes=%d sent=%d status=%d restored=%d\n", n, sent, rc, eq);
      return !(eq && sent == 1 && rc == 0);
    }
  }
  kill(pid, SIGKILL);
  waitpid(pid, &rc, 0);
  printf("timeout bytes=%d sent=%d\n", n, sent);
  return 1;
}
