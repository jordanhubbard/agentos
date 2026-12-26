# Serial status IPC on Arm MCS

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](../../acceptance.md#one-word-serial-status-requests-492) ·
[Full-frame controls](../trace-adjacent/README.md)

The [lab transport](status.patch) gives status requests a distinct
message label, 0x5302. It sends a single zero-extended slot word.
The driver rejects excess words, caps and high slot bits. It rebuilds
the ordinary request and uses the original badge and slot dispatcher.
The three reply words contain the same five 32-bit fields plus their
logical byte length. The label carries the dispatcher result.
The service still accepts full legacy messages, owns the UART and IRQ,
and runs on its original scheduling context. No authority changes.
The extra decoding branch is private to the disposable build.

In each boot the requester compares all 20 status bytes with a legacy
call and checks malformed lengths, high slot bits and zero padding.
Each batch includes four actual denied queries to the collector's
slot. The [additional parity boot](parity.log) used [a second patch](parity.patch)
after all timing rows were printed. It observed at least 100 transmitted
bytes, compared both status forms again, and sent a valid legacy close
frame under the new label. The driver rejected it. The slot remained
open with unchanged counters. A subsequent denial returned no stale
counter data.

## Six uninstrumented pilots

Each row contains 100 pairs. Direct medians are plain / traced in
62.5 MHz guest ticks. The last four columns show register-only median
rate loss / p99 increase in percent. Require less than 5% / 10% in
each applicable column. The two image series ran concurrently on the
same host as the soak. The saved controls came from earlier runs on
the same respective CPU sets. These observations cannot establish
a causal difference between images.

|Profile / boot|Full medians|Short medians|Direct|Batch|Sum|Window|
|---|---:|---:|---:|---:|---:|---:|
|[paired/1](paired/1.log)|4461.5 / 4679.0|5162.0 / 5504.5|6.22% / 0.03%|1.25% / 6.98%|0.9% / 49.96%|—|
|[paired/2](paired/2.log)|4570.0 / 4734.5|5326.5 / 5641.5|5.58% / 6.03%|0.74% / 0.76%|0.8% / 0.7%|—|
|[paired/3](paired/3.log)|4592.0 / 4755.0|5330.5 / 5421.5|1.68% / 1.62%|0.96% / 1.83%|0.99% / 1.83%|—|
|[adjacent/1](adjacent/1.log)|4987.0 / 5436.5|4968.5 / 5327.0|6.73% / 3.22%|0.98% / 2.45%|0.98% / -28.65%|0.98% / -28.65%|
|[adjacent/2](adjacent/2.log)|4740.0 / 5406.5|4716.0 / 5120.5|7.9% / 450.54%|0.9% / 2.14%|0.99% / 2.13%|0.99% / 2.13%|
|[adjacent/3](adjacent/3.log)|4826.5 / 5084.5|4971.5 / 5326.0|6.66% / -2.39%|1.02% / 1.19%|1.06% / 1.64%|1.06% / 1.64%|

All six passed protocol checks. Only paired boot three passed every
cost limit. The paired plain median was higher than its full-frame
counterpart in all three comparisons. The [numeric report](measurements.jsonl)
includes absolute timings for all modes. Neither profile warrants
a 30-boot repeat. The [reader](../../../../xtask/src/qualification/trace_series.rs)
excludes marked lab runs from ordinary campaigns. This assumes a trusted
harness and intact logs. The [regression tests](../../../../xtask/src/qualification/trace_register.rs)
recompute every table row and check the launcher output against the
guest timings.

## Kernel path observations

Two extra paired boots bracketed just the direct call with HINTs.
A [host plugin](probe/probe.c) recorded entry into the two fast handlers,
return via ERET or the last executed address before the handler's slow
branch. The code addresses are specific to the [kernel digest](../trace-scheduler/kernel.sha256)
and [linked instructions](probe/kernel.txt). Instrumentation perturbs
timing. These runs provide path evidence only.

|Wire|Direct windows|One Call and one ReplyRecv|Windows with extra calls|Total Call entries|Fast returns|
|---|---:|---:|---:|---:|---:|
|[Full](probe/full.log) · [events](probe/full.csv)|200|143|57|297|0|
|[Short](probe/compact.log) · [events](probe/compact.csv)|200|155|45|291|0|

Each window had one ReplyRecv. Extra calls can come from other threads
during preemption. The observer records no thread identities, so only
the single-call windows are used for direct attribution. In all 143
single-call full-frame windows the fallback predecessors were
0xffc0010a44 and 0xffc0010d84, at the early message checks. In all 155
single-call short windows the predecessors moved to 0xffc0010b58
and 0xffc0010eb8. The first branches on the receiving thread's
non-null scheduling context. The second tests the reply stack head.
These match the pinned seL4 [MCS call checks](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/fastpath/fastpath.c#L136-L145)
and [reply checks](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/fastpath/fastpath.c#L280-L289).
Each run also recorded two calls in multi-call windows that fell back
at 0xffc0010ac8. None reached either fast return.

Retain the original transport. The [root task](../../../../kernel/agentos-root-task/src/main.c)
binds a separate scheduling context to the serial driver. A passive
receiver would change who pays for the call and how the IRQ is serviced.
Any proposal for a separate passive status responder must first account
for donor exhaustion, reply lifetime, snapshot freshness and invalidation
on close. This result gives no authority to remove the driver's budget.

## Reproduction

Use the [lab setup](../../runbook.md), QEMU 10.2.1 TCG, Arm virt,
one Cortex-A57, 2 GiB and the SDK v0.8.0 release kernel. Set PROOF to
the absolute path of this directory. Start each variant in an independent
disposable checkout at 98ce8d4499. For the compact probe use the current
checkout instead to match its host reader hash. This difference affects
campaign replay only. For the uninstrumented series select mode=paired
or adjacent. Select parity for the additional negative boot.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH
git apply "$PROOF/status.patch"
case "$mode" in
  paired) cores=16-23; count=3 ;;
  adjacent) cores=24-27; count=3 ;;
  parity)
    git apply "$PROOF/parity.patch"
    sha256sum -c "$PROOF/parity.inputs"
    mode=paired; cores=16-23; count=1 ;;
  *) exit 2 ;;
