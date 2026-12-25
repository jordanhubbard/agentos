# How much refill capacity does serial pressure use?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria recorded before launch](criteria.txt) · [Per-boot timings](data.jsonl)

The [earlier reduced-capacity test](../trace-scheduler/README.md)
left open whether the default queue filled. Each standard pressure
participant has a 1 KiB scheduling context with two base entries and
56 extra refills. The [requester](parent.patch), [serial service](serial.patch)
and [combined](both.patch) trials allocate 4 KiB per selected context,
adding 3 KiB each in root and allowing 248 extra entries. The collector
stays at 1 KiB. The three reservations remain 2 ms per 50 ms with
priorities 150, 225 and 235. The pressure pool, authority, guest counter,
request sequence, synchronous replies, notification and deadline are
unchanged. The extra serial receipt follows binding and the timed workload.

## Uninstrumented QEMU results

None of nine boots passed all requirements. Reject all three candidates
without promotion to the 30-boot campaign. Production code is unchanged.
Each row counts boots meeting both cost limits for the named mode. A
deadline failure produces no usable cost result. The [replay](../../../../xtask/src/qualification/trace_series.rs)
checks image identity, failure details and all three timing objects
against serial. Each configuration used a distinct image across its
three launches. All used the same loader.

|Expanded context|Protocol passes|Individual|Batch|Combined|All|
|---|---:|---:|---:|---:|---:|
|Requester|3/3|0|0|0|0|
|Serial|2/3|2|0|1|0|
|Both|1/3|0|0|0|0|

In each missed generation the plain batch separated the traced status
and the traced batch. The sum of the interval before the traced batch
and its work up to the signal already exceeded 62,500,000 guest ticks.
The observer was absent. Concurrent host load varied. The timings do
not establish causation or physical performance.

|Log|Generation|Ticks before signal from traced start|Total ms|
|---|---:|---:|---:|
|[Serial 3](serial-3.log.gz)|94|67,963,053|1087.80|
|[Both 2](both-2.log.gz)|86|62,667,533|1004.53|
|[Both 3](both-3.log.gz)|92|62,549,421|1002.39|

These results argue against simply increasing context memory. The
unresolved pauses precede the wake, including a 44,027,090 tick plain
batch in generation 92. Further investigation should distinguish service
time and replenishment within each of the 64 calls before changing the
publication path again.

## What filled in the instrumented runs

Each observation is one call through the ready path in refill_unblock_check.
A window contains either one request or one batch. The [Rust replay](../../../../xtask/tests/trace_wait/capacity.rs)
counts each window at most once per role in the last two columns.
Long waits match enqueue and wake for the same role within the window,
at least 25 ms apart on the **host** monotonic clock. Parentheses count
windows in which the same queue had already been seen full before that
role's first long wait began in that window.

|Boot and role|Samples|Peak / capacity|Full samples|Windows seeing full|Long direct waits|Long batch waits|
|---|---:|---:|---:|---:|---:|---:|
|[Standard requester](sample.csv.gz)|15922|58 / 58|7545|178|4 (0)|120 (77)|
|Standard serial|13492|58 / 58|4930|202|0|25 (10)|
|Standard collector|301|22 / 58|0|0|—|—|
|[Expanded requester](wide.csv.gz)|14837|157 / 250|0|0|5 (0)|107 (0)|
|Expanded serial|13523|133 / 250|0|0|0|16 (0)|
|Expanded collector|300|25 / 58|0|0|—|—|

Full queues occurred frequently. Expanding the endpoints eliminated
observed saturation in the second boot. Long waits persisted. Samples
exclude other kernel paths and gaps between windows. These observations
cannot prove the absence of a full queue between samples or attribute
a scheduling delay to a specific merge. The two plugin runs perturb
execution and are excluded from performance evidence.

The [plugin patch](observer.patch) reuses the [binding and window
markers](markers.patch) and the build switch for the previous FPU
experiment. It replaces the FPU hook. The [kernel listing](kernel.txt)
pins instruction addresses and the host environment. At schedContext_bindTCB
the plugin associates x0 with the scheduling context and x1 with the TCB.
At 0xffc0014c30 x1 and x8 are head and tail. Equality means one entry,
with no capacity read. Otherwise 0xffc0014c3c supplies capacity in x9.
Occupancy is one plus the modular distance from head to tail. CSV fields
are window, event, role, occupancy, capacity and relative nanoseconds.
Singleton capacity is zero for unknown. Non-refill events use zero for
both sizes. Only the three identified contexts produce size samples.
No pointer or raw register is logged. The host and plugin have full VM
access. Use only a disposable, credential-free single-vCPU TCG lab.

## Reproduction

Use a private tree at bfe3887400, the [paired environment](../trace-paired/README.md#procedures)
and the [locked dependencies](qualification.lock) copied to Cargo.lock.
PROOF is the absolute path of this evidence directory on the newer checkout.
The [input manifest](source.gz) lists Git blob IDs before each patch.
Use a fresh tree per configuration. Set ROLE to parent, serial or both.

```sh
set -eu
unset AOS_SCHED_OUT AOS_SCHED_PROBE AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_TRACE_PAIRED
git apply "$PROOF/$ROLE.patch"
for n in 1 2 3
do
    timeout -k 20 540 taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$ROLE-$n.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

For each observer use a fresh tree with the same environment and a private
SCHED_WORK containing the [pinned header](../trace-scheduler/header.sha256).
Set RUN to sample or wide. Reuse of an existing CSV is rejected.

```sh
set -eu
export SCHED_WORK SEL4_SDK
(cd "$SCHED_WORK" && sha256sum -c "$PROOF/../trace-scheduler/header.sha256")
git apply "$PROOF/markers.patch" "$PROOF/observer.patch"
if test "$RUN" = wide
then
    git apply "$PROOF/both.patch"
fi
make -f mk/qualification.mk qualification-trace-fpu-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" AOS_SCHED_OUT="$SCHED_WORK/$RUN.csv"
timeout -k 20 540 taskset -c 12-15 make test-trace-paired QEMU_TEST_TIMEOUT=300
```

Replay from the current tree with the same locked dependencies.

```sh
cargo test --locked --offline -p xtask --test trace_wait capacity::refill_occupancy
cargo test --locked --offline -p xtask refill_pilots_match_serial_and_stay_out_of_gate
```

[Host tests](host.log.gz) passed with make test-host.
[Cargo tests](xtask.log.gz) passed with cargo test --locked --offline -p xtask
(490 passed, 10 ignored). Both replay tests ran. The first private
plugin compile failed with an undeclared FPU enum name during the hook
rename. The corrected [build](build.log) passed both pins and compiled
with warnings as errors before either observer run. The two marked boots
and nine uninstrumented boots used separate private trees with matching
input manifests. The versioned changes are host tests and lab evidence.
No full OS gate or hardware qualification was performed in this increment.
