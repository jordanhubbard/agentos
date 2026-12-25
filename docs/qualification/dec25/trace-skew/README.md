# Trace delivery after a deadline and staggered service periods

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Fault criteria](fault-criteria.txt) · [Scheduling criteria](criteria.txt)

## When a producer times out

The reader previously used direct lines to infer progress and could
attribute time to a stalled collector even after receiving an incorrect
batch. It now checks the delivered prefix against the same ordered
direct and 64-decision batch records used on successful boots. It
allows lag, including a final direct without its batch. It checks late
delivery too, counting only peers before the failure for progress.
Damage invalidates timing attribution. Neither failure contributes a
successful sample. This change affects host diagnosis only.

The negative regression failed before the fix (before.log.gz) and
passed after (after.log.gz). Both Arm injections suppressed the second
notification. The intact boot expired at generation 2 after 62,505,056
ticks at 62.5 MHz. One peer preceded the failure. In the damaged boot
the guest also replaced denial 16 of generation 1 with approval.
The timeout at 62,530,807 ticks still occurred. Replay rejects the
first batch and withholds the breakdown (corrected.log.gz).
Both make exits were 2 as required.

Replaying the [earlier series](../trace-intervals/series) with
AOS_TRACE_REPLAY set to the directory of decompressed numbered logs
and matching .rc files via make qualification-trace-paired again
failed with six deadline misses. Seven of 30 met all costs.
[Comparison](regression.txt) covers the derived reports. This is
the same population.

## Does changing both endpoint periods help?

All nine ordinary boots completed 100 generations. Zero met all costs.
The short requester missed direct p99 in all three rounds. The long
requester missed batch throughput in all three. Keep the original
schedule. A period change does not guarantee a particular refill
phase or isolate the cause of variability.

Each triple below shows median rate loss (%), p99 latency increase (%)
and pass for direct, batch and combined respectively. Negative is
better. Limits remain strictly below 5% and 10% in each pair.

```text
base-1 [-76.6,1817.91,false] [32.82,27.26,false] [47.6,27.31,false]
base-2 [0.36,2.35,true] [88.09,30.46,false] [47.41,30.2,false]
base-3 [5.29,45.53,false] [-5.43,-0.88,true] [-5.4,0.15,true]
short-1 [-6.07,249.23,false] [11.04,43.45,false] [34.34,44.71,false]
short-2 [4.81,312.73,false] [1.23,1.9,true] [1.28,10.56,false]
short-3 [4.48,381.1,false] [3.46,20.65,false] [4.09,19.2,false]
long-1 [10.23,221.43,false] [12.06,28.29,false] [12.23,29.35,false]
long-2 [4.21,-56.5,true] [19.03,-25.14,false] [6.33,-22.23,false]
long-3 [-11.63,-5.55,true] [47.33,22.62,false] [46.66,22.59,false]
```

## Reproduce

Start each configuration from 099676fa in a separate disposable
tree with the same dependencies. For any non-base label apply only
its matching patch with gzip -dc LABEL.patch.gz | patch -p1.
The scheduling patches change endpoint bindings and corresponding
schedule checks and receipts. All three reservations remain 4% each.
Requester/serial periods in milliseconds are 50/50 base, 47/53 short
and 53/47 long. Collector stays at 50 ms, with 56 extra refills and
priorities 150/225/235 unchanged. Fixed pool pressure and the full
request and reply checks remain enabled.

Single Cortex-A57 on QEMU 10.2.1 TCG virt, Microkit
2.3.1-agentos-e60776ac-cr2, shared Linux i9-14900KF host.
Run base/short/long, short/long/base, long/base/short, then one
separate equal-work diagnostic each in base/short/long order.
Use the third command for intact and damaged independently.

```sh
timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-equal QEMU_TEST_TIMEOUT=300
timeout -k 15 540 taskset -c 16-19 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

On this revision run cargo test --offline --locked -p xtask and
make test-host. The staggered_endpoints test checks launch identities,
schedule, pressure, authority, unique timings and recomputed reports.
See matching .log.gz and .rc files for transcripts and process exits.

## Separate controls

Identical untraced calls under labels A and B also diverged. These
additional calls alter the workload. The A-to-B comparison below uses
the same column order as above. It cannot be deducted from measured
costs or counted toward qualification.

```text
base [8.27,5569.85,false] [1.49,-17,true] [1.64,-17.02,true]
short [17.31,293.21,false] [-60.38,-0.77,true] [-41.22,-1.18,true]
long [20.78,21.47,false] [-36.55,-6.03,true] [-60.08,-0.82,true]
```

The first full host run (first-xtask) exposed an incorrect test
assumption. Timing extraction accepts ordinary measurements with a
changed schedule. The series independently requires verified schedules
and priorities. The corrected test checks these separately and still
requires the timing parser to reject extra diagnostic workloads.

Final host runs passed (568 xtask tests, 15 ignored, and make test-host).
The OS gate was not repeated for this host reader change.
