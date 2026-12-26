# Instruction clock sensitivity (#492)

[Criteria](../../acceptance.md#instruction-clock-diagnostic-492) ·
[Launcher change](clock.patch) · [All nine results](pilots.jsonl)

All nine boots used one image digest, completed the ordered workload
and met the one second guest deadline. No boot passed all three cost
limits. Each row counts passing boots out of three.

|TCG shift|Single publication|Batch|Combined|Combined median rate loss range|
|---:|---:|---:|---:|---:|
|0|0|0|0|22.91–23.11%|
|2|2|0|0|9.51–11.67%|
|4|0|3|3|1.36–1.37%|

[QEMU instruction counting](https://www.qemu.org/docs/master/system/invocation.html)
sets the virtual nanoseconds per instruction to two raised to the
shift. Idle time can advance to the next timer. The model is not cycle
accurate. The cost verdict changed with that clock alone. In particular
shift 4 still missed the direct p99 target on every boot. These results
cannot qualify wall-clock performance or replace the [paired campaign](../trace-paired/README.md).
Keep the original limits and measurement clock.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) on a private
0680deddd6 checkout. PROOF refers to this archived directory and
SCHED_WORK to an empty private log directory. Each row includes the
original log SHA-256, image SHA-256 and three timing objects.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/clock.patch"
for shift in 0 2 4
do
  for i in 1 2 3
  do
    log=$SCHED_WORK/$shift-$i.log
    AOS_TRACE_SHIFT=$shift timeout -k 20 360 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$log" 2>&1 || break
    sha256sum "$log" _build/qemu_virt_aarch64/agentos.img
  done
done
git apply -R "$PROOF/clock.patch"
```
