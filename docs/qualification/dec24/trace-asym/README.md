# Serial scheduling in the paired workload

[Criteria](../../acceptance.md#serial-scheduling-alone-in-the-paired-profile-492) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492)

The [dual-period trial](../trace-dual/README.md) shortened both sides
of the status call. These six new boots changed only the serial
reservation in the paired pressure image. The requester and collector
kept 2 ms per 50 ms, full frames, extra refills, ordered writes,
one signal per generation and the original deadlines. All three
roles keep a nominal 4% share. Short bursts can interrupt a series
of calls more often. Long bursts allow more work before replenishment
but also increase the potential wait for other threads.

The reference is the three [unchanged runs](../trace-short/README.md#measured-costs)
on e96c683987. Each met batch limits and missed at least one direct
limit. The variants here ran on 39e2a55b09, which added only lab
evidence and documentation. The existing CPU sets, concurrent QEMU
jobs, builds and ongoing soak preclude a causal comparison.

Each linked serial log includes raw timings and the profile reported
after successful configuration. Entries are median rate loss / p99
increase in percent. Each must be below 5% / 10% respectively per
boot. Negative numbers favor tracing. Each boot includes 100 pairs.

|Serial budget in µs / boot|Direct publication|64 decisions|Combined|
|---|---:|---:|---:|
|[800/1](800/1.log)|1.93% / -38.51%|15.55% / 7.94%|15.82% / 7.87%|
|[800/2](800/2.log)|-1.86% / 4.87%|20.06% / 8.74%|23.77% / 8.79%|
|[800/3](800/3.log)|9.47% / 1.12%|23.57% / 35.03%|23.83% / 34.99%|
|[4000/1](4000/1.log)|4.63% / 1528.9%|0.97% / 1.32%|0.91% / 1.33%|
|[4000/2](4000/2.log)|0% / -9.27%|0.57% / 2.72%|0.47% / 0.42%|
|[4000/3](4000/3.log)|3.55% / 6.17%|0.9% / 2.42%|0.96% / 3.33%|

All six runs passed protocol and deadline checks. The 800 µs profile
missed batch rate in all three boots, even without shortening the
requester period. The 4 ms profile missed direct p99 in boot one.
Generation 24 spent 2,694,542 of 2,694,837 ticks inside IPC. A
publication-only change cannot eliminate that interval. Neither
profile qualifies. No scheduling change was adopted.

## Reproduce the pilots

Use two disposable checkouts of 39e2a55b09 with the
[qualification lock and SDK](../../runbook.md). Set PROOF to this
directory by absolute path. Use 800 for 20 ms or 4000 for 100 ms.
Host QEMU 10.2.1, Arm virt TCG, one Cortex-A57 and 2 GiB. Start one
series per checkout. Each profile has a stable image hash across its
three runs ([800](800/image.sha256), [4000](4000/image.sha256)).

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH
case "$b" in
  800) cores=16-23 ;;
  4000) cores=24-27 ;;
  *) exit 2 ;;
esac
sha256sum -c "$PROOF/../trace-short/base.inputs"
git apply "$PROOF/$b.patch"
sha256sum -c "$PROOF/$b.inputs"
for i in 1 2 3; do
  timeout -k 20 420 taskset -c "$cores" make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$i.log" 2>&1
  grep -F "[rt] paired serial $b/" "$i.log"
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

## Verifying the pressure schedule

The pilot markers above report configuration in the lab builds. The
current stock test images have a stricter check. The root task counts
successful seL4_TCB_SetSchedParams calls for three distinct roles with
the expected 2 ms per 50 ms context and extra refill configuration.
It reports the counts as a single success marker only after the timed
calls. The [launcher](../../../../xtask/src/cmd_test.rs) requires this
marker once between the batch completion and fault handler messages.
The [campaign reader](../../../../xtask/src/qualification/trace_series.rs)
checks only the serial stream for this marker.
The historical [30-run replay](archive.jsonl) recovered every functional
result and rejected qualification because none reported bindings.
This check trusts the image and serial path. It cannot authenticate
arbitrary logs or demonstrate actual runtime utilization.

Both new test profiles passed scheduling, protocol, loss and deadline
checks. [Batch](batch.log) missed direct rate and p99. [Paired](paired.log)
missed direct p99 despite meeting the batch and combined limits. No
default scheduling parameters or production authority changed. The
[host tests](host.txt) and [xtask suite](xtask.txt) include checks
against forged wrapper text, wrong periods, conflicting profiles,
duplicates and reversed order. The checks apply to test images only.

```sh
set -eu
sha256sum -c "$PROOF/bound.inputs"
cargo test --locked --offline -p xtask
make test-host policy-check
for mode in batch paired; do
  timeout -k 20 500 taskset -c 24-27 make -j4 test-trace-$mode QEMU_TEST_TIMEOUT=300
done
# Expected failure on historical records. Check timings.json for counts.
AOS_TRACE_REPLAY="$PWD/docs/qualification/dec24/trace-rank/series" make qualification-trace-paired
```

