# Full STATUS exchanges across slot denials

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
Neither experiment earned a 30-boot run. The [original failed campaign](../../dec29/trace-bounded/)
stands. All target changes are compressed patches for a disposable lab.

## Question and controls

Can a requester and service keep consecutive STATUS calls in registers
even on a bad slot? The [frame patch](trial.patch.gz) uses CallWithMRs and
ReplyRecvWithMRs for the first four words and rewrites the remaining four
in the IPC buffer. The service checks current badge and slot ownership on
each hit, returns live counters for an owned slot and clears unused words
on denial. It hands other requests back to ordinary dispatch, including
register words, and exits the loop for an IRQ. No reply cache is shared.

[Frame criteria](criteria.txt) and [order](order) rotate this joint change
against stock and the [authorized-only service loop](../trace-status-chain/).
In [requester disassembly](requester.asm.gz) the compiler stages zeroes on
the stack around 0x40209c and 0x402460. The [second experiment](scalar/criteria.txt)
uses volatile stores to the same tail and fresh stock controls in its
[own order](scalar/order). The [scalar requester](scalar/requester.asm.gz)
uses str xzr at 0x402074 through 0x402080 and again in the batch path.
The service disassemblies match.

Both series use single-vCPU AArch64 QEMU TCG, 2 ms every 50 ms per role,
56 extra refills and 100 fresh generations per paired boot. Keep the plain
arm, alternating order, direct calls and 64-call batches with four denials,
loss checks, recovery and one-second delivery requirement. Guest elapsed
time at 62.5 MHz includes scheduling and host delays. The measurements
cannot isolate instruction cost. Stock also varies substantially.

## Results

Cells give median rate loss / p99 latency increase in percent relative to
the plain arm within that boot. Negative values favor tracing. Each scope
must be strictly below 5 / 10 before rounding. Last column gives maximum
drain in milliseconds. Raw timings and verdicts are in each paired directory.

### Frame

One of three boots passed all six checks for each of trial, chain and stock.

| Boot | Direct | Batch | Combined | Drain ms |
|---|---|---|---|---|
| trial-1 | 4.5 / 135.09 | 0.62 / 23.16 | 0.22 / 23.16 | 348.62 |
| stock-1 | -0.6 / -57.07 | 1.77 / 34.37 | 1.59 / 33.94 | 352.01 |
| chain-1 | -5.66 / -27.34 | -1.48 / 57.27 | -3.02 / 32.39 | 379.63 |
| stock-2 | -0.63 / 1299.64 | 5.7 / 23.3 | 7 / 24.74 | 348.06 |
| chain-2 | -0.95 / -93.89 | -320.3 / 11.77 | -310.01 / -4.48 | 141.81 |
| trial-2 | 5.21 / 1714.39 | 51.49 / -1.8 | 52.36 / 51.96 | 100.65 |
| chain-3 | -0.09 / -93.4 | 0.03 / -1.11 | -0.16 / -41.2 | 98.67 |
| trial-3 | 0.84 / -95.76 | -0.84 / -0.28 | -0.82 / -0.34 | 348.48 |
| stock-3 | -2.95 / 0.53 | -0.41 / -19.89 | -0.28 / -19.94 | 301.54 |

### Scalar

Zero of three trials passed all six checks. Two of three stock boots passed.
Trial 1 missed both batch limits, trial 2 missed direct p99 and both batch
limits, and trial 3 missed direct median rate. Combining the series or
selecting boots would obscure these misses.

| Boot | Direct | Batch | Combined | Drain ms |
|---|---|---|---|---|
| trial-1 | -5.71 / -20.43 | 15.76 / 51.28 | 14.98 / 48.97 | 349.01 |
| stock-1 | 9.76 / 2977.81 | 1.1 / 34.96 | 1.27 / 34.79 | 298.11 |
| stock-2 | 2.65 / -95.16 | -0.33 / 3.32 | -0.39 / 5.17 | 351.18 |
| trial-2 | 0.92 / 1026.46 | 7.52 / 68 | 8.76 / 64.28 | 409.68 |
| trial-3 | 7.89 / -94.23 | 2.96 / 0.92 | 1.39 / 0.26 | 251.1 |
| stock-3 | 0.14 / -5.48 | 1.31 / 0.73 | 1.26 / 0.64 | 302.08 |

