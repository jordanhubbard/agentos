// Linux-only qualification helper. Hydra can detach proxies from the
// timeout process group. Adopt descendants even across setsid().
#define _GNU_SOURCE
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <unistd.h>

static volatile sig_atomic_t interrupted;
static void cancel(int sig) { interrupted = sig; }

// Single threaded, SIGCHLD default. No child can be reaped or its PID
// recycled between reading the children list and sending the signal.
static int stop_children(void) {
    FILE *f = fopen("/proc/thread-self/children", "r");
    if (!f) return -1;
    int pid;
    while (fscanf(f, "%d", &pid) == 1) {
        if (pid <= 1 || (kill(pid, SIGKILL) && errno != ESRCH)) {
            fclose(f);
            return -1;
        }
    }
    int ok = feof(f);
    fclose(f);
    return ok ? 0 : -1;
}

int main(int argc, char **argv) {
    if (argc < 2) return 125;
    if (!strcmp(argv[1], "--stall") || !strcmp(argv[1], "--orphan")) {
        pid_t child = fork();
        if (child < 0) return 125;
        alarm(15);
        if (child && !strcmp(argv[1], "--orphan")) return 0;
        if (!child) {
            if (setsid() < 0) return 125;
            dprintf(1, "detached %d\n", getpid());
        }
        for (;;) pause();
    }
    char self[32] = {0};
    if (readlink("/proc/self", self, sizeof(self)-1) < 0 ||
        atoi(self) != getpid() || prctl(PR_SET_CHILD_SUBREAPER, 1))
        return 125;
    signal(SIGCHLD, SIG_DFL);
    struct sigaction action = {.sa_handler = cancel};
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGTERM, &action, NULL) || sigaction(SIGINT, &action, NULL) ||
        sigaction(SIGHUP, &action, NULL)) return 125;
    pid_t launcher = fork();
    if (launcher < 0) return 125;
    if (!launcher) {
        execvp(argv[1], argv + 1);
        _exit(125);
    }
    int status = 0;
    for (;;) {
        pid_t p = waitpid(launcher, &status, WNOHANG);
        if (p == launcher || interrupted) break;
        if (p < 0 && errno != EINTR) return 125;
        usleep(10000);
    }
    int reaped = 0, stray = 0;
    for (int i = 0; i < 500; ++i) {
        pid_t p;
        while ((p = waitpid(-1, NULL, WNOHANG)) > 0) ++reaped;
        if (p < 0 && errno == ECHILD) {
            if (reaped) fprintf(stderr, "reaped %d descendants, none remain\n", reaped);
            if (interrupted) return 128 + interrupted;
            int rc = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
            return stray && rc != 124 && rc != 137 ? 125 : rc;
        }
        if (i >= 10) {
            stray = 1;
            if (stop_children()) break;
        }
        usleep(10000);
    }
    fprintf(stderr, "local MPI cleanup incomplete\n");
    return 125;
}
