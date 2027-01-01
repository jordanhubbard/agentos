# Release queues within batch STATUS calls

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Lab commit](base) · [Host and SDK](versions)

The [STATUS boundary study](../trace-status-edges/) located most elapsed
time outside the service handler. [Sporadic replenishment](../trace-unblock/)
still missed batch p99 in three ordinary trials. Here we measure overlap
with each endpoint's release queue on the original grouped serial20
diagnostic. This keeps separate active requester, serial and collector
reservations of 4/100, 0.8/20 and 2/50 ms, 56 extra refills and zero
flags. One Arm virt TCG vCPU, 100 alternating generations, exhausted
pool, same authority, frame checks, ordered decisions and one second
through drain. No kernel modifications.

## Measurement boundary

The [lab patch](trial.patch.gz) keeps the four [guest sites](markers)
and adds root hints bracketing SetSchedParams for the three roles.
The [observer extension](probe.patch.gz) associates x1 at
schedContext_bindTCB with the pending role. All three bindings must
be distinct and complete before the first batch edge. Only role
numbers leave the observer. Run on private disposable guests. This
requires emulator privilege, assumes trusted lab code and identifies
the hints by encoding alone. No sandbox receives extra authority.

In the pinned [kernel disassembly](kernel.asm.gz) x0 at
tcbReleaseEnqueue identifies a thread. At 0xffc0018be4 awaken calls
tcbReleaseRemove with the ready thread. The observer matches that x0
at 0xffc0018b28, after the test for actual queue membership. Other
removals at that site are counted separately. See the pinned
[enqueue implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/tcb.c#L310)
and [wake path](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/thread.c#L730).
These site intervals include some queue maintenance and exclude some
removal work. Waking does not establish when a thread next ran.

Each events row gives the number of completed markers, event, role
and host monotonic ns. B binds, E enters, W wakes, X removes for
another reason, F ends at 51,200 markers. Roles 1/2/3 are requester,
serial and collector. Events include gaps and setup. Replay advances
the queue state through gaps but counts wall time only between the
four timestamps of each batch call. The three phases run from caller
entry to STATUS branch, through encoding and back to caller. For
each phase the four disjoint columns are neither endpoint queued,
requester only, serial only and both. Carried counts use the state
at phase entry. No host ns are subtracted from guest ticks.

## Observations

Across [three captures](paired/) all 38,400 batch calls matched guest
totals, maxima and 25 ms counts separately by generation, arm and
decision. The observer saw 9,970 requester and 4,679 serial enqueue
entries from binding through the last call, all paired with wakeups.
No collector entry, other removal, overlapping endpoint waits or
endpoint already queued at a measured boundary appeared. These counts
include inter-call gaps. The following wall times exclude gaps.

| Arm | Calls under 15 ms | 15 to under 25 ms | At least 25 ms |
|---|---:|---:|---:|
| Plain | 18696 | 480 | 24 |
| Traced | 18693 | 483 | 24 |

For the middle band, accumulated host wall milliseconds follow.
The bins use whole-call guest ticks at 62.5 MHz.

| Arm and phase | Neither | Requester | Serial | Both |
|---|---:|---:|---:|---:|
| Plain request | 34.009 | 5136.226 | 583.135 | 0 |
| Plain handler | 2.571 | 0 | 54.721 | 0 |
| Plain return | 48.065 | 169.718 | 2686.360 | 0 |
| Traced request | 33.034 | 5023.373 | 582.766 | 0 |
| Traced handler | 2.808 | 0 | 126.759 | 0 |
| Traced return | 45.700 | 70.674 | 2691.681 | 0 |

In the traced middle band 99.05% of the 8.577 s host wall overlapped
an endpoint queue interval. Requester waits before the STATUS handler
accounted for 58.57% and serial waits after encoding for 31.38%.
The same two cells together cover 89.76% on the plain arm. The dominant
wait in each direction belongs to the thread initiating that transfer.
This suggests separating pre-syscall work from budget checks at Call
and ReplyRecv entry in a follow-up. These windows straddle those
boundaries. They do not prove a particular kernel branch caused a
delay, explain the difference between arms or exclude host preemption.
The observer changes timing and its overhead falls inside the samples.

All three diagnostic boots passed protocol and missed batch p99
(+19.25%, +18.66%, +295.27%). The clean stock boot passed protocol
and missed direct median rate (+6.96% loss). Keep the production
configuration and strict 30-boot requirement. No new OS gate,
hardware acceptance or formal assurance claim.

## Reproduction

Use the [previous diagnostic procedure](../trace-status-edges/#reproduction)
with e pointing here and the same verified QEMU 10.2.1 header.
Use the following commands from the submitted tree with d a fresh
directory containing qemu-plugin.h, lab the clean launch clone at
base and the [same environment](versions).

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
mkdir "$d/paired"
make GUEST_OS=none qualification-trace-queue-edges-probe SCHED_WORK="$d"
(
    cd "$lab"
    test "$(git rev-parse HEAD)" = "$(cat "$e/base")"
    test -z "$(git status --porcelain)"
    gzip -dc "$e/trial.patch.gz" | git apply -
    for n in edge1 edge2 edge3 restored; do
        f="$d/paired/$n"
        target=test-trace-slices
        if test "$n" = restored; then
            gzip -dc "$e/trial.patch.gz" | git apply -R -
            test -z "$(git status --porcelain)"
            unset AOS_SCHED_PROBE AOS_INTERVAL_OUT AOS_RELEASE_OUT
            target=test-trace-paired
        else
            export AOS_SCHED_PROBE="$d/queue.so" AOS_INTERVAL_OUT="$f.rows" AOS_RELEASE_OUT="$f.events"
        fi
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
        echo "$rc" >"$f.rc"
        gzip -n "$f.log"
        test "$rc" = 0 || exit "$rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
        if test "$n" != restored; then gzip -n "$f.rows" "$f.events"; fi
    done
)
make GUEST_OS=none qualification-trace-queue-edges-replay SCHED_WORK="$d"
unset SCHED_WORK
make GUEST_OS=none qualification-trace-queue-edges-replay qualification-trace-status-edges-replay qualification-trace-unblock-replay
cargo test --locked --offline -p xtask --lib overlapping_queue
cargo test --locked --offline -p xtask --lib private_period_image
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

If interrupted reverse the patch before reusing the lab.
[First attempt](refused/) aborted QEMU, then a [line diagnostic](refused/check/stderr)
rejected absent bindings at the first marker. The earlier binding patch
guarded the root hints with AGENTOS_TRACE_PAIRED. The root build
defines AGENTOS_TRACE_BATCH instead. The corrected lab image uses
that guard. Both failed logs remain excluded from [replay](replay.gz).

The [unit test](unit.gz) covers overlaps and removal types.
Changing edge1.events.gz to [another run](mixed.gz), [duplicating the
first enqueue](duplicate.gz), [reversing its clock](clock.gz) or
[omitting the footer](missing.gz) each failed replay with Make status 2.
[Image exclusion](guard.gz), [earlier replays](regress.gz) and
[host tests](host.gz) passed with 695 focused tests and 184 ignored.
