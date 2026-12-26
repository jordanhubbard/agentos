# Host scheduling and seL4 replenishment under paired load (#492)

Three Linux QEMU 10.2.1 TCG boots ran the same instrumented Arm virt
image (one vCPU, release SDK 0.8.0). Each completed 100 generations
with two direct calls then two ordered batches of 64. Odd generations
run traced first in each pair. [Replay](../../../../xtask/tests/trace_wait/thread.rs)
joins the [report](report.json) to the captured serial clocks and
plugin streams. Times are ns, with 16 ns per guest tick.

|Mode|Guest intervals ≥25 ms out of 300|Of those with requester wait ≥25 ms|Serial wait ≥25 ms|Linux runnable delay ≥25 ms|
|---|---:|---:|---:|---:|
|Direct plain|5|5|0|0|
|Direct traced|14|14|0|0|
|Batch plain|275|213|74|0|
|Batch traced|280|279|16|0|

Every long interval had an idle event and at least 25 ms estimated
off CPU. The largest Linux runnable delay anywhere in those three
boots was 6.65 ms rounded up. This points to requester replenishment
under the 2 ms per 50 ms scheduling contract for the direct tail.
The measurements cannot attribute all elapsed time to one cause.
They include observer overhead and do not establish release costs.
Keep #492 open and retain the ordinary gate and authority boundaries.

The plugin reads per-thread Linux schedstat delay, context switch
counts and thread CPU time around the existing wall-clock samples.
Estimated off CPU is wall minus CPU floored at zero. Sleeping in
QEMU can coincide with seL4 idle and release queue residence. Counts
describe the same window and cannot be added. Waits match enqueue
and wake of requester, serial and collector respectively within a
single window. Other threads share role 4. The p99 uses the second
largest guest duration in each group. Its longest wait gives role,
start and end relative to the opening marker.

The wall bracket includes the guest clock reads. Four ordinary
windows had at least 1 ms excess around the edges. For example boot 1
window 166 entered the release queue before the first clock read.
The replay uses guest duration for classification. Direct return
marks the point after the reply clock read. Batch return follows
validation of the last reply.

The separate control slept 25 ms inside the second return callback.
The marker appeared at 25.079 ms, then the requester queued and woke
near 601 ms. Estimated off CPU reached 600.62 ms with zero recorded
run queue delay. This verifies sensitivity to sleep. The later wait
precludes treating that entire interval as injected delay. The control
came from a separate build with a different image and Cargo.lock.
Compare inputs and pause.inputs. Only the latter probe source includes
the optional pause block, compiled out by default.

## Reproduction

Run the archived positive and negative checks from the unpatched tree.

```sh
cargo test --offline --locked -p xtask --test trace_wait thread::replay_thread_clocks
```

Use a disposable clean copy with the [scheduler prerequisites](../trace-scheduler/README.md)
and pinned SDK. The plugin runs with full emulator process privileges.
Use only the lab image and private host output directory. The marker
excludes these boots from the ordinary cost reader.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_PAIRED AOS_TRACE_BATCH
export SCHED_WORK=$(mktemp -d /var/tmp/preempt.XXXXXXXX)
curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$SCHED_WORK/qemu-plugin.h"
git apply docs/qualification/dec24/trace-preempt/markers.patch
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
make qualification-trace-thread-probe
for i in 1 2 3 control
do
  cores=20-23
  if test "$i" = control
  then
    make qualification-trace-pause-probe
    cores=24-27
  fi
  export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"
  rc=0
  timeout -k 15 420 taskset -c "$cores" make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$i.log" 2>&1 || rc=$?
  echo "$rc" >"$SCHED_WORK/$i.rc"
  test "$rc" = 0
  gzip -nc "$AOS_SCHED_OUT" >"$AOS_SCHED_OUT.gz"
done
```

[Host checks](checks.txt) summarize make test-host and the locked
offline xtask suite. No shipping image change or hardware qualification.