## Writer trials at the original pressure settings

Start from the updated test image sources matching [bound.inputs](bound.inputs).
Apply each trial separately. Both keep the post-bind check, alternating
controls, clock, IPC, ordered decisions, one-second bounds and loss
tests. The linked calls and logs below are from QEMU builds.

* The [copy trial](copy/copy.patch) covers the ends of contiguous
  records of 16–32 or 64–128 bytes. Each overlapping store writes
  identical bytes within the acquired free span, before publishing
  the new head. Wrapping and partial writes retain the byte loop.
  [Host boundary tests](copy/host.log) and the [sanitizer run](copy/report.log)
  passed. The [linked calls](copy/calls.txt) show the original nine
  calls to memcpy followed by the variant's seven. The 19 and 75 byte
  calls disappeared. Inline stores can still cost time on this
  strict-alignment target.
* The [event trial](event/event.patch) reserves a line of the form
  P001 through P100 in the paired producer's stream. After validating
  a successful status reply it publishes five bytes including LF.
  The collector expands it to the original line before transmission,
  only under the configured parent identity. Formatting now falls
  inside the paired drain. The [dispatcher test](event/host.txt)
  checks exact bytes through the serial driver including malformed
  fields and different names. This adds a parsing branch to a trusted
  reader. A hostile producer can fabricate its own events as before.
  No new grants, mappings or identifiers cross the boundary.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH
sha256sum -c "$PROOF/bound.inputs"
git apply "$PROOF/$mode/$mode.patch"
sha256sum -c "$PROOF/$mode/inputs"
case "$mode" in
  copy)
    make test-log-ring-host CC=clang
    clang -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -I platform/include tests/platform/test_log_ring.c -o _build/tmp/coverage
    timeout 90 _build/tmp/coverage ;;
  event)
    mkdir -p _build/tmp
    gcc -DAGENTOS_TEST_HOST -DAGENTOS_TRACE_PAIRED -I kernel/agentos-root-task/include tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o _build/tmp/testevent
    timeout 10 _build/tmp/testevent ;;
  *) exit 2 ;;
esac
for i in 1 2 3; do
  timeout -k 20 420 taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf
```

|Writer / boot|Direct publication|64 decisions|Combined|
|---|---:|---:|---:|
|[copy/1](copy/1.log)|7.82% / 4.57%|1.01% / 2.95%|0.96% / 2.92%|
|[copy/2](copy/2.log)|-0.28% / 1528.65%|1.24% / -0.36%|5.69% / -0.63%|
|[copy/3](copy/3.log)|4.54% / 5.66%|1.04% / 1.18%|1% / 1.07%|
|[event/1](event/1.log)|-1.89% / 3529.81%|1.03% / -0.96%|1.08% / -0.22%|
|[event/2](event/2.log)|4.65% / 711.24%|2.24% / 2.06%|2.47% / 33.01%|
|[event/3](event/3.log)|-3.81% / -97.05%|0.85% / -1.62%|0.82% / -1.32%|

All six boots met the protocol and deadline requirements. Only the
third run of each variant met every cost target. In event boot one
the traced p99 request spent 2,774,680 of 2,774,952 ticks in IPC.
In event boot two it spent 2,992,682 of 3,000,983 ticks after return.
These include scheduling delays, so attributing this duration to
copying five bytes would be misleading. Neither writer is enabled.
See [copy image hashes](copy/copy.sha256) and [event image hashes](event/event.sha256).

## Negative QEMU check

The [drift injection](drift.patch) sets only the PL011 reservation to
4 ms per 100 ms and keeps the stock check. The [real boot](drift.log)
completed all 100 ordered batches, omitted the binding receipt and
failed with missing scheduling evidence ([Make status](drift.rc),
[image](drift.sha256)). Apply only in a separate disposable checkout
of the updated sources.

```sh
set -eu
sha256sum -c "$PROOF/bound.inputs"
git apply "$PROOF/drift.patch"
rc=0
timeout -k 20 500 taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >drift.log 2>&1 || rc=$?
test "$rc" = 2
grep -Fx '[child-spawn-parent] OK: 100 ordered batches of 64 status outcomes' drift.log
grep -Fx 'FAIL [board=qemu_virt_aarch64]: missing, conflicting or misplaced pressure scheduling evidence' drift.log
```

## Regression

The [full QEMU gate](gate.txt) exited zero with 45 passing board checks,
including [two-guest routing and reconciliation](network.txt).
The [ordinary child-spawn run](default.json) peaked at 61,896,302 ticks
(990.34 ms) on an untraced call in generation 32. Of those, 61,890,560
elapsed between IPC return and the final timestamp. This leaves under
10 ms of deadline margin. The ordinary gate covers functional behavior.
The separate tracing cost gate remains open.

```sh
timeout -k 30 3600 taskset -c 16-23 make gate QEMU_TEST_SSH_PORT=12941 QEMU_TEST_TIMEOUT=300
```
