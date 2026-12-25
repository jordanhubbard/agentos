// SPDX-License-Identifier: BSD-2-Clause
// Linux only. Observe inherited slack at startup without inspecting the guest.
#define _GNU_SOURCE
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *out;

static void observe(const char *stage)
{
    char name[16];
    int slack = prctl(PR_GET_TIMERSLACK, 0L, 0L, 0L, 0L);
    if (slack < 0 || prctl(PR_GET_NAME, name, 0L, 0L, 0L) ||
        fprintf(out, "%s,%d,%d,%d,%s\n", stage, getpid(), gettid(), slack, name) < 0 ||
        fflush(out)) abort();
}

static void init(qemu_plugin_id_t id, unsigned cpu)
{
    (void)id;
    if (cpu) abort();
    observe("vcpu");
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_SLACK_OUT");
    if (!path || argc || !info->system_emulation || info->system.max_vcpus != 1 ||
        strcmp(info->target_name, "aarch64") || !(out = fopen(path, "wx"))) return -1;
    observe("install");
    qemu_plugin_register_vcpu_init_cb(id, init);
    return 0;
}
