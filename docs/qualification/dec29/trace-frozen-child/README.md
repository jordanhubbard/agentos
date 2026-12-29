# Serial tracing after bounded child completion

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Order](order) · [Replay](replay.gz) · [Reader](../../../../xtask/src/qualification/trace_turn.rs)

## Decision

Keep the original [parent](../../../../tests/child-spawn/parent_pd.c).
Earlier [nonblocking polls](../trace-park-poll/) rarely caught a
completed child. Here the [trial](frozen.patch.gz) waits up to two
guest seconds for completion after exhausting the pool. It suspends
the child with the existing TCB cap before probing serial, retaining
the pressure allocation through both arms. The [control](control.patch.gz)
measures the same phases but waits after probing. Generation zero
retains the withheld-page fault test. No new authority is involved.

The change removes concurrent child execution from the probe. It
therefore cannot stand in for stock qualification even if fast.
Neither trial met all limits and both had longer summed lifetimes
and longer maximum admission plus probe time than either control.
Moving wait time out of teardown did not remove it.

## Guest measurements

Single Cortex-A57 TCG vCPU on Arm virt, seL4 release MCS, shared host.
Each row covers 100 generations at 62.5 MHz. Both arms retain the
direct call and 64 ordered batch decisions with four denials. Costs
are median rate loss / p99 latency growth in percent, required below
5 / 10. Negative values favor tracing. Admission covers exhaustion
to probe entry. Lifetime sums setup, admission, probe and teardown
in guest seconds, excluding startup and final serial reporting.

| Boot | Direct | Batch | Combined | Admission (s) | Lifetime (s) |
|---|---:|---:|---:|---:|---:|
| [Frozen 1](frozen1.gz) | −2.94 / 14.96 | −61.64 / −37.05 | −61.61 / −37.07 | 0.71312 | 12.817 |
| [Control 1](control1.gz) | 4.33 / −15.89 | 74.16 / 79.87 | 74.39 / 44.25 | 0.000055 | 12.190 |
| [Control 2](control2.gz) | 4.39 / −2.35 | 62.97 / −46.74 | 62.36 / −45.71 | 0.000046 | 11.684 |
| [Frozen 2](frozen2.gz) | 2.75 / −14.92 | 10.31 / −32.41 | 17.75 / −34.06 | 1.16305 | 12.289 |
| [Restored stock](stock.gz) | 6.97 / −6.63 | 6.10 / 41.45 | 6.12 / 35.70 | — | — |

All five passed protocol and one-second drain checks. These small
samples cannot isolate host load or identify causation. The restored
image matches the [30-boot campaign](../trace-bounded/).

## Fault and evidence checks

The [first RX run](refused.gz) returned Make status 2. Its turn
marker used the prefix reserved for RX checkpoints. Replay requires
that exact refusal and checks that removing the extra marker alone
restores checkpoint ordering. The [revised patch](silent.patch.gz)
changes only the label. The [retry](silent.gz) passed with IRQ input,
overflow and recovery. Generation 50 withheld its signal. Admission
took 125177065 ticks and the probe 196513 ticks. Reclamation after
125390005 ticks falls within the following 16823 ticks of teardown.
The remaining generations completed. This different workload serves
as a recovery check only.

The [first replay](first.gz) misread RX labels as turn markers.
The reader now verifies RX labels separately in that profile and
checks the timeout against the generation's measured phases. It
rejects misplaced turn rows and excludes all four experimental
image hashes from ordinary campaigns even with stock serial rows.
These clocks are trusted parent reports. They cannot attest to the
kernel's scheduling decisions.

## Reproduction

Use the recorded base with these patches and [SDK setup](../trace-bounded/).
Run each trial sequentially. Timings vary.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
d=docs/qualification/dec29/trace-frozen-child
for n in frozen control control frozen refused silent; do
    p=$n
    target=test-trace-paired
    case $n in refused|silent) target=test-serial-rx-timeout;; esac
    if test "$n" = refused; then p=frozen; fi
    gzip -dc "$d/$p.patch.gz" | git apply -
    rc=0
    /usr/bin/timeout -k 10 550 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 || rc=$?
    gzip -dc "$d/$p.patch.gz" | git apply -R -
    if test "$n" = refused; then test "$rc" = 2; else test "$rc" = 0; fi
done
/usr/bin/timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

Run offline checks on the updated revision.

```sh
make GUEST_OS=none qualification-trace-frozen-child-replay qualification-trace-irq-turn-replay qualification-trace-turn-replay qualification-trace-park-poll-replay qualification-trace-bounded-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

All five replay targets passed, including the expected campaign refusals.
The [host suite](host.gz) passed with 658 xtask tests and 138 ignored.
