# Floating-point ownership during serial status calls · #492

The [cutoff campaign](../trace-cutoff/README.md) placed six direct tail
misses almost entirely in the serial call interval. This experiment
tests whether suppressing owner switches is sufficient to prevent
the observed cost misses. The combined flag trial removed ownership
requests for both measured participants in the observed run. The three
uninstrumented boots still missed the direct cost. No scheduling, TCB
flag, runtime or compiler policy change is enabled in normal images.

## What changed

The [pinned kernel disassembly](kernel.txt) shows switchToThread testing
a flag, comparing the owner and potentially calling switchLocalFpuOwner
at 0xffc0014e10. The [upstream implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/machine/fpu.c)
saves and restores state conditionally. Counting function entries does
not prove the cause was a floating-point exception, a precise cycle
cost, or the number of registers actually saved. On this kernel,
removing SIMD instructions from the C object alone did not remove
these calls.

The new build target extends the [existing probe](../trace-wait/probe.c).
The host maps the argument to a role using three binding observations.
Zero is a release and four means another thread. No raw pointer or
register value is exported. The host has full VM authority. Use only
on a private, single-vCPU Arm QEMU instance with disposable test data.
The header and kernel must match the pinned SHA-256 values. Never
install the plugin in a deployed host or run it with guest credentials.

[Markers](observed/markers.patch) bracket two direct calls followed by
two 64-call batches in each of 100 generations. The middle marker is
after the direct return timestamp or after all 64 checks. Counts before
that marker include preemption. The [replay](../../../../xtask/tests/trace_wait/fpu.rs)
checks all 400 windows per variant, ordered events, both dispatch
counts, policy markers, successful serial completion and exact role
totals. It also checks calls after the middle marker. Ordinary
qualification excludes the lab markers. Keep instrumented costs out
of comparisons. These are separate boots from the cost pilots below.

|Observed build|Requester direct|Serial direct|Requester batch|Serial batch|
|---|---:|---:|---:|---:|
|Original|274|200|13145|12800|
|Driver object only|256|200|13224|12806|
|Requester object only|288|200|13711|12803|
|Both objects|276|200|13841|12800|
|Driver plus scalar helpers|272|200|13747|12802|
|Serial flag|90|0|688|0|
|Both flags|0|0|0|0|

One observed boot per variant. Other threads and the collector still
generated events in the last boot. The seven complete logs and event
streams are in [observed](observed/).

## Code generation and failures

* [serial](serial.patch), [parent](parent.patch) and [both](both.patch)
  change only the selected translation units. The linked driver still
  calls memset in its shared runtime. [scalar](scalar.patch) adds a
  private copy of that runtime with auto-vectorization off.
* The first [runtime](runtime.patch) attempt applied general-register
  compilation to code containing double-precision math. All three
  invocations and RX failed compilation. See [stale](stale/README.md)
  for the invalid artifact captures. The [first minimal link](nofp.patch)
  omitted startup objects and failed on the IPC-buffer symbol.
