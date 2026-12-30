# Where the paired serial intervals spend time

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Versions and symbols](versions) ·
[Private observer](cpu.h) · [Replay](../../../../xtask/src/qualification/trace_interval_wait.rs)

## Measurement

The [run queue measurement](../trace-interval-wait/) could not explain
two direct cost misses by subtracting runnable wait. Using its same
guest instruction boundaries, the first three new boots add host
thread CPU time, kernel scheduling event counts and elapsed QEMU
idle time. The second three also time the [child](child.gz) after
it signals completion and reaches the WFE loop. All six use a single
Cortex-A57 TCG vCPU on Arm virt, the release seL4 MCS kernel, the
unchanged bounded child wait image, 100 generations under pressure
and a 62.5 MHz guest clock. Every generation contains a direct STATUS
and 64-request batch in each arm. The host CPU mask is 8,10,12,14.

The [probe](../trace-interval-wait/probe.c) samples CLOCK_THREAD_CPUTIME_ID
inside the two host scheduling-statistic reads, enclosing the guest
timer pair. Idle time measures monotonic wall time between QEMU vCPU
idle and resume callbacks. It can overlap host wait. Thread CPU time
includes guest execution, emulator code and plugin work. These counters
do not form a partition of the guest duration. Kernel release enqueue
events are system-wide. No per-domain billing follows from a count.

The follow-up matches the WFE instruction at 0x400114 and starts
timing thread CPU on the first observed execution. It stops at the
interrupt leaving the loop, requiring return PC 0x400114 or 0x400118.
The span includes callback overhead. Subsequent WFE executions in that
interval can start new spans after the child resumes. Any open span at
the endpoint aborts the pilot. Addresses and opcodes cannot authenticate
an address space. Use only with the pinned lab images. This is a trusted
emulator plugin with access to guest state. It is unsuitable for tenants.

## Initial results

The first three boots had 11 long direct calls and 406 long batches
(at least 25 ms). All 417 included a kernel WFI, release enqueue and
QEMU idle. In run 2, generation 40, traced direct p99 measured 2,671,243
ticks. The host observed 32.53 ms idle and 10.20 ms of vCPU thread CPU.
The middle two traced direct observations in all three runs had zero
idle time. Even allowing removal of the complete idle duration from
each traced interval left all three boots outside the direct limits.

## All observations

Each cell reports median rate loss / p99 growth in percent. The strict
limits remain below 5 / 10 in each scope. All six passed the protocol
and all six missed at least one cost limit. These are diagnostic runs.

| Serial | Host samples | Direct | Batch | Combined |
| --- | --- | ---: | ---: | ---: |
| [Run 1](run1.log.gz) | [Rows](run1.rows.gz) | 6.09 / −9.78 | 2.72 / −4.48 | 2.34 / −4.42 |
| [Run 2](run2.log.gz) | [Rows](run2.rows.gz) | 3.49 / 4905.51 | 2.63 / −3.02 | 2.83 / −3.06 |
| [Run 3](run3.log.gz) | [Rows](run3.rows.gz) | 5.17 / 3084.40 | 1.94 / 72.37 | 1.63 / 72.25 |
| [Park 1](park1.log.gz) | [Rows](park1.rows.gz) | 8.03 / −1.02 | −0.40 / −0.96 | −0.39 / −0.66 |
| [Park 2](park2.log.gz) | [Rows](park2.rows.gz) | 1.32 / 3278.78 | 1.25 / 3.59 | 1.48 / 3.90 |
| [Park 3](park3.log.gz) | [Rows](park3.rows.gz) | 0.58 / −0.22 | 0.72 / 53.73 | −0.38 / 46.98 |

The first 13 fields follow the [previous format](../trace-interval-wait/).
Next come thread CPU start and end in ns, elapsed idle ns and counts
of WFI, tcbReleaseEnqueue, c_handle_interrupt, endTimeslice and completed
idle periods. Park rows append span count and loop CPU ns. A WFI can
return without QEMU idling. The two counts need not match.

## Child execution

In the follow-up, 84 of 600 direct calls included the child loop.
All ten direct calls taking at least 25 ms included it. Together
those ten used 99,104,282 ns of host thread CPU, of which 95,221,360
ns (96.1%) lay in the measured post-signal spans. That is a fraction
of thread CPU, not elapsed time. For example, the plain direct p99
in Park 1 (generation 14) included 7.44 ms of loop CPU in 7.93 ms
of thread CPU. Its traced p99 instead had no observed loop span.
The two traced median ranks in each follow-up had no observed loop
span either. The probe itself adds work to every WFE in this group.

The [model](final.gz) holds the plain observations fixed and removes
all observed idle time from each traced sample, rounding up to 16 ns
ticks with a floor of one tick. It recomputes direct, batch and paired
ranks. In a second calculation for the Park group it additionally
credits each traced sample with all its measured loop CPU time. For
Park 2 the direct p99 growth is 3278.78% observed, 685.96% after
idle credit alone and −53.74% with both credits. In Park 1 the
median rate loss changes from 8.03% to 3.68% with both credits
because other observations move across the middle ranks.

This optimistic comparison does not predict how scheduling would
change on either arm if the child stopped running. Earlier
[yield](../../dec24/trace-park/) and [parent suspension](../trace-park-poll/)
trials did not qualify. Future changes need to measure the full
child lifetime and both arms. No diagnostic boot enters the release
gate. Keep the production launcher and thresholds unchanged.

## Reproduce

Use the [same SDK, QEMU and Linux prerequisites](../trace-interval-wait/).
Use a disposable isolated checkout. Both observers are trusted host
code with guest access. The Make targets check the QEMU header and
kernel hashes before building. The [rebuild](build.txt) produced
byte-identical observer binaries.

```sh
set -eu
ulimit -c 0
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY SCHED_WORK
w=docs/qualification/dec29/trace-interval-cpu
out=$(mktemp -d)
curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$out/qemu-plugin.h"
make GUEST_OS=none qualification-trace-interval-cpu-probe qualification-trace-interval-park-probe SCHED_WORK="$out"
for mode in cpu park; do
    patch=launcher
    prefix=run
    if test "$mode" = park; then patch=park; prefix=park; fi
    gzip -dc "$w/$patch.patch.gz" | git apply -
    for i in 1 2 3; do
        id="$prefix$i"
        rc=0
        AOS_SCHED_PROBE="$out/$mode.so" AOS_INTERVAL_OUT="$out/$id.rows" \
            timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$id.log" 2>&1 || rc=$?
        echo "$rc" >"$out/$id.rc"
        gzip -nk "$out/$id.log" "$out/$id.rows"
    done
    gzip -dc "$w/$patch.patch.gz" | git apply -R -
    taskset -c 16-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
make GUEST_OS=none qualification-trace-interval-cpu-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-interval-cpu-replay qualification-trace-interval-replay qualification-trace-host-wait-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [final replay](final.gz) checked 2,400 intervals and 1,200
direct IPC durations against guest telemetry plus the preceding
interval and whole-boot suites. It challenged CPU, idle, event
and loop fields in each row. [Host tests](host-final.gz) passed
with 660 focused tests and 142 ignored. The [first stock boot](stock.gz)
met all cost limits. The [second](restored.gz) missed batch and
combined p99 with 97.37% and 41.10% growth. Both passed protocol.
All eight launches reported identical loader and image hashes.
Neither diagnostic patch remains applied.