## Evidence and replay

Both RX tests verified 41,608 bytes, 1,300 rejections and four TX checkpoints.
The fault images inject wrong baud on success and nonzero MR7 on denial.
Each must fail with its specific parent error and Make exit 2. Both series
finish by booting stock again. The paired directories contain compressed
logs, image hashes and exit codes. This is protocol coverage for these
workloads only. It cannot establish isolation on hardware.

The prior chain replay accepted an instruction-clock marker prefixed to
the fault log alone (before.gz). The shared reader now applies clock,
priority and launcher exclusions to failure captures too (after.gz).
Each replay challenges injected markers, wrong verdicts and treating
a failure as a successful measurement. Image checks distinguish the two
faults. These checks assume a trusted capture directory.

Run from this branch with the toolchain and vendor revisions in [versions](versions).
The reader parent is in [reader](reader). Use an independent clean lab at
[base](base) with initialized dependencies, the listed SDK and an existing
Cargo cache. Replace the lab and SDK paths as needed. Frame used the
individual Make invocations now wrapped by the live target. Scalar ran
through the wrapper. Each live command needs a fresh output path and
exclusive use of the lab. Save failures before retrying.

```sh
e="$PWD/docs/qualification/dec31/trace-status-frame"
lab=$(sed -n '6p' "$e/versions")
export MICROKIT_SDK=$(tail -1 "$e/versions")
export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
out=$(mktemp -d)
for mode in frame scalar; do
    taskset -c 8,10,12,14 make GUEST_OS=none "qualification-trace-status-$mode-live" TRACE_FRAME_LAB="$lab" SCHED_WORK="$out/$mode" || exit 1
    make GUEST_OS=none "qualification-trace-status-$mode-replay" SCHED_WORK="$out/$mode" || exit 1
done
```

For the committed archives both replays should pass. Run screens
individually. Each should fail with a full cost check count, exit 2.

```sh
unset SCHED_WORK
make GUEST_OS=none qualification-trace-status-frame-replay
make GUEST_OS=none qualification-trace-status-scalar-replay
make GUEST_OS=none qualification-trace-status-frame-screen
make GUEST_OS=none qualification-trace-status-scalar-screen
taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Retained failures and corrections

* The scalar live command returned zero after matching the expected fault
  verdicts. Its first dirty log contains the correct parent failure but
  a partial net_pd line runs into the serial footer. Strict replay rejected
  it. [First captures](scalar/first/) preserve that failure and the first
  restoration. [Only dirty and restored](scalar/repeat-order) were rerun
  using the same commands, with identical image hashes and exit codes.
  All timed boots are original. To reproduce original.gz, copy scalar/paired
  to a separate output directory as paired, overwrite dirty.* and restored.*
  from scalar/first, and set SCHED_WORK to that output for scalar replay.
* Replacing frame dirty.* with copies of fault.* rejects the image
  (swapped.gz). Prefixing the decompressed chain fault log with a line
  containing `[xtask:test] diagnostic icount shift=4` and recompressing
  reproduces the before/after test. Use the chain replay target with a
  private copy of its paired directory as above.
* The initial exclusion applied too broadly. Two historical split placement
  tests failed in host.gz because they deliberately classify a real batch
  deadline under diagnostic placement. The final reader preserves that
  classification and requires standard launcher conditions when accepting
  STATUS faults. See after-fixed.gz for the same icount challenge. The
  earlier archive.gz and archivefinal.gz runs predate this correction.

Final regression evidence in archive-fixed.gz covers 72 Make targets.
host-final.gz records successful test-host including 682 focused tests
passed and 171 ignored. No production OS gate or hardware test was run.