* [disabled](disabled.patch) includes startup, a private integer memory
  object and the general-register serial object. Root sets the
  [seL4 TCB flag](https://docs.sel4.systems/projects/sel4/api-doc.html#tcb_setflags)
  before resume, checks returned flags and reads them back. The
  [pair](pair.patch) also uses separate integer spawn and authority
  objects and the same memory primitives for the requester. No child or
  guest flag changes. The observer confirms absence of serial owner
  requests in both cases and requester owner requests in the last.
  This is a narrow test configuration. In particular the private
  runtime and driver link have no release compatibility claim.

## Ordinary pilots

Counts are boots meeting both median rate loss below 5% and p99 increase
below 10% in the indicated comparison. Three launches in each row. Each
row has one matching image pair. The last two rows use a separate
crossover. Do not pool these pilots or treat them as the required
30-boot qualification. All costs include scheduling.

|Build|CPU set|Functional|Direct|Batch|Combined|All costs|
|---|---|---:|---:|---:|---:|---:|
|original|28–31|3|3|2|2|2|
|matched, ordinary|12–15|3|2|3|3|2|
|serial|28–31|2|1|1|1|1|
|parent|28–31|3|2|2|2|1|
|both|28–31|3|2|1|1|1|
|scalar|20–23|3|2|1|1|1|
|disabled|12–15|3|1|1|1|0|
|pair|12–15|3|0|1|1|0|
|rotate-plain|28–31|3|2|3|3|2|
|rotate-inline|28–31|3|2|2|3|1|

[serial-1](serial-1.log.gz) expired on generation 26 at 65,236,701
ticks, with 31,089,870 in the plain batch and 34,036,899 in the
traced batch before the wake. No yield in the drain loop. All other
ordinary runs completed. The four independent RX runs using serial,
scalar, disabled and pair passed, including bad slots, malformed
requests, IRQ input, overflow and quota recovery.

[Matched control](matched.jsonl) direct plain medians were 3728,
3819 and 3463 guest ticks. [Pair](pair.jsonl) medians on the same CPU
set were 2575.5, 2600 and 2578.5 ticks. Each tick is 16 ns. [Serial
alone](disabled.jsonl) gave 3780.5, 3983 and 3852.5. These nonconcurrent
trials under varying host load cannot attribute a precise speedup.
The [first controls](data.jsonl) on CPUs 28–31 were slower even on
the unmodified source. The private trees have different build paths
and image hashes. Absolute time and relative instrumentation cost are
separate outcomes. See also [scalar](scalar.jsonl).

For the [crossover](rotate.jsonl), apply pair.patch in both cases
and additionally [short.patch](../trace-icount/short.patch) for inline.
Run plain then inline, inline then plain, plain then inline. All six
completed. The second inline boot missed direct p99, the third missed
batch p99. The first plain boot missed both direct limits. Both final
ELFs in both variants decoded without unknown instructions under
llvm-objdump -d --mattr=-fp-armv8,-neon. This static check is limited
to disassembled code. The separate [host ring test](ring.log) passed
exact bytes, wrap, loss, invalid cursors and bounded scans.

## Reproduction

Start from 28162a6d6cedda5c25ac4f27a5cb721996ee7f77 with the probe,
Make target and replay tests from this change. Use the [Arm pressure
environment](../trace-images/README.md) and [recorded tools](versions.txt).
Build each variant from a separate clean output directory or force
recompilation of the affected objects when changing compiler flags.
Apply a single matching patch with git apply except as specified above.
The original and matched controls require no patch. Set CPUS according
to the table. Retain the complete log and exit status each time.

```
ulimit -c 0
timeout -k 20 540 taskset -c "$CPUS" make test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 20 540 taskset -c "$CPUS" make test-serial-rx QEMU_TEST_TIMEOUT=300
make test-log-ring-host CC=clang
```

In a separate disposable tree add observed/markers.patch to the
selected variant. Use a new output path each time. SCHED_WORK must
contain the [pinned QEMU header](../trace-scheduler/header.sha256).
Use CPUs 12–15 for original, serial, parent, both and scalar, and 4–11
for disabled and pair. To replay archives use the unpatched tree.

```
ulimit -c 0
export SEL4_SDK SCHED_WORK
make qualification-trace-fpu-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
export AOS_SCHED_OUT="$SCHED_WORK/$variant.csv"
timeout -k 20 540 taskset -c "$CPUS" make test-trace-paired QEMU_TEST_TIMEOUT=300
unset AOS_SCHED_PROBE AOS_SCHED_OUT
# In a separate unpatched tree
cargo test --locked --offline -p xtask --test trace_wait fpu
```

The equivalent component build with make -f mk/qualification.mk
produced an identical probe on this host. All five host observer
targets compiled. Compressed source manifests record Git blob IDs
before the experimental patches. The base, runtime and observer
workspaces were verified at their respective stages. The final host
and gate manifests cover the same tracked build inputs. Host tests
passed and the Rust suite passed 488 with ten ignored.

## Regression gates

The first [make gate](gate.log.gz) completed 24 QEMU board checks and
then failed during test-serial-rx. At generation 78 the pair took
72,073,055 ticks (1.153 s), with 46,816,601 in the intervening plain
batch. Before the wake, 46,874,587 + 15,793,136 = 62,667,723 ticks
had already elapsed. The collector wait yielded zero times. This
ordinary build had no experimental policy or host observer.

The [standalone repeat](rx-repeat.log.gz) and [full repeat](repeat.log.gz)
both passed RX with identical loader and image hashes to that failed
RX boot. The second full gate passed 47 QEMU board checks. RemoteOS
SDL was skipped because its optional binary was unavailable. The
intermittent failure is unresolved. No timeout was changed.

```
make test-host
cargo test --locked --offline -p xtask
timeout -k 30 3600 taskset -c 20-27 make gate QEMU_TEST_TIMEOUT=300
timeout -k 20 540 taskset -c 20-27 make test-serial-rx QEMU_TEST_TIMEOUT=300
timeout -k 30 3600 taskset -c 20-27 make gate QEMU_TEST_TIMEOUT=300
```
