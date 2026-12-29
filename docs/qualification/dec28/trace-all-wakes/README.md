# Repeated requester releases during one Call budget retry

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and base](versions) ·
[Probe build](probe.log) · [Launches](launches) · [Raw evidence](paired/)

The [ordinary requester trial](../trace-requester-cross/) missed direct
limits even when its timestamps ended at IPC return. That interval also
contains requester preparation, kernel scheduling, the driver, reply
and decoding. The [first-wake observer](../trace-retry-clock/) could
include later eligibility waits in the time after a wake.

## Measurement contract

The host [extension](probe.patch) keeps the original budget checks,
enqueues and first-wake timestamps. After the last retry interval it
writes a count and the extra pairs of due and observed wake clocks in
execution order. Each call is limited to 256 failed checks and 256 extra
releases. An overflow aborts the observer. No message payload, TCB
pointer, or new authority is supplied to another sandbox. The observer
can inspect emulator state. The Linux host, pinned QEMU plugin interface,
pinned seL4 binary and local logs are trusted.

The [reader](../../../../xtask/src/qualification/trace_kernel_clock.rs)
assigns each extra pair to its failed check using that check's wake count.
It partitions time starting at the preceding wake. Count until eligibility
only when due is later than that start. Count remaining ticks through the
wake as lag. Retain the interval after the final wake separately. No
release leaves the interval unclassified. Each call must conserve its
original retry ticks. The later field reports subsets already included
in the two totals. These are sampled kernel clocks. Queue insertion time,
CPU residency and host descheduling cannot be recovered from them.

Each of six Arm virt diagnostic boots has 100 plain and 100 traced direct
requests with guest and kernel timestamps at 62.5 MHz. Base uses 2/50 ms
and 56 extra refills. Cross uses 1.6/40 ms and eight extra refills on the
requester. Serial and collector keep 2/50 ms and 56 extra records.
Replay checks all 30 mismatches of kernel and guest streams and rejects
both image identities for ordinary qualification even after removal of
guest clock records. These runs are separate from the 30-boot gate.

## Reproduction

    make GUEST_OS=none qualification-trace-all-wakes-replay
    make GUEST_OS=none qualification-trace-retry-clock-replay qualification-trace-request20-replay qualification-trace-dual-eight-replay qualification-trace-kernel-clock-replay
    cargo test --locked --offline -p xtask --lib
    cargo fmt -p xtask -- --check
    make test-host BUILD_TMP_DIR="$(mktemp -d)"

