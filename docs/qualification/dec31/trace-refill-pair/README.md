# Proportional refill capacity under serial pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch revision](base) · [Reader parent](reader) ·
[Versions and topology](versions) · [Recorded starts](launches)

The [admission study](../trace-budget-edges/) found many short head
refills at refused batch calls. This private QEMU Arm virt trial changes
the requester and serial refill limits together. The three active
reservations remain 4000/100000, 800/20000 and 2000/50000 microseconds.
The [control](../trace-serial20/trial.patch.gz) has 56 extra records per
context. The [candidate](trial.patch.gz) uses 18, 2 and 56 respectively.
Both retain the grouped collector, identical scheduling context object
sizes, zero flags, priorities 150/225/235 and the same authority.

In the pinned seL4 tree, include/object/structures.h defines MIN_REFILLS
as two and src/object/schedcontrol.c adds those two to the requested
extra count. Dividing each endpoint budget by capacity gives 200 µs
per record for the candidate. Actual amounts vary. A full queue can
merge refills at a later time (src/kernel/sporadic.c). This tests a
joint change at fixed periods, distinct from the [short-period
experiment](../trace-short-refill/).

## Ordinary boots

Each cell gives median rate loss and p99 latency increase in percent.
Each boot compares its own traced and plain arms across 100 alternating
generations. Negative values indicate improvement. Strict limits are
below 5 and 10 respectively in every column.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| serial20-1 | 6.15 / 0.54 | 2.61 / −7.95 | 2.73 / −7.79 |
| ratio-1 | 10.48 / 3088.64 | 4.36 / 2.70 | 6.08 / 4.32 |
| ratio-2 | 0.14 / 0.51 | 7.96 / 21.41 | 8.46 / 32.62 |
| serial20-2 | 6.31 / −3.12 | 2.69 / 29.51 | 2.52 / 29.59 |
| serial20-3 | 0.48 / 701.69 | 3.22 / −1.24 | 3.98 / −0.02 |
| ratio-3 | 1.33 / −8.45 | 2.44 / 39.84 | 3.77 / 39.84 |

Both profiles scored 0/3. In ratio-1 direct p99 rose from 35,112 to
1,119,596 ticks (0.562 to 17.914 ms at 62.5 MHz). Its IPC component
alone had p99 of 1,119,479 ticks. The other two candidates passed
direct and missed batch and combined p99. Maximum reported drain
times were 403.5 ms for control and 360.6 ms for candidate, within 1 s.
Keep stock. No production or 30-boot acceptance follows.

## Separate admission observations

Three [diagnostic](diagnostic.patch.gz) boots compared with three
[archived controls](../trace-budget-edges/). Each row covers 19,200
batch STATUS operations on one side of the IPC. Retry counts are
operations with at least one refusal. Rejects count all refusals.
Time is accumulated host wall seconds on the initiating thread's
release queue between syscall entry and admission. Head entries are
median first-check credits in ticks, refused / accepted.

| Profile | Arm | Side | Retried | Rejects | Seconds | Head |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| serial20 | plain | Call | 1575 | 2006 | 7.699 | 1719 / 11571 |
| ratio | plain | Call | 838 | 948 | 6.728 | 1720 / 16486 |
| serial20 | traced | Call | 1381 | 1714 | 7.103 | 1678 / 13680 |
| ratio | traced | Call | 801 | 908 | 6.549 | 1697 / 17357 |
| serial20 | plain | ReplyRecv | 696 | 1539 | 3.510 | 1927 / 22011 |
| ratio | plain | ReplyRecv | 359 | 460 | 3.840 | 1741 / 25788 |
| serial20 | traced | ReplyRecv | 785 | 1833 | 3.863 | 1854 / 20552 |
| ratio | traced | ReplyRecv | 339 | 426 | 3.712 | 1817 / 26071 |

