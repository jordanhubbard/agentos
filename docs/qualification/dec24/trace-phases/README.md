# Where the paired trace batch waits (#492)

The [paired experiment](../trace-paired/README.md) charges the wakeup
and consumption of both records to the traced batch. The parent yields
if the collector has not advanced the ring tail. We tested whether this
wait dominates elapsed time before changing notification authority.

## Three diagnostic boots

The [probe](probe.patch) reads the same 62.5 MHz counter immediately
after append, after the notification returns and after the tail check.
Each batch-phases line reports generation, elapsed ticks through append
(including 64 IPCs), ticks in the signal interval, ticks through tail
observation and yield count. A long interval below means at least 25 ms,
half the configured service period. This threshold is diagnostic only.

|Boot|Long through append|Long signal|Long tail wait|Batches yielding|Yields|All cost checks|
|---|---:|---:|---:|---:|---:|---|
|[1](1.txt)|99|2|3|5|11|Miss|
|[2](2.txt)|99|4|2|2|14|Miss|
|[3](3.txt)|96|3|1|4|12|Pass|

Of 1,273,155,537 ticks across those three intervals, 95.54% occurred
through append, 2.72% in signal and 1.74% through tail observation.
A signal can include time spent running a higher-priority collector.
The first interval includes the ordinary service workload. None of
these shares measures incremental tracing cost or kernel CPU time.
Six long tail intervals remain relevant at p99. These data give little
support to changing capabilities just to avoid polling. Separating
serial IPC from scheduling delay needs independent scheduler evidence.

## Reproduce

Use a disposable clean checkout of ef26c4c298 with the
[paired setup](../trace-paired/README.md#procedures). Apply the diagnostic
patch from this directory only to that checkout. It assumes paired mode.
The normal build and cost campaigns do not include it.

```sh
git apply "$PROBE_DIR/probe.patch"
for i in 1 2 3
do
    timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 > "$i.log" 2>&1 || exit 1
done
```

The three runs were sequential with concurrent guest tests, gate builds
and the long soak on madmax. The excerpts retain all timing lines and
the functional verdict. From the current tree, run
`cargo test --offline -p xtask --test trace_phases` to replay the
[interval assertions](../../../../xtask/tests/trace_phases.rs). The
probe adds counter reads and reporting. The original 30-boot cost
failures stand.
