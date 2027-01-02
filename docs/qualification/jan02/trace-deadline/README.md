# Pending time by generation order (#492)

All 38 intervals reaching half a second had a plain batch between traced
direct and traced batch. Among the four reaching 750 ms, the plain
batch exceeded the traced batch in three. Investigate STATUS elapsed time
in **both** batches before changing collector wakeup. Scheduling and
host effects remain possible. These are different runs with different
configurations and no causal attribution.

[Criteria](criteria.txt) · [Stopped boot](../trace-fifo32/) ·
[Reader](../../../../xtask/src/qualification/trace_frame_five.rs)

| Complete observations | Count | ≥500 ms | ≥750 ms | Control longer than margin |
|---|---:|---:|---:|---:|
| Odd, plain direct intervenes | 1150 | 0 | 0 | 0 |
| Even, plain batch intervenes | 1150 | 38 | 4 | 10 |
| ↳ frame25 controls across four rotations | 600 | 4 | 1 | 2 |
| ↳ fifo25 | 150 | 0 | 0 | 0 |
| ↳ serial32 | 150 | 1 | 0 | 0 |
| ↳ rq20 | 150 | 5 | 0 | 1 |
| ↳ fifo32 | 100 | 28 | 3 | 7 |

Each DEADLINE_PRESSURE peak uses the first maximum in its own 50 samples.
For each generation, other is peer-drain less traced peer-ticks, the
intervening plain interval and traced batch-ticks. Margin is 62,500,000
ticks less peer-drain. No work is deducted from costs or deadlines.
These elapsed counters cannot identify service CPU or isolate Signal.
The largest complete interval was fifo32 rotation **mid-1** generation
88, a control. Its 56,760,893 ticks comprised 75,345 traced direct,
35,978,630 plain batch, 20,706,135 traced batch and 783 other.
The failed fifo32-3 generation 16 stays separate at 88,643,176 ticks.
None of that boot enters the table. This is a replay of saved QEMU
serial data, with no new OS or hardware result.

## Reproduction

Run each Make target separately from the repository root. Each matching
gzip log and Make exit code is retained here. The first four replays
returned zero. The screen must return 2 for the interrupted series.
The host suite passed including 769 xtask library tests with 219 ignored.
Independent parsing of the raw peer-ticks, batch-ticks and peer-drain
triples matched all 46 peak decompositions and threshold counts.

    make GUEST_OS=none qualification-trace-fifo25-replay
    make GUEST_OS=none qualification-trace-serial32-replay
    make GUEST_OS=none qualification-trace-rq20-replay
    make GUEST_OS=none qualification-trace-fifo32-replay
    make GUEST_OS=none qualification-trace-fifo32-screen
    taskset -c 0-7 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
