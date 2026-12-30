# Producer label reuse during one collector turn

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Launch order](order) · [Candidate patch](collector.patch.gz) ·
[Regression tests](../../../../tests/platform/test_log_serial.c)

## Decision

Keep the stock collector. The trial reduced label formatting in the
host test but only one of three trial boots met all cost limits. One
of three stock controls also passed. No new 30-boot series is justified.

The [previous cache](../../dec26/trace-tags/) copied a saved label from
private memory into the output slot. This experiment leaves the label
in the collector's TX slot across successful synchronous WRITE calls
during one turn for one ring. The [serial driver](../../../../services/serial-mux/serial_pd.c)
reads the slot in handle_write. The experiment assumes it does not
modify those bytes. Fragment handling, indirect output, failed receipts
and turn boundaries invalidate reuse. The producer has no access to the
collector's TX slot. Every record still needs its own acknowledgement.

## Checks

In a private build the [Make target](../../../../mk/qualification.mk)
counts actual uart_tag invocations in both collectors. For all 4080 ring
offsets it drains before, between and after the two releases. The trial
formats one label if both records reach the same turn and two labels
if they land in different turns. Stock formats two in all three cases.
Both must deliver two complete writes with identical UART bytes.
These counts describe host execution only.

The [host regression](check.gz) overwrites the transfer slot between
turns and truncates each of the four first-turn acknowledgements in
separate tests. It requires the correct label, one notice per dropped
acknowledgement and no replay of delivered bytes. The [QEMU recovery](recovery.gz)
and [three isolation probes](isolation.gz) passed. The [first replay](footer.gz)
lost the newline of the final recovery record when splitting the serial
footer. The [reader](../../../../xtask/src/qualification/trace_turn.rs)
now accounts for that delimiter and challenges all 100 batch labels
one at a time while preserving the payload and timing rows.

## Costs

Each QEMU Arm virt boot used one emulated Cortex-A57 CPU, the release
seL4 MCS kernel and a 62.5 MHz guest clock on a shared host. Each arm
measured 100 direct calls and 100 batches of 64 STATUS calls under
pool exhaustion. Each cell shows median throughput loss / p99 latency
growth in percent. Negative values favor tracing. The limits are
strictly below 5 / 10. The largest direct-through-drain interval was
14930059 ticks (238.88 ms) across the six paired pilots. Scheduling
and host load affect these results. They cannot establish a causal
benefit from label reuse.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| [Trial 1](paired/trial-1.log.gz) | 5.40 / 835.76 | 1.95 / 10.72 | 1.18 / 40.11 |
| [Stock 1](paired/stock-1.log.gz) | 7.46 / 41.56 | 0.84 / 0.09 | 0.39 / 0.12 |
| [Stock 2](paired/stock-2.log.gz) | 4.48 / 11928.04 | 15.04 / 58.04 | 15.37 / 64.59 |
| [Trial 2](paired/trial-2.log.gz) | 0.98 / 291.24 | 0.18 / 0.94 | 0.06 / 0.95 |
| [Trial 3](paired/trial-3.log.gz) | −0.47 / −96.95 | 1.53 / −4.27 | 1.05 / −4.24 |
| [Stock 3](paired/stock-3.log.gz) | 1.88 / −98.58 | 1.56 / 1.73 | 1.60 / 1.73 |

Paired hash files transcribe the launcher receipts. A separate
[restoration boot](restored.gz) matched the [stock hash](restored.sha256)
on disk and missed batch and combined p99 by reporting 21.89% and
21.87% growth. Its cost is excluded from the three-per-build comparison.

The [first combined replay](paired-ack.gz) caught an assumption in
the new regression. The [archived lookahead collector](../../dec28/trace-both-ends/)
can acknowledge two lines together. Its two WRITE positions require
separate tests. A truncated pair acknowledgement leaves two lines
unconfirmed. The revised check covers both positions, including the
extra WRITE when the first pair's failure forces a private third line.

## Reproduction

Use the base revision with the collector patch and the [bounded
campaign SDK](../trace-bounded/). Reproduce the host assertions and
offline checks on the updated revision. The trial patch is for QEMU
only. The following restores it after each trial set.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
p=docs/qualification/dec29/trace-turn-tag/collector.patch.gz
run_trace_case() {
    /usr/bin/timeout -k 10 550 taskset -c 8,10,12,14 make -j4 "$1" QEMU_TEST_TIMEOUT=300
}
gzip -dc "$p" | git apply -
run_trace_case test-trace-paired
gzip -dc "$p" | git apply -R -
run_trace_case test-trace-paired
run_trace_case test-trace-paired
gzip -dc "$p" | git apply -
run_trace_case test-trace-paired
run_trace_case test-trace-paired
run_trace_case test-log-rings
gzip -dc "$p" | git apply -R -
run_trace_case test-trace-paired
gzip -dc "$p" | git apply -
run_trace_case test-log-isolation
gzip -dc "$p" | git apply -R -
run_trace_case test-trace-paired
make GUEST_OS=none qualification-trace-turn-tag-replay qualification-trace-frozen-child-replay qualification-trace-endpoints-replay qualification-trace-pair-span-replay qualification-trace-bounded-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[Final replay](replay.gz) passed all five targets including expected
cost and authority refusals in the bounded series. [Host tests](final-host.gz)
passed with 658 xtask tests and 139 ignored.