For new measurements use a disposable initialized checkout with the
[matching SDK and QEMU header](../trace-dual-eight/#reproduction) and
the same Arm QEMU host prerequisites. Set MICROKIT_SDK and QEMU_HEADER.
Keep host CPU affinity available. Run from the repository root.
New image digests require separate review.

```sh
set -eu
export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp
unset AOS_TRACE_BATCH
scratch=$(mktemp -d)
w="$scratch/results"
d="$PWD/docs/qualification/dec28"
mkdir -p "$w/paired"
cp "$d/trace-all-wakes/order.txt" "$w/"
cp "$QEMU_HEADER" "$scratch/qemu-plugin.h"
gzip -dc "$d/trace-kernel-clock/run.patch.gz" > "$scratch/run.patch"
gzip -dc "$d/trace-requester-cross/cross.patch.gz" > "$scratch/cross.patch"
export SCHED_WORK="$scratch" AOS_SCHED_PROBE="$scratch/probe.so"
make GUEST_OS=none qualification-trace-all-wakes-probe >"$w/probe.log" 2>&1
cross=0
restore_clock() {
 if test "$cross" = 1; then git apply -R "$scratch/cross.patch";fi
 git apply -R "$scratch/run.patch"
}
git apply "$scratch/run.patch"
trap restore_clock EXIT
for n in $(cat "$w/order.txt");do
 case "$n" in
 cross-1|cross-3) git apply "$scratch/cross.patch";cross=1 ;;
 base-2) git apply -R "$scratch/cross.patch";cross=0 ;;
 esac
 export AOS_SCHED_OUT="$scratch/$n.csv"
 echo "$n $(date -u +%FT%TZ)"|tee -a "$w/launches"
 rc=0; timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$scratch/$n.log" 2>&1 || rc=$?
 echo "$rc" >"$w/paired/$n.rc";gzip -nc "$scratch/$n.log" >"$w/paired/$n.log.gz"
 sha256sum _build/qemu_virt_aarch64/agentos.img >"$w/paired/$n.sha256"
 cp "$AOS_SCHED_OUT" "$w/paired/"
 (cd "$w/paired" && sha256sum "$n.csv" >"$n.csv.sha256")
 test "$rc" = 0 && test "$(wc -l < "$AOS_SCHED_OUT")" = 200 || exit 1
done
restore_clock;trap - EXIT
unset SCHED_WORK AOS_SCHED_PROBE AOS_SCHED_OUT
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$scratch/restore.log" 2>&1
gzip -nc "$scratch/restore.log" >"$w/restore.gz"
sha256sum -c "$d/trace-requester-cross/paired/stock-1.sha256"
```

## What the six boots show

[Replay](replay.gz) matched all 1,200 direct observations. Of 133
retried calls, 12 took at least 25 ms between first and accepted
budget checks. The first releases alone accounted for at least 25 ms
in 11 of those calls. Including subsequent releases raised that count
to 12. Eleven extra wakes across the campaign moved 793,137 ticks
into the time before eligibility and 27,331 into wake lag.

| Boot | Retried calls | At least 25 ms | Extra wakes | Later due ticks | Later lag ticks |
|---|---:|---:|---:|---:|---:|
| base-1 | 28 | 2 | 2 | 38043 | 9115 |
| base-2 | 31 | 2 | 0 | 0 | 0 |
| base-3 | 45 | 4 | 6 | 153383 | 10260 |
| cross-1 | 6 | 1 | 0 | 0 | 0 |
| cross-2 | 12 | 2 | 2 | 597090 | 7587 |
| cross-3 | 11 | 1 | 1 | 4621 | 369 |

For traced generation 18 in cross-2 the retry consumed 1,598,961 ticks.
The second release accounted for 592,325 ticks before eligibility plus
7,196 ticks of lag. Only 2,683 ticks remained after that wake.

RETRY_RANKS recomputes both arms from the same direct samples, removing
first eligibility intervals, all eligibility intervals or all requester
retry time. The 99th percentile is picked again after each subtraction.
Even removing all retries leaves five of six diagnostic boots outside
direct limits. This arithmetic cannot predict a different schedule.
The controller should keep stock. The [restored run](restore.gz)
passed protocol checks and matched the stock image digest.

The [library run](lib.gz) passed 647 tests with 96 ignored, including
checks for truncated, reordered, oversized and out-of-interval data
in the passing suite. [Historical replays and policy](regression.gz)
and [host tests](host.gz) passed. Logs with rc companions retain exit
codes. The rebuild for restoration overlapped host and replay checks.

## Launcher fault and regression

[Issue 733](https://github.com/jordanhubbard/agentos/issues/733).
The [first base-3 attempt](failure/base-3.log.gz) stopped before QEMU
started when /tmp exhausted its 1,048,576 inodes. Free space was 27 GiB.
By the [next check](failure/after-recovery) some inodes were available.
The launch list includes the failed attempt. After adding a fallback
the harness reapplied the same diagnostic patches and resumed at base-3
with a new log. The first four captures were retained.

Both launcher paths now retry private socket directory creation under
/var/tmp only on StorageFull. [ENOSPC](ENOSPC.log) shows mode 0700,
a real socket bind and directory removal. [Permission denial](EACCES.log)
intentionally failed with exit 101 without attempting another directory.

For the focused checks use the test executable printed by the library
command as BIN. Use a Linux lab with strace syscall injection. For the
separate [QEMU run](socket2.gz) check the [actual syscall order](mkdir2.log).
The second mkdir in this long checkout creates the short socket directory.
Recheck that ordinal before injecting on another host. No filesystem
needs to be filled or cleaned to repeat the test.

    strace -f -qq -e trace=mkdir,bind,rmdir,unlinkat -e inject=mkdir:error=ENOSPC:when=1 "$BIN" --exact cmd_test::private_console_socket_lifetime
    strace -f -qq -e trace=mkdir,bind,rmdir,unlinkat -e inject=mkdir:error=EACCES:when=1 "$BIN" --exact cmd_test::private_console_socket_lifetime
    AOS_TRACE_BATCH=2 timeout -k 10 430 taskset -c 16-23 strace -qq -e trace=mkdir,unlinkat -e inject=mkdir:error=ENOSPC:when=2 _build/cargo/debug/xtask qemu-test --board qemu_virt_aarch64 --guest-os none --assert-child-spawn --timeout-secs 300
