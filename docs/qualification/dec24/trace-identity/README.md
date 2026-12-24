# Which threads enter the release queue?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#identify-scheduling-participants-492) ·
[Host trust](../../../TCB.md#test-only-scheduler-attribution) ·
[Previous observation](../trace-scheduler/README.md)

## Measurement

Use the same single-vCPU AArch64 diagnostic baseline as the previous
scheduler trial. [Root markers](bind.patch) around TCB scheduling
setup identify the requester, serial service and log drain. The
[host plugin](probe.c) reads x1 at schedContext_bindTCB during these
three windows and compares x0 at tcbReleaseEnqueue during each probe
interval. The three bindings must be nonzero, distinct and complete
before measurement. The plugin retains the values only in memory.

For the [pinned SDK kernel](../trace-scheduler/kernel.sha256),
the instruction at 0xffc001a5d4 copies x1 to x14 and the instruction
at 0xffc001a5e4 stores x0 at offset 0x3a0 from x14. At 0xffc001a320
the first enqueue instruction reads that same offset from x0.
[The disassembly](entry.txt) records the actual code used.
Upstream [binding](https://github.com/seL4/seL4/blob/master/src/object/schedcontext.c)
and [enqueue](https://github.com/seL4/seL4/blob/master/src/object/tcb.c)
signatures explain the argument ordering. A different binary needs
fresh inspection. The [QEMU register API](https://github.com/qemu/qemu/blob/v10.2.1/include/qemu/qemu-plugin.h)
requires register access on the two callbacks.

The first five CSV fields keep the earlier interval type, enqueue, idle,
interrupt and end-timeslice counts. The remaining columns count enqueues
for requester, serial, log drain and all other TCBs. The
[reader](../../../../xtask/tests/trace_scheduler.rs) checks each sum,
replays the original functional verdict and deadline, and maps execution
order back to the plain and traced samples by generation parity. Long
means at least 1,562,500 ticks at 62.5 MHz. One interval may contain
several distinct roles or repeated entries by one thread. The results
count intervals containing each role. An enqueue says which TCB went
onto the queue. It does not measure time charged to that TCB or identify
the cause of a delay. The probe perturbs execution and has host-level
authority. Do not use these images to certify performance.

## Reproduce

Use the [baseline setup](../trace-scheduler/README.md) with source
0680deddd6 and the pinned header. Start from an unpatched baseline
and an empty private SCHED_WORK containing only qemu-plugin.h.
PROOF points to this directory in the current checkout. Run the Make
probe and replay targets in that checkout.

```sh
set -eu
ulimit -c 0
export SCHED_WORK SEL4_SDK
make qualification-trace-identity-probe
(
  cd "$BASELINE"
  git apply "$PROOF/../trace-scheduler/probe.patch" \
            "$PROOF/../trace-scheduler/paired-root.patch" "$PROOF/bind.patch"
  export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
  for i in 1 2 3
  do
    export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"
    timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/$i.log" 2>&1
  done
)
make qualification-trace-identity-replay
cargo test --locked --offline -p xtask --test trace_scheduler
```

Two early attempts omitted paired-root.patch. The first diagnostic
aborted before collecting intervals. The second exited 81 at the
missing binding check. The corrected pilot completed 400 intervals.
The final series used a rebuilt plugin and new output files.

## Results on madmax, December 24

All three fresh boots passed the protocol checks. [Hashes](capture.sha256)
bind the plugin, full logs, CSVs and common image. The trimmed serial
records and counts are retained for [boot one](1.txt) ([CSV](1.csv)),
[boot two](2.txt) ([CSV](2.csv)) and [boot three](3.txt) ([CSV](3.csv)).
The [replay output](attribution.json) indexes boot, mode in the order
below, short then long, and finally interval count, requester, serial,
drain, other and no enqueue. This table sums only long intervals.

|Mode|Long out of 300|Requester|Serial|Drain|Other|No enqueue|
|---|---:|---:|---:|---:|---:|---:|
|Plain individual|5|5|0|0|4|0|
|Published individual|10|10|0|0|6|0|
|Plain batch|297|283|35|0|66|0|
|Traced batch|299|299|20|0|68|0|

The requester entered the queue during 155 of 585 short individual
intervals too. Enqueue alone cannot explain long intervals. No drain
enqueue was observed in these windows. A drain may run later. In
particular the individual measurement excludes the shared wakeup.
Changing collector authority or moving the wakeup again lacks support
from this measurement.

[Host checks](host.txt) include replay against the trimmed logs and a
negative case with a missing role count. Replay of the earlier four
kernel counters also reproduced the prior scheduler.json byte for byte.
These results cover emulator diagnosis only.

## Requester scheduling trial

In a second disposable checkout at the same baseline, use only the
paired root build flag and [eight extra refills on the requester](parent.patch).
Serial and drain retain the maximum. All three retain 2 ms per 50 ms,
their original object sizes and priorities. No markers or plugin load
in these runs. Start with a fresh output directory.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/../trace-scheduler/paired-root.patch" "$PROOF/parent.patch"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/parent-$i.log" 2>&1
done
```

The pilots ran sequentially on a shared machine during the Arm soak.
The first also overlapped the instrumented campaign. Host load and
ordering may affect the results. Compare each boot to the existing
limits independently. Slower plain calls can mask trace cost.

[Timing records and image hashes](pilots.jsonl) show all three boots
passed functional checks. Maximum observed request-to-drain time was
449.833 ms. The individual cost limits passed only on boot one. Batch
and combined limits passed only on boot three. No boot passed all limits.

|Boot|Individual median rate loss|Batch median rate loss|Batch p99 increase|
|---|---:|---:|---:|
|1|2.09%|39.96%|1.39%|
|2|6.33%|1.62%|48.50%|
|3|6.82%|−72.89%|−0.09%|

The large swing in batch rate argues against selecting this configuration.
Keep the original profile and the prior 30-boot failures. A useful next
comparison would vary requester period alone at the same CPU share
and original refill capacity, keeping the serial and drain periods fixed.
