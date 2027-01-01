# Serial budget and period with a fixed requester

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Images](images) · [Versions](versions)

The [previous comparison](../trace-dual-period/) extended the serial
period only alongside the deeper requester. The [new patch](serialonly.patch.gz)
keeps the stock requester and changes just the serial reservation.
These four configurations separate changes to one endpoint from
changes to both. Within each role, burst size and period still vary
together. A larger burst may allow more calls before exhaustion, while
a longer period can delay replenishment.

| Build | Requester ms | Serial ms | Collector ms |
|---|---:|---:|---:|
| stock | 2/50 | 2/50 | 2/50 |
| [deep](../trace-request-depth/deep.patch.gz) | 4/100 | 2/50 | 2/50 |
| [serialonly](serialonly.patch.gz) | 2/50 | 4/100 | 2/50 |
| [tandem](../trace-dual-period/tandem.patch.gz) | 4/100 | 4/100 | 2/50 |

These are active MCS scheduling contexts with 4% nominal CPU each,
56 extra refills, zero flags and priorities 150, 225 and 235.
The private root checks the configured budget, period, role and
binding before printing the schedule. The serial role is selected
by SVC_ID_SERIAL within the pressure-service branch. No new IRQ
binding, client authority, driver or producer changes. The launcher
requires the matching root receipt. No TCG instrumentation or changes
to the guest timer. The host was shared. CPU affinity does not
reserve cores. Independent boots cannot establish causation.

## Results

**Keep stock.** All twelve paired launches completed 100 generations
within the pressure protocol. None met all six cost limits. The
[RX run](paired/rx.log.gz) passed overflow and recovery, and the
[restoration](paired/restored.log.gz) reproduced the stock image but
missed batch and combined p99. The [strict screen](screen.gz) exited
2 with zero of three for serialonly. The earlier [30-boot cost
failure](../../dec29/trace-bounded/) remains open.

Each entry below is median rate loss / p99 latency increase in percent,
relative to that boot's plain arm. Negative values favor tracing.
The [reader](../../../../xtask/src/qualification/trace_release.rs)
checks the original strict 5% and 10% limits before rounding.

| Launch | Direct | Batch | Combined |
|---|---:|---:|---:|
| serialonly-1 | 2.65 / 3329.67 | 7.77 / -15.44 | 7.77 / -15.39 |
| deep-1 | -3.36 / -3.74 | -2.18 / 60.4 | -2.61 / 60.81 |
| stock-1 | -0.28 / -68.42 | 0.88 / 106.36 | 0.01 / 106.51 |
| tandem-1 | 13.49 / -69.6 | 34.35 / 3.72 | 36.28 / 3.24 |
| deep-2 | -4.6 / -91.23 | 6.87 / -9.4 | 5.32 / -9.39 |
| tandem-2 | -4.27 / 1758.75 | 16.47 / -3.61 | 19.94 / -2.23 |
| serialonly-2 | 1.99 / 529.71 | -67.46 / 27.52 | -5.42 / 27.41 |
| stock-2 | -0.6 / -1 | 2.93 / 27.72 | 2.57 / 25.74 |
| tandem-3 | 2.15 / -34.2 | -1.45 / 46.73 | -0.23 / 45.19 |
| stock-3 | 8.82 / 851.66 | 2.85 / 26.45 | 3.88 / 26.82 |
| deep-3 | 5.92 / -72.54 | -1.32 / 30.36 | -0.5 / 30.11 |
| serialonly-3 | -6.15 / 1379.54 | 85.02 / 50.75 | 83.25 / 71.93 |
| restored | 2.71 / -91.85 | 1.95 / 24.57 | 0.48 / 24.51 |

### What changing the serial reservation did

The counts below come from IPC_EXPOSURE in the [full replay](replay.gz).
Each cell counts direct samples taking at least 25 ms through IPC
return, out of 300 per arm. The direct measurement includes preparation
and decoding. It excludes subsequent publication. These are elapsed
times, not service CPU charges. No batch calls enter these counts.

| Configuration | Plain | Traced |
|---|---:|---:|
| stock | 5 | 6 |
| serialonly | 1 | 6 |
| deep | 8 | 3 |
| tandem | 1 | 4 |

At either requester period, the longer serial reservation coincided
with fewer long plain calls and no reduction in long traced calls.
A shorter plain tail makes the relative threshold more demanding.
These small counts do not establish a scheduling effect.

| Serial-only boot | Plain total p99 | Traced through IPC p99 | Traced total p99 |
|---|---:|---:|---:|
| 1 | 76231 | 2048575 | 2614473 |
| 2 | 70133 | 441544 | 441635 |
| 3 | 192654 | 2849867 | 2850395 |

Values are 62.5 MHz guest ticks. Each column ranks all 100 samples
independently. The middle column already exceeds 110% of the first
in every row. Even eliminating all traced post-return work with those
IPC and plain samples held fixed would fail all three direct tails.
This comparison cannot predict how a changed workload would schedule.

## Regression evidence

The [schedule check](binding.gz) rejects a swapped endpoint, collector
reservation, wrong budget, period, priority, refill count or flag.
The [mixed test](mixed.gz) substituted all three deep-1 receipts for
serialonly-2 and failed image identity. [Duplicate](dup.gz) instead
used serialonly-1 and failed uniqueness. Both negative replays used
copies of the first twelve launches in private SCHED_WORK directories
and stopped before RX. The [host suite](host.gz) passed with 678
focused tests and 164 ignored. [Historical replays](archive.gz) ran
on other cores during acquisition. All [66 targets](regressions)
were repeated [after restoration](final-archive.gz). Replaying a
known failed campaign verifies its rejection.

## Reproduce

Use a clean disposable lab at [base](base) with the pinned submodules,
both SDK variables set to the recorded SDK and offline Cargo cache.
The kernel, platform, services, tests/child-spawn and Makefile match
the [evidence parent](reader). The [launcher difference](launcher-delta.patch.gz)
extracts notification accounting and selects the original order for
live boots. Use the recorded build path to match the image pins.

Set e to the absolute evidence directory. Follow [order](order) once,
applying the one named patch before each experimental launch and
reversing it immediately after capture. Leave stock and restored
unpatched. Use serialonly for rx. Store the combined log in a fresh
private directory. For example, from the lab for serialonly-1

    out=$(mktemp -d)
    name=serialonly-1
    gzip -dc "$e/serialonly.patch.gz" | git apply -
    rc=0
    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$name.log" 2>&1 || rc=$?
    gzip -dc "$e/serialonly.patch.gz" | git apply -R -
    echo "$rc" >"$out/$name.rc"
    gzip -nc "$out/$name.log" >"$out/$name.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$out/$name.sha256"

For rx replace test-trace-paired with test-serial-rx-pressure.
See [paired](paired/) for the full receipt layout. In the evidence
checkout unset SCHED_WORK for replay of this archive.

    make GUEST_OS=none qualification-trace-serial-period-replay
    make GUEST_OS=none qualification-trace-serial-period-screen
    cargo test --locked --offline -p xtask --lib serial_period_binding
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