esac
if test "$count" = 3; then sha256sum -c "$PROOF/$mode/inputs.sha256"; fi
for i in $(seq 1 "$count"); do
  timeout -k 20 500 taskset -c "$cores" make -j4 "test-trace-$mode" QEMU_TEST_TIMEOUT=300 >"$i.log" 2>&1
  grep -Fx '[child-spawn-parent] lab status register v1 verified' "$i.log"
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

For each probe set mode=full or compact and place the matching QEMU
plugin header in a new private SCHED_WORK directory. The plugin runs
with QEMU's host privileges. Use only on disposable public test inputs,
disable core dumps, and never attach it to a live tenant. It inspects
instruction bytes and code addresses. It does not request registers
or data-memory callbacks. HINTs are spoofable.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_BATCH
(cd "$SEL4_SDK" && sha256sum --strict -c "$PROOF/../trace-scheduler/kernel.sha256")
(cd "$SCHED_WORK" && sha256sum --strict -c "$PROOF/../trace-scheduler/header.sha256")
cc -Wall -Wextra -Werror -shared -fPIC -I"$SCHED_WORK" $(pkg-config --cflags glib-2.0) "$PROOF/probe/probe.c" -o "$SCHED_WORK/probe.so"
case "$mode" in
  full) cores=16-23 ;;
  compact) cores=24-27; git apply "$PROOF/status.patch" ;;
  *) exit 2 ;;
esac
git apply "$PROOF/probe/$mode.patch"
sha256sum -c "$PROOF/probe/$mode.inputs"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" AOS_SCHED_OUT="$SCHED_WORK/$mode.csv"
timeout -k 20 480 taskset -c "$cores" make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

Run these checks on the updated tree without lab patches. [Host
checks](host.txt) and [xtask tests](xtask.txt) passed, with nine
ignored tests. The original default OS image did not change.

```sh
cargo test --locked --offline -p xtask --lib trace_register -- --nocapture
cargo test --locked --offline -p xtask
make test-host policy-check
```

Negative [paired](paired/rejected.json) and [adjacent](adjacent/rejected.json)
replays retained only the first three rows per report. For each mode,
copy its three logs into an empty directory, add corresponding 1.rc,
2.rc and 3.rc containing the observed zero exit codes and set
AOS_TRACE_REPLAY to its absolute path when running the matching
qualification target. The other 27 slots are intentionally empty.
All six populated rows explicitly rejected the lab transport.
