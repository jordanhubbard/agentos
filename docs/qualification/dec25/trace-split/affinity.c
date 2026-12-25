// SPDX-License-Identifier: BSD-2-Clause
// Local Arm TCG placement diagnostic. No guest callbacks after vCPU init.
#define _GNU_SOURCE
#include <qemu-plugin.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static FILE *report;
static int split;

static int place(int cpu)
{
    cpu_set_t expected, actual;
    CPU_ZERO(&expected);
    if (split) {
        CPU_SET(cpu, &expected);
        if (sched_setaffinity(0, sizeof(expected), &expected)) return -1;
    } else {
        CPU_SET(4, &expected);
        CPU_SET(6, &expected);
    }
    if (sched_getaffinity(0, sizeof(actual), &actual) ||
        !CPU_EQUAL(&actual, &expected)) return -1;
    int here = sched_getcpu();
    if (here < 0 || here >= CPU_SETSIZE || !CPU_ISSET(here, &actual)) return -1;
    if (fprintf(report, "%s,%d,%d,%d,%d,%d\n", cpu == 6 ? "main" : "vcpu",
                getpid(), gettid(), !!CPU_ISSET(4,&actual), !!CPU_ISSET(6,&actual), here) < 0)
        return -1;
    return fflush(report);
}

static void init(qemu_plugin_id_t id, unsigned index)
{
    (void)id;
    if (index || gettid() == getpid() || place(4)) abort();
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id,
    const qemu_info_t *info, int argc, char **argv)
{
    (void)argv;
    const char *path = getenv("AOS_AFFINITY_OUT");
    const char *mode = getenv("AOS_AFFINITY_MODE");
    cpu_set_t allowed;
    if (!path || !mode || argc || !info->system_emulation ||
        info->system.max_vcpus != 1 || strcmp(info->target_name, "aarch64") ||
        (strcmp(mode,"shared") && strcmp(mode,"split")) || getpid() != gettid() ||
        sched_getaffinity(0,sizeof(allowed),&allowed) || CPU_COUNT(&allowed) != 2 ||
        !CPU_ISSET(4,&allowed) || !CPU_ISSET(6,&allowed)) return -1;
    split = !strcmp(mode,"split");
    report = fopen(path, "wx");
    if (!report || place(6)) return -1;
    qemu_plugin_register_vcpu_init_cb(id, init);
    return 0;
}
