# Budget admission inside batch STATUS calls

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch commit](base) · [Toolchain](versions)

## Scope

The [queue study](../trace-queue-edges/) found long waits on the
requester before STATUS handling and on serial after reply encoding.
The [earlier budget probe](../../dec28/trace-kernel-clock/) covered
individual requests. This [plugin extension](budget.patch.gz) checks
each batch Call and ReplyRecv on the same diagnostic image used by
the queue study. It runs with full emulator access on a single Arm
virt TCG vCPU in an isolated lab. No new guest authority or IPC fields.
Use only with trusted lab guests and the pinned kernel.

One requester, one serial service and one collector retain active MCS
reservations 4/100, 0.8/20 and 2/50 ms, zero flags and 56 extra refills
each. The pressure test alternates arms across 100 generations and
checks direct publication, 64 batch decisions per arm including four
denials, ordered delivery and one second through drain. Budget
observations cover only batch calls.

## Event contract

The [kernel instructions](sites.gz) come from seL4 e60776ac.
The observer retains the previous TCB binding checks and requires
distinct scheduling contexts at schedContext_bindTCB. Alongside the
[release events](../trace-queue-edges/#measurement-boundary) it emits

* S at 0xffc0010a24 for requester Call or 0xffc0010d60 for serial
  ReplyRecv. The kernel has loaded the current TCB in x7 or x6.
* R at 0xffc001f308 for a budget charge, A at 0xffc001f344 for
  admission. Extra columns are kernel counter, consumed ticks and
  head budget sampled at 0xffc001f2dc. The observer checks the syscall
  number, domain time and current scheduling context. Both observer
  and reader require at least 1250 remaining ticks without underflow
  for admission. Denied application requests still require kernel
  admission.
* T at 0xffc001c590 in doReplyTransfer with serial as sender and
  requester as recipient. Require exactly one matching transfer after
  admission and before the end of the return phase. No message data or
  kernel pointers are exported.

The reader verifies kernel ticks against the enclosing guest phases.
It partitions host monotonic wall time for each initiating thread's
queue intervals before first S, from first S through A, and after A
to the next guest marker. The middle column includes retries. There
can be no queue time inside an individual S to R/A check. The three
columns must sum to that endpoint's observed queue time in that
phase, including any overlap with the other endpoint. All original
queue, marker, guest totals and image checks still apply.

## Reproduction

Use a private lab as in [queue-edges](../trace-queue-edges/#reproduction).
Use the same launch revision, SDK, environment, verified QEMU header
and fresh directories. Set e to this directory in the reporting checkout,
d to the private output directory with qemu-plugin.h, and lab to the
clean launch clone. Bash commands follow.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
mkdir "$d/paired"
make GUEST_OS=none qualification-trace-budget-edges-probe SCHED_WORK="$d"
(
    cd "$lab"
    test "$(git rev-parse HEAD)" = "$(cat "$e/base")"
    test -z "$(git status --porcelain)"
    patch="$e/../trace-queue-edges/trial.patch.gz"
    gzip -dc "$patch" | git apply -
    for n in edge1 edge2 edge3 restored; do
        f="$d/paired/$n"
        target=test-trace-slices
        if test "$n" = restored; then
            gzip -dc "$patch" | git apply -R -
            test -z "$(git status --porcelain)"
            unset AOS_SCHED_PROBE AOS_INTERVAL_OUT AOS_RELEASE_OUT
            target=test-trace-paired
        else
            export AOS_SCHED_PROBE="$d/budget.so" AOS_INTERVAL_OUT="$f.rows" AOS_RELEASE_OUT="$f.events"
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
make GUEST_OS=none qualification-trace-budget-edges-replay SCHED_WORK="$d"
unset SCHED_WORK
make GUEST_OS=none qualification-trace-budget-edges-replay qualification-trace-queue-edges-replay qualification-trace-status-edges-replay qualification-trace-unblock-replay
cargo test --locked --offline -p xtask --lib status_edges::queue::budget::
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

Reverse the patch before reusing an interrupted lab. The host observer
samples kernel registers and adds callbacks inside the measured
intervals. It may change scheduling. No physical or formal claims.

## Results

[Replay](replay-final.gz) verified 38,400 batch calls and matching
transfers across [three boots](paired/). The following table groups
whole-call guest durations at 62.5 MHz. Counts are requests with one
or more retries / total kernel rejections on that side. Queued times
are host wall milliseconds from first entry to admission, restricted
to the initiating endpoint on that side.

| Arm | Duration ms | Calls | Call retries | Queued ms | ReplyRecv retries | Queued ms |
|---|---|---:|---:|---:|---:|---:|
| Plain | <15 | 18672 | 1253 / 1554 | 1715.820 | 511 / 897 | 537.161 |
| Plain | 15 to <25 | 501 | 302 / 422 | 5235.942 | 181 / 617 | 2845.478 |
| Plain | ≥25 | 27 | 20 / 30 | 747.317 | 4 / 25 | 126.991 |
| Traced | <15 | 18695 | 1074 / 1301 | 1483.719 | 603 / 1122 | 661.112 |
| Traced | 15 to <25 | 480 | 296 / 400 | 5233.043 | 170 / 656 | 2775.532 |
| Traced | ≥25 | 25 | 11 / 13 | 385.760 | 12 / 55 | 425.863 |

No sender queue overlap preceded entry. After admission only the plain
under-15 ms return group had any, 14,705 ns in total. Both ends can
retry the same call. The table excludes other threads and time outside
the release queue.

After the first replay we grouped each retry interval by its latest
rejected balance. The three bins are overdrawn, exactly zero and
positive but below the 1250-tick minimum. In the traced middle band
359 of 400 requester refusals had positive credit. They preceded
4.925 s of 5.233 s queued (94.12%). For serial, 383 of 656 preceded
1.811 s of 2.776 s (65.25%). Corresponding plain percentages were
94.29% and 72.84%. This points to remaining usable head budget at
kernel entry as a design constraint on both arms. It does not show
that the rejected remainder would suffice for safe execution or that
changing the kernel guard would be appropriate. Keep the kernel
unchanged. Compare refill head size and consumption at successful
and rejected checks before sizing another user-space reservation.

Protocol passed in all four runs. Diagnostic batch p99 grew by 27.69%,
30.04% and 64.38%. Restored stock missed batch p99 (+23.10%).
No adjusted cost, production change, OS gate or 30-boot claim.

## Checks

Replay rejected an [exchanged stream](swap.gz), a [wrong initiating
role](role.gz), a [charge relabelled as admission](branch.gz), a
[kernel tick outside the caller phase](counter.gz), and a [missing
transfer](transfer.gz). Each returned Make status 2. These mutations
were applied separately to edge1.events.gz using edge2 for the exchange,
the first S, R and A for the field changes and marker 3 for the transfer.
[Guard](guard.gz) rejected the private image. [Prior replays](regress.gz)
passed. The initial [unit test](unit.gz), [host tests](host.gz) and
[replay](replay.gz) predate the balance breakdown.

## First budget checks

A second exploratory [replay](replay-head.gz) separates the first
check per endpoint and call across all durations. This avoids giving
extra weight to calls with multiple retries. Each cell below is the
range across the three per-boot nearest-rank p50s in kernel ticks.
The head is the available refill amount before subtracting consumed
ticks. The two columns are independent ranks and cannot be subtracted
to reconstruct any individual check.

| Arm and side | First decision | Head amount | Consumed |
|---|---|---:|---:|
| Plain Call | rejected | 1694–1772 | 785–813 |
| Plain Call | admitted | 10676–12211 | 762–798 |
| Traced Call | rejected | 1667–1687 | 777–806 |
| Traced Call | admitted | 12345–14933 | 763–787 |
| Plain ReplyRecv | rejected | 1714–2005 | 803–1160 |
| Plain ReplyRecv | admitted | 21464–22554 | 769–783 |
| Traced ReplyRecv | rejected | 1771–1929 | 784–972 |
| Traced ReplyRecv | admitted | 19755–20902 | 771–775 |

The requester consumed similar median amounts in both groups while
rejected checks had much smaller head refills. Rejection depends on
both quantities by construction. This motivates measuring refill
fragmentation at fixed reservations. The [earlier eight-refill
trial](../../dec28/trace-kernel-clock/) failed ordinary timing at
different periods, so fewer retries alone cannot justify promotion.
FIRST_CHECK fields are boot, arm (0 plain, 1 traced), side (0 Call,
1 ReplyRecv), decision (0 rejected, 1 admitted) and JSON with count
and nearest-rank p50 and p99 for each field.

The [focused suite](focused.gz) tests boundary arithmetic, event order,
queue attribution and rank selection. The ignored replay ran separately.
Final [host suite](host-head.gz) passed with 698 focused tests and 185 ignored.
