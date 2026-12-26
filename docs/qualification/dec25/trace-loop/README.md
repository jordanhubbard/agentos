# Arm paired trace record verification and loop specialization

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) stays open.
[Experiment criteria](criteria.txt). Baseline 54e0d246, Linux on madmax,
QEMU 10.2.1 TCG, one Arm virt Cortex-A57, same [paired setup](../../dec24/trace-paired/README.md).
No production image change. Measurements below are guest counter ticks
at 62.5 MHz including scheduling, with shared host resources.

## Decision integrity

The launcher already verified peer and batch payloads separately before
reporting combined costs. The combined calculation on its own previously
accepted alternating record names with damaged content, including a
two-letter batch in the unit fixture. The [failing regression](before.log.gz)
changes the first denial at generation 32 into an approval. The independent
combined check accepted it. No previous full launch is known to have
passed with that substitution.

The [host reader](../../../../xtask/src/cmd_test.rs) now compares the exact
generation, payload and order at all three checks. Recognition of peer
and batch labels also catches extra records with missing color reset,
tabs or doubled spacing under the same producer tag. This is a format
check on the trusted test capture. Producer claims remain unauthenticated.
The [expanded fixture](../../../../xtask/src/qualification/trace_series.rs)
builds a repeating 16-character block independently of the host oracle.
[After repair](after.log.gz), changed generations, changed decisions,
short payloads and malformed duplicates all failed as required.

The [corrupted guest](torn.patch.gz) changed byte 10 of the line before
publication after validating all replies. It emitted an A in place of
the first D at generation 32. The original launcher [rejected that
generation](torn.log.gz), exit 2. The [replay](split.log.gz) checks
that the [serial capture](torn.serial.gz) is in that log and that
the batch and combined calculations each independently reject it at
generation 32. No timing verdict for the damaged stream.

## Can separating the two loops reduce tracing cost?

In the [previous Arm object](../trace-aligned/child_spawn_parent.control.asm.gz),
the conditional at 0x273c returns to 0x266c to store one traced byte.
The [private patch](loop.patch.gz) chooses the loop once per batch
inside the measured window. Both loops inline the same validation,
including denial and full status fields. The [object](parent.asm.gz)
has separate traced and plain entries at 0x5c68 and 0x5e64. Both call
status_call at 0x5934. The traced loop stores the outcome at 0x5ca8.
The direct IPC source, schedule, slot pressure, collector, 75-byte wire
format and one-second deadline are unchanged. A post-sampling marker
excludes this build from release timings.

All three split runs completed but none passed all limits. Keep the
original implementation. Separate ordinary launches exercised the new
host parser. Image identities are checked within the split series.
The builds used different private trees and CPU masks and overlapped
on the same machine. These are functional checks and individual timing
results. Do not infer a branch cost from differences across launches.

Each entry gives median rate loss / p99 increase in percent. Negative
means improvement. Limits are strictly below 5% / 10% in each column.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](1.log.gz)|4.02 / -98.59|0.92 / 48.58|1.02 / 47.8|
|[2](2.log.gz)|2.76 / 1475.52|1.52 / 0.31|2.87 / 0.25|
|[3](3.log.gz)|7.41 / -90.28|-102.37 / -24.16|-108.26 / -24.06|
|[control1](control1.log.gz)|-0.88 / -18.58|13.6 / -3.67|10.69 / -12.36|
|[control2](control2.log.gz)|2.58 / 8.3|3.03 / -0.86|3.24 / -0.65|
|[control3](control3.log.gz)|5.01 / -0.33|23.58 / 22.39|2.71 / 3.1|

Only control2 met all six limits. All six honest launches passed the
protocol and one-second deadline checks. The ordinary images also had
consistent identities across their three boots.

## Reproduce

Use two disposable copies with SEL4_SDK set. For the split launches
use 54e0d246 with PROOF pointing to this directory. For the ordinary
launches use the updated host with no private patch.

```sh
# Split tree only
gzip -dc "$PROOF/loop.patch.gz" | patch -p1
for i in 1 2 3; do
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
gzip -dc "$PROOF/torn.patch.gz" | patch -p1
# Expect exit 2 and missing or unordered batch trace 32
timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

# Updated host tree only
for i in 1 2 3; do
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
cargo test --offline --locked -p xtask --lib split_decision_loops
cargo test --offline --locked -p xtask --lib shared_signal_requires_order_complete_timing_and_end_to_end_deadline
make test-host
```

[Host regression](host.log.gz) passed with 511 xtask library tests and
seven ignored. The earlier [library run](all.log.gz) predates the added
capture replay. No full OS gate or physical qualification in this host
verifier change.