Traced ReplyRecv retries fell 57%, yet their total queue time fell
only 4%. Average queued time per retried operation increased from
4.92 to 10.95 ms. In the plain arm serial queue time increased even
as retries fell. Optimizing retry count alone misses this tradeoff.
These observed intervals include host delays. The plugin can affect
timing and the historical controls ran separately. These numbers
cannot explain individual ordinary direct p99 spikes or earn timing
credit. REFILL_COMPARISON in [replay](replay.gz) gives pooled counts,
nanoseconds, and separate head and usage ranks under the [same
event contract](../trace-budget-edges/#event-contract).

### Which refusals account for the wait?

The [follow-up replay](tail-replay.gz) groups queued time by individual
refusal until the next syscall entry, including zero waits. It checks
the sample count against all refusals and sums against the original
queue totals. Later means second or subsequent refusal in the same
operation. Long means at least 15 ms of accumulated host queue time
after one refusal, using the lower edge of the earlier 15–25 ms
duration class. An operation may have multiple long waits. These
columns overlap and cannot be added.

| Profile | Arm and side | Calls with repeats | Later seconds | Median / p99 ms | Long waits | Long share of seconds |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| serial20 | plain Call | 302 | 0.447 | 0.210 / 22.200 | 303 | 74.3% |
| ratio | plain Call | 89 | 0.149 | 1.233 / 23.290 | 273 | 76.4% |
| serial20 | plain ReplyRecv | 313 | 0.949 | 0.060 / 18.566 | 140 | 71.1% |
| ratio | plain ReplyRecv | 86 | 0.393 | 4.056 / 19.387 | 166 | 77.0% |
| serial20 | traced Call | 227 | 0.268 | 0.229 / 20.039 | 293 | 75.3% |
| ratio | traced Call | 93 | 0.305 | 1.409 / 22.453 | 268 | 76.9% |
| serial20 | traced ReplyRecv | 328 | 0.939 | 0.041 / 18.808 | 155 | 73.1% |
| ratio | traced ReplyRecv | 78 | 0.319 | 4.269 / 19.782 | 164 | 79.3% |

For traced candidate ReplyRecv, 2.945 s followed long refusals and
only 0.319 s followed all later refusals. Even assigning all later time
to long waits leaves at least 2.626 s after first refusals in the
recorded intervals. Reducing repetition alone leaves the main source
of queue time intact in this accounting. Changing the schedule could
also change which refusals occur. No counterfactual speedup is assumed.

## Validation

All eleven launches exited zero, including RX and clean stock recovery.
The reader checks linked PD digests, image identity, schedule, authority,
pressure and unique capture data. The .elf files are text SHA256 lists.
[Replay](replay.gz) passed and [screen](screen.gz) returned Make status
2 for 0/3. Copies independently rejected a [prior control](prior-control.gz)
from trace-unblock, [swapped refill roles](swapped.gz), a [wrong requester
link](linked.gz) and [old kernel events](wrong-events.gz) from the control.
The [stock image guard](guard.gz), [five prior replays](regress.gz)
and [make test-host](host.gz) passed with 699 focused tests and 186
ignored on the first run. The [final host suite](tail-host.gz) passed
700 focused tests with 186 ignored. The [prior replays](tail-regress.gz)
passed and the [cost screen](tail-screen.gz) still rejected 0/3.
No default runtime changes, OS gate or hardware run here.

## Reproduction

From the reporting checkout run

```sh
unset SCHED_WORK RATIO_SCREEN
make GUEST_OS=none qualification-trace-refill-pair-replay
make GUEST_OS=none qualification-trace-refill-pair-screen  # expected rejection
```

To collect fresh data use a private disposable launch clone and the
[budget probe setup](../trace-budget-edges/#reproduction), including
the same SDK, pinned QEMU header, build environment and isolated
single-vCPU TCG configuration. Set lab and d to absolute paths for the
clean clone and fresh output with qemu-plugin.h. Run in Bash.

```sh
set -eu
e="$PWD/docs/qualification/dec31/trace-refill-pair"
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
mkdir "$d/paired"
make GUEST_OS=none qualification-trace-budget-edges-probe SCHED_WORK="$d"
test "$(git -C "$lab" rev-parse HEAD)" = "$(cat "$e/base")"
cp "$e/order" "$d/"
(
    cd "$lab"
    test -z "$(git status --porcelain)"
    while read -r n; do
        f="$d/paired/$n"
        patch="$e/trial.patch.gz"
        target=test-trace-paired
        unset AOS_RELEASE_OUT AOS_INTERVAL_OUT AOS_SCHED_PROBE
        case "$n" in
            serial20-*) patch="$e/../trace-serial20/trial.patch.gz" ;;
            rx) target=test-serial-rx-pressure ;;
            edge*) patch="$e/diagnostic.patch.gz"
                target=test-trace-slices
                export AOS_RELEASE_OUT="$f.events" AOS_INTERVAL_OUT="$f.rows" AOS_SCHED_PROBE="$d/budget.so" ;;
            restored) patch="" ;;
        esac
        if test -n "$patch"; then gzip -dc "$patch" | git apply -; fi
        date -u +"$n %FT%TZ" >>"$d/launches"
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 </dev/null >"$f.log" 2>&1 || rc=$?
        echo "$rc" >"$f.rc"
        for ext in log rows events; do
            if test -f "$f.$ext"; then gzip -n "$f.$ext"; fi
        done
        if test -n "$patch"; then gzip -dc "$patch" | git apply -R -; fi
        test -z "$(git status --porcelain)"
        test "$rc" = 0
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
        sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain,serial_pd}.elf >"$f.elf"
    done <"$e/order"
)
make GUEST_OS=none qualification-trace-refill-pair-replay SCHED_WORK="$d"
```
