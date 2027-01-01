# Host wait during individual paired serial samples

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions and hashes](versions) ·
[Base](base) · [Guest instructions](sites.gz) · [Probe](probe.c)

## Measurement boundary

The [previous six pilots](../trace-host-wait/) had more whole-boot
vCPU run queue delay than the minimum reduction required by the cost
thresholds. This time the QEMU 10.2.1 plugin samples the running TCG
thread's [Linux scheduling statistics](https://docs.kernel.org/scheduler/sched-stats.html)
before the starting CNTPCT read and after the ending read. No plugin
callback samples the middle of the direct call. The direct end still
holds all three guest timestamps, including the IPC return. The host
wait covers the entire direct operation including publication. A batch
covers 64 STATUS requests and, when traced, the wake and drain.

The probe has emulator privileges. Use only in private single-vCPU
QEMU Arm virt labs with disposable test guests. Instruction addresses
and encodings are specific to this pinned requester. They do not
authenticate a protection domain. The probe reads timer registers at
these sites and exports timing and process identifiers. Never deploy
it on shared guest workloads. Translation, register access and host
counter reads can perturb scheduling even outside measured intervals.

## Result

All three instrumented boots passed the paired protocol under resource
pressure with one Cortex-A57 vCPU and the same seL4 MCS release image.
Only sample 3 met every cost threshold. The first two misses survive
even under a favorable fixed-baseline model of vCPU runnable wait.

Each cell gives median rate loss / p99 growth in percent. Limits are
strictly below 5 / 10. The last column is diagnostic only.

| Serial | Host rows | Direct | Batch | Combined | Direct after modeled savings |
| --- | --- | ---: | ---: | ---: | ---: |
| [1](sample1.log.gz) | [1](sample1.rows.gz) | −2.73 / 43.70 | 1.60 / 6.50 | 1.38 / 6.86 | −2.73 / 42.47 |
| [2](sample2.log.gz) | [2](sample2.rows.gz) | 5.98 / −15.95 | 1.51 / −1.46 | 0.90 / −1.87 | 5.98 / −15.95 |
| [3](sample3.log.gz) | [3](sample3.rows.gz) | 3.53 / −98.53 | 1.58 / 2.21 | 1.08 / 2.29 | 1.68 / −98.53 |

In sample 1 the traced direct p99 came from generation 50. It lasted
192,108 ticks including 192,023 through IPC return. The recorded
runnable wait was 26,315 ns. Plain p99 was 133,691 ticks. In sample 2
the middle two traced direct durations were 3,682 and 3,740 ticks
(generations 7 and 57). Both recorded zero runnable wait. The plain
middle ranks were 3,482 and 3,496 ticks.

The [replay](../../../../xtask/src/qualification/trace_interval_wait.rs)
keeps every baseline duration unchanged. From each traced duration it
deducts at most the recorded wait rounded up to whole ticks at 62.5 MHz,
leaving at least one tick. It recomputes ranks after these changes,
summing the direct and batch durations within each generation for
the combined comparison. The model includes any wait in the margins
outside the guest timestamps. This calculation cannot account for
blocked host time, guest budget replenishments, changes in scheduling
caused by a delay or measurement overhead. The original observations
alone determine the reported misses. All marked boots are excluded
from acceptance. The separate [stock regression](stock.gz) with no
plugin passed the protocol and missed direct median rate at 6.33%.
No change to affinity, guest budget, protocol or gate follows.

## Evidence

The [first pilot](pilot1.log.gz) aborted before flushing the first
generation. The [second](pilot2.log.gz) flushed [three rows](pilot2.rows.gz).
The compiler emitted separate plain and traced batch endings.
The corrected observer checks both paths in generation order.
[First](pilot1.patch.gz) and [second](pilot2.patch.gz) patches against
probe.c preserve the failed observers.

Each row records process ID, thread ID, one-based sequence, endpoint
(1 direct, 3 traced batch, 5 plain batch), guest start tick, direct
IPC ticks or zero for batch, guest end tick and two triples of
host monotonic time before read, cumulative runnable wait and time
after read in nanoseconds. The validator checks the launch PID, one
thread, ordering, image hashes, all 400 elapsed intervals and 200 IPC
durations per boot against guest telemetry. It challenges every row
with changed identity, order, site, duration, IPC and wait fields.

[Final replays](final.gz) passed for these three and the preceding
six whole-boot receipts. [Host suite](host-final.gz) passed with
660 focused tests and 141 ignored.

## Reproduce

Use the [same SDK](../trace-bounded/) and Linux CPU layout as the
[whole-boot runs](../trace-host-wait/). In an isolated disposable
checkout with GLib development files and QEMU 10.2.1 plugin support,
run the following from the repository root. Fresh boots can miss
different thresholds. Use the archived replay without SCHED_WORK
to reproduce the table.

```sh
set -eu
ulimit -c 0
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY SCHED_WORK
w=docs/qualification/dec29/trace-interval-wait
out=$(mktemp -d)
curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$out/qemu-plugin.h"
make GUEST_OS=none qualification-trace-interval-probe SCHED_WORK="$out"
gzip -dc "$w/launcher.patch.gz" | git apply -
for id in sample1 sample2 sample3; do
    rc=0
    AOS_SCHED_PROBE="$out/interval.so" AOS_INTERVAL_OUT="$out/$id.rows" \
        timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$id.log" 2>&1 || rc=$?
    echo "$rc" >"$out/$id.rc"
    gzip -nk "$out/$id.log" "$out/$id.rows"
done
gzip -dc "$w/launcher.patch.gz" | git apply -R -
make GUEST_OS=none qualification-trace-interval-replay SCHED_WORK="$out"
taskset -c 16-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-trace-interval-replay qualification-trace-host-wait-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
