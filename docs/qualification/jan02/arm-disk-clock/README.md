# Host CPU observations during paired Arm admission

The [previous release disk comparison](../arm-release-disk/) saw similar
TCG thread CPU time with different amounts of worker progress. This
experiment holds the candidate disk constant and changes where QEMU
may run. It does not set a host clock or reserve cores.

[Criteria](criteria.txt) · [Inputs and CPU topology](versions) ·
[Source](../../../../xtask/tests/management/period/clock.rs) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Both groups inherit CPUs 16–23 for the harness, PC and two management
VMs. In A the Arm process also uses 16–23. In B only the Arm emulator
gets CPUs 8,10,12,14. This changes core type, allowed count and potential
contention together. The prior [utilization hint](../arm-tcg-util/)
was a different experiment with a standalone debug image.

## What was measured

Hardware performance counters were [unavailable](perf.txt). No permission
or host policy was changed. The observer checks the Arm process leader
and TCG thread affinity before and after the paired job. It reads field
39 of the vCPU thread's Linux stat file, then cpuinfo_avg_freq for that
logical CPU, then field 39 again. It samples while the wire log has 117
bytes after R3 and before observing R4 at 156 bytes. The polling thread
waits at least 8 ms from one frequency read's end to the next start.
These extra reads can perturb timing.

The reported kHz statistic is the upper middle sorted value among
observations whose two last-CPU numbers match. This does not establish
continuous residency, the frequency while this thread actually executed,
the worker's consumed cycles or causality. The logical CPU could be idle
or executing unrelated work. Endpoint differences in schedstat also
include other emulated activity. The manager's wait is still 500 ms and
the fourth reply must reach 4096 with positive progress. Only genuine
paired admission with STOP and matching inspection counts as success.

## Repeat

Prepare the exact [paired release disk and PC inputs](../arm-release-disk/),
including ARM_PERIOD_OUT, ARM_DISK_OUT, PC99_ADMIT_DISK and the Linux
manager prerequisites. This needs the recorded Linux CPU numbering,
affinity permissions and readable cpuinfo_avg_freq. Use a fresh private
MGMT_RESULT and run on disposable QEMU machines only.

```sh
umask 077
export MGMT_RESULT="$(mktemp -d)/live"
taskset -c 16-23 make GUEST_OS=none test-arm-disk-clock
cargo test --locked --offline -p xtask --test management -- --exact period::clock::replay_paired_clock
```

## Results

**Retain the default launcher.** The [series](series.gz) missed two
criteria. Split placement passed three of four jobs and reached a
minimum count of 3362 versus 2951 on the shared set. Its maximum
submission time was 1408.951 ms versus 1396.151 ms. Both sets produced
a short refusal. [Full measurements](live/screen.json) include each
job's submission time and the thread CPU and runnable wait observations.

| Run | CPU set | Fourth count | Thread CPU ms | Runnable wait ms | Upper middle MHz |
|---|---|---:|---:|---:|---:|
| 1 | Shared | 2951 | 203.585 | 4.593 | 802 |
| 2 | Split | 3362 | 162.030 | 10.685 | 1100 |
| 3 | Split | 15181 | 160.764 | 2.534 | 5500 |
| 4 | Shared | 3065 | 166.665 | 8.314 | 1308 |
| 5 | Split | 14115 | 168.394 | 2.002 | 5500 |
| 6 | Shared | 6352 | 160.219 | 1.845 | 4394 |
| 7 | Shared | 7995 | 168.410 | 1.294 | 4387 |
| 8 | Split | 5802 | 166.082 | 1.991 | 1100 |

All three misses had low readings, but the [eighth](live/8-release-uart/clock.json)
passed with a similar median to the [second](live/2-release-uart/clock.json).
One reading in run eight crossed CPUs and was excluded. Runnable wait
also varied. This small set cannot justify a frequency cutoff, a new
host prerequisite or any relaxation of admission. The [existing paired
checks](../arm-release-disk/) still require the PC serial challenge,
both reconciliations on success and a fencing diagnosis on short progress.
No real HP, Pi or physical cluster was involved.

[Management tests](management.gz) passed 86 with 107 ignored. Replay
checks substituted process IDs, exchanged masks, missing observations,
invalid CPU and frequency fields, overlapping intervals and insufficient
samples. A stat fixture includes a closing parenthesis inside the command
name. [Host checks](host.log.gz) passed with
`make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"`.
