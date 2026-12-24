# Two-register collector writes on AArch64

[Criteria](../../acceptance.md#register-only-collector-writes-492) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Lab patch](short.patch)

In the [direct observation](../trace-signal/README.md) the collector
typically dispatched serial before the requester resumed. In the
paired test the collector wakes after the batch. A shorter UART IPC
can reduce work at that wake and affect subsequent scheduling. It
cannot remove a wait that has already happened before publication.

The disposable PL011 image uses a distinct label for a two-word write
and a three-word reply. It rejects malformed lengths and excessive
counts, clears unused result words and routes valid requests through
the same badge and slot validation as full frames. The label is public.
Any endpoint holder could try it. No device mappings, grants, transfer
page permissions or scheduling reservations change. This adds parser
surface and requires matched collector and driver versions. The stock
image and all status calls retain the original protocol.

The initial ring test included the contract header under a test guard.
The [paired build failed](build.txt) before boot. Moving the include
to the target path fixes both profiles. The [final ring run](rings.log)
requires rejection of one and three words and an excessive count
before testing partial progress, loss reporting and recovery. Every
candidate paired boot also requires denial of a write using the
collector's open slot from the parent's endpoint badge.

## Reproduction

Use the [lab setup](../../runbook.md) at e96c683987 in two disposable
trees with the qualification lock. Use the absolute path of this
directory as PROOF. QEMU 10.2.1 TCG, Arm virt, one Cortex-A57, 2 GiB.
The two series overlapped each other, builds and the endurance workload.
CPU sets differ. These observations cannot isolate a causal speedup.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH
case "$mode" in
  base) cores=16-23; jobs=1 ;;
  short) cores=24-27; jobs=4; git apply "$PROOF/short.patch" ;;
  *) exit 2 ;;
esac
sha256sum -c "$PROOF/$mode.inputs"
for i in 1 2 3; do
  timeout -k 20 420 taskset -c "$cores" make -j"$jobs" test-trace-paired QEMU_TEST_TIMEOUT=300
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
if test "$mode" = short; then
  timeout -k 20 420 taskset -c "$cores" make -j4 test-log-rings QEMU_TEST_TIMEOUT=300
fi
```

## Measured costs

Each cell gives median rate loss and p99 latency increase in percent.
The limits are strictly below 5% and 10% respectively. Negative values
mean the traced sample statistic was lower. Each boot has 100 pairs.

|Boot|Direct|64 decisions|Combined|All limits|
|---|---:|---:|---:|---|
|[base1](base1.log)|5.51% / 5.13%|1.12% / 1.66%|1.18% / -0.79%|No|
|[base2](base2.log)|5.49% / 5839.1%|0.72% / 0.38%|0.67% / 45%|No|
|[base3](base3.log)|9.09% / 3.91%|0.88% / 1.46%|0.92% / 3.16%|No|
|[short1](short1.log)|3.68% / -25.92%|0.85% / 1.36%|0.87% / 1.22%|Yes|
|[short2](short2.log)|0.09% / 3.6%|1.61% / -2.41%|1.52% / -1.81%|Yes|
|[short3](short3.log)|5.32% / 1347.53%|0.91% / 2.31%|1.12% / 48.49%|No|

All six paired runs passed protocol checks. Two short runs and zero
base runs met all cost limits. In short run three, generation 78
spent 2,951,720 of 2,952,069 p99 ticks inside the status call. The
traced p99 was 47.23 ms versus 3.26 ms without publication. The peak
traced request instead spent 3,009,191 ticks after IPC. These intervals
include scheduling waits. The collector write occurs at a different
point in the protocol and optimizing it alone did not qualify this
profile. The pilot missed its gate, so no 30-boot repeat or production
transport change follows from this comparison.

The [host suite](host.txt) passed with the patch applied using
`make test-host policy-check`. Only the QEMU trials exercise the new
wire format. The image digests are listed in run order for
[base](base.sha256), [short](short.sha256) and [rings](rings.sha256).
The logs retain serial output and verdicts from launch onward.
