# Serial RX and the time from publication to consumption

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](criteria.txt) · [Base revision and toolchain](versions.txt) ·
[Boot order](order.txt) · [Original misses](../cm5-tile-reply/) ·
[Requester](../../../../tests/child-spawn/parent_pd.c) ·
[Verifier](../../../../xtask/src/qualification/trace_rx_adjacent.rs)

## Question and scope

Two [ordinary RX boots](../cm5-tile-reply/#validation-boundary) on the
efficiency cores missed the one-second deadline. In generation 80
the control batch occupied 797.087 ms of a 1,050.738 ms interval.
In generation 84 it occupied 556.293 ms of 1,101.840 ms. Both had
already crossed the deadline before the collector signal. The replay
checks each gate's failure against its serial capture, loader and
image identity and the launcher's failure verdict.

Use the existing [contiguous requester](../../dec24/trace-adjacent/)
with the real PL011 receive path. In the ordinary order the plain
direct call (odd) or plain 64-call batch (even) intervenes before
the traced batch. In the new order the two traced segments stay
together. Each mode still goes first 50 times. The elapsed window
includes validation, accounting and setup between the two segments.
The deadline starts at the first call. Each arm must finish within
62,500,000 ticks. The traced window must equal the drain time.
No change to the original gate, scheduler, queue, IPC request size,
collector authority or publication count. All variants use 100
generations, one signal per pair and 64 ordered decisions per batch.

| Make target | AOS_TRACE_BATCH | CHILD_SPAWN_TEST | Layout |
| --- | ---: | ---: | --- |
| test-serial-rx | 4 | 6 | Interleaved |
| test-serial-rx-adjacent | 9 | 15 | Contiguous |
| test-serial-rx-pressure | 5 | 8 | Interleaved |
| test-serial-rx-pressure-adjacent | 10 | 16 | Contiguous |

The launcher previously checked the ordered IRQ receipts independently
of the batches. An overflow receipt moved to the recovery batch could
still pass. [Live and offline checks](../../../../xtask/src/cmd_test.rs)
now require the first, second, overflow and recovery receipts inside
the gaps after batches 40, 90, 95 and 99, respectively. Each pressure
receipt must follow its TX probe in the same gap. The private-page
receipt follows the last batch. Pressure requires the 41,608-byte,
1,300-rejection and four-checkpoint summary. The replay also checks
host input writes separately from guest reports.

## Results

Each timing cell shows median rate loss / p99 latency increase in
percent, computed from the 62.5 MHz guest counter. Negative numbers
favor tracing. Each column must be below 5 / 10. The sum adds the
direct and batch intervals. The window also includes the intervening
setup. Maximum drain has a separate strict 1,000 ms deadline.
The `plain` file name identifies ordinary input with interleaved
calls. Every boot includes both plain and traced arms.

| Capture | Direct | Batch | Sum | Window | Max drain (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| atom-adj | 2.45 / 0.28 | 1.30 / 21.17 | 1.41 / 21.21 | 1.41 / 21.21 | 798.34 |
| atom-plain | 7.16 / 3.89 | 1.51 / 27.73 | 1.70 / 41.09 | — | 698.43 |
| atom-pressure | 4.03 / 228.53 | 1.31 / -50.21 | 0.47 / -44.30 | — | 955.35 |
| atom-pressure-adj | -9.18 / -76.20 | 1.29 / -34.32 | 1.14 / -59.04 | 1.14 / -59.03 | 149.04 |
| core-adj | 31.45 / 10.55 | 1.86 / 46.11 | 1.92 / 20.48 | 1.92 / 20.47 | 304.46 |
| core-plain | -11.07 / -0.43 | 33.91 / 2.61 | 47.72 / 2.68 | — | 498.39 |
| core-pressure | 16.16 / 14.71 | 3.46 / -50.24 | 3.38 / -50.21 | — | 352.52 |
| core-pressure-adj | -13.72 / -40.67 | 31.62 / -27.94 | -1.37 / -35.81 | -1.38 / -35.75 | 444.93 |

All eight boots met the protocol and deadline checks. Only
`atom-pressure-adj` cleared every cost threshold. The slowest
`atom-pressure` generation spent 703.05 ms between calls, out of
955.35 ms total. Removing that gap does not establish a fix. On
ordinary input on the same cores the contiguous maximum was 99.91 ms
higher, with 795.35 ms inside the batch and drain alone. The two
older misses also predate the signal within their respective samples.
These elapsed intervals cannot identify which service or host thread
ran while the requester waited.

Keep the current gate, scheduling, one-second limit and interleaved
default. One boot per configuration, different CPU sets and sequential
launch order do not establish repeatability or a causal CPU effect.
The [ten records](measurements.jsonl) include the two historical
failures. None counts toward the 30-boot campaign. Physical PL011,
hostile-device containment and hardware performance remain untested.

## Reproduction

Use the SDK and tools in [versions.txt](versions.txt), export
`MICROKIT_SDK` to its unpacked root and populate the Cargo cache.
These affinity masks describe this host. Check the topology first.
The emulated board uses a single Cortex-A57 under QEMU TCG.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
while read -r name cpus target started
do
    timeout -k 15 520 taskset -c "$cpus" make -j4 GUEST_OS=none "$target" QEMU_TEST_TIMEOUT=300 >"$name" 2>&1
    echo "$?" >"$name.rc"
done <docs/qualification/dec28/trace-rx-adjacent/order.txt
make GUEST_OS=none qualification-trace-rx-adjacent-replay
make test-host
cargo test --locked --offline -p xtask
make GUEST_OS=none qualification-trace-quad-replay qualification-trace-call-series-replay qualification-trace-twin-replay
timeout -k 30 2250 taskset -c 8,10,12,14 make -k gate
```

The checked-in replay runs without QEMU or the SDK. It verifies
each image, launcher result and transcript, recomputes elapsed ticks
and exercises mutations. The first launches preceded the stricter
host checks. [Final replay](replay.gz) applies them to every successful
boot. See the [initial compile error](first-unit-build.gz) corrected
by fixing the test helper lifetime, [focused tests](unit.gz),
[initial control failure](first-control-replay.gz) corrected by retaining
the launch header, and [host regressions](host.gz).

The [clean index export](clean.gz) passed the replay with the SDK
environment variable unset. The [local gate](gate.gz) exited 0 with
47 board passes including ordinary RX and two-guest VNET recovery.
Pressure and contiguous variants ran separately above. The parent
[hosted media job](https://github.com/jordanhubbard/agentos/actions/runs/52379423653/job/162017373214)
timed out three times connecting to archive.freebsd.org before any
HTTP response. Hosted FreeBSD acceptance remains open under #528.
