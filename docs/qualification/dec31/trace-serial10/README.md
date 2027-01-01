# Shorter serial replenishment under IPC pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch source](base) · [Reader parent](reader) ·
[Tools and host](versions) · [Starts](launches)

The [previous trial](../trace-refill-pair/) located most traced serial
retry time in long waits following the first refusal. Reducing refill
capacity lowered retry counts while leaving most of that time in place.
Here the [candidate](trial.patch.gz) halves only the serial budget and
period together, from 800 µs per 20 ms to 400 µs per 10 ms. Compare with
[fresh 20 ms controls](../trace-serial20/trial.patch.gz). Both run the
same grouped collector, 56 extra refill records per context, zero flags,
and active requester and collector reservations of 4 ms per 100 ms
and 2 ms per 50 ms. All three shares remain 4%. No coordinated phase
start. The smaller serial burst may run out more often.

## Ordinary boots

Each row compares traced and plain arms within one boot across 100
alternating generations. Each cell shows median rate loss / p99 latency
increase in percent, rounded after testing. Both must be strictly below
5 / 10 in every column. Negative values indicate improvement.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| serial20-1 | 12.43 / −0.27 | 3.84 / 8.90 | 3.69 / 8.91 |
| serial10-1 | 17.66 / 45.84 | 22.29 / −22.68 | 22.26 / −22.63 |
| serial10-2 | 9.73 / 10.48 | 17.18 / −7.36 | 17.17 / −7.31 |
| serial20-2 | 3.73 / −0.64 | 6.40 / 71.55 | 6.26 / 54.09 |
| serial20-3 | 4.69 / 28.66 | 2.97 / 8.78 | 3.66 / 8.78 |
| serial10-3 | 6.20 / 11.96 | 20.28 / 3.52 | 20.10 / 6.47 |

Both schedules scored 0/3. All three candidates missed both direct
costs and the batch and combined median limits. Maximum reported
drain was 755.832 ms for serial10 and 460.128 ms for serial20.
Retain the stock schedule. No 30-boot claim.

## Batch STATUS diagnostics

The [instrumented build](diagnostic.patch.gz) uses the same
[observer and event contract](../trace-budget-edges/). Compare three
separate instrumented boots with the three archived serial20 diagnostics
in that study. Each row pools 19,200 operations. Each refusal contributes
the initiating thread's accumulated release queue time until the next
syscall entry, including zero. First counts time after the first refusal
of each operation. Long counts intervals of at least 15 ms. The columns
overlap. Total includes first and subsequent refusals. All times below
are host wall seconds, including any host scheduling delays. See
REFILL_BOOT and REFILL_COMPARISON in [replay](replay.gz) for individual
boots and pooled results. No diagnostic timing earns cost credit.

| Profile | Arm and side | Retried calls | Refusals | First s | Long waits | Long first s | Total s |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| serial20 | plain Call | 1575 | 2006 | 7.252 | 303 | 5.482 | 7.699 |
| serial20 | plain ReplyRecv | 696 | 1539 | 2.561 | 140 | 1.886 | 3.51 |
| serial20 | traced Call | 1381 | 1714 | 6.835 | 293 | 5.211 | 7.103 |
| serial20 | traced ReplyRecv | 785 | 1833 | 2.924 | 155 | 2.236 | 3.863 |
| serial10 | plain Call | 1359 | 1762 | 5.79 | 53 | 1.176 | 6.203 |
| serial10 | plain ReplyRecv | 1561 | 3530 | 4.762 | 7 | 0.096 | 5.938 |
| serial10 | traced Call | 978 | 1321 | 4.342 | 29 | 0.586 | 4.572 |
| serial10 | traced ReplyRecv | 1780 | 4676 | 5.42 | 9 | 0.135 | 7.814 |

Long waits on serial ReplyRecv fell from 140 to 7 plain and 155 to 9
traced. Every serial10 boot had at most five per arm, against at least
23 per arm in every control. However, serial first-refusal time rose
on both arms. In traced ReplyRecv the number of operations needing
a retry more than doubled. Time after first refusals rose from 2.924
to 5.420 s despite the drop in long waits. More frequent short waits
outweighed the reduction. On the requester, traced Call retry time
fell from 7.103 to 4.572 s. This saving was smaller than the rise
in traced serial retry time from 3.863 to 7.814 s.

This rules out promoting the tested schedule on these results. Neither
changing refill capacity nor shortening the serial period alone has
resolved the cost misses. The historical controls ran separately and
the probe can perturb scheduling. These measurements cover batch
calls only and cannot establish the cause of direct latency changes.

## Validation

All eleven QEMU launches exited zero including sustained serial input
and stock restoration. The .elf files are text SHA256 receipts for
the linked requester, collector and serial service. The [reader](../../../../xtask/src/qualification/trace_refill_pair.rs)
checks these, the image pins, schedule, pressure, protocol, authority
and capture uniqueness. [Replay](replay.gz) passed. The [screen](screen.gz)
returned Make status 2 for 0/3. Four independent scratch copies rejected
a [prior control](prior-control.gz) from trace-refill-pair, a [substituted
period and budget](swapped.gz), a [wrong requester link](linked.gz)
and [mismatched kernel events](wrong-events.gz) from the older controls.
The [private image guard](guard.gz), [six earlier replays](regress.gz)
and [make test-host](host.gz) passed with 701 focused tests and 187 ignored.
No production runtime change, OS gate or physical launch.

## Reproduction

From the reporting checkout run

```sh
unset SCHED_WORK SERIAL10_SCREEN
make GUEST_OS=none qualification-trace-serial10-replay
make GUEST_OS=none qualification-trace-serial10-screen  # expected rejection
```

To collect fresh data use a private disposable launch clone and the
[budget probe setup](../trace-budget-edges/#reproduction), including
the same SDK, pinned QEMU header, build environment and isolated
single-vCPU TCG configuration. Set lab and d to absolute paths for the
clean clone and fresh output with qemu-plugin.h. Run in Bash.

```sh
set -eu
e="$PWD/docs/qualification/dec31/trace-serial10"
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
make GUEST_OS=none qualification-trace-serial10-replay SCHED_WORK="$d"
```
