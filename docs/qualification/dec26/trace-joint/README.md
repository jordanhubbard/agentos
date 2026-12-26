# Joint scheduling reservations under serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Cost criteria](criteria.txt) · [Diagnostic criteria](slice-criteria.txt) ·
[Paired logs](paired/) · [Diagnostic logs](slices/) · [Replay](replay.log.gz)

Keep the production schedule. Each of the six QEMU boots completed 100
paired generations. No boot passed every cost limit. The first candidate
missed both batch limits, the second missed direct rate and the third
missed batch rate. Do not start a 30-boot campaign for this variant.

In launch order, each cell gives median rate loss / p99 latency increase
in percent. Negative values indicate improvements. Both must be strictly
below 5 / 10 in all three columns.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | -2.99 / -89.52 | 6.63 / -20.40 | 3.42 / -20.42 |
| joint-1 | -2.42 / -34.49 | 9.49 / 82.18 | 10.91 / 82.11 |
| joint-2 | 5.95 / -96.76 | -190.05 / 2.46 | -168.43 / 3.70 |
| stock-2 | -1.19 / 85.74 | -45.65 / 7.08 | -8.24 / 6.47 |
| stock-3 | -2.16 / 139.00 | 1.17 / 1.65 | 1.24 / 1.60 |
| joint-3 | -1.61 / -98.94 | 5.80 / 0.46 | 4.31 / 0.53 |

The [private patch](joint.patch.gz) changes the parent, serial server
and collector together from 2 ms per 50 ms with 56 extra refills each
to 4 ms per 100 ms with 120 extra refills each. Each retains 4% CPU
and the same priority. Longer periods can delay replenishment and
the three larger scheduling contexts cost another 3 KiB. The ordinary
reader rejects the new configuration. Replay checks both binding and
refill receipts before reusing the stock ordering checks. Altering one
[refill count](refills.log.gz) or the [period](budget.log.gz) failed
replay as expected.

## Separate diagnostics

INTERVALS records counts reaching 25, 50 and 100 ms for IPC, post-IPC
and batch windows. Elapsed time includes descheduling. The counts cannot
identify individual kernel refill events. SLICES comes from two further
instrumented boots excluded from qualification. Totals below are ticks
at 62.5 MHz across 100 generations per mode. The last three columns
divide the traced tail following decision 64.

| Build | Plain through 64 | Traced through 64 | Append | Signal to resume | After resume |
|---|---:|---:|---:|---:|---:|
| stock | 417624831 | 386130993 | 55446 | 9315252 | 57941516 |
| joint | 412426734 | 435785623 | 157335 | 9648559 | 89760072 |

Neither capture had an append lasting 25 ms. After resumption, 17 stock
and 15 joint intervals reached that threshold. These are individual
observations on a shared host. They do not isolate the effect of refill
capacity from the change in period.

## Reproduction

Use two disposable copies of b58e3321 in the [Arm lab](../trace-tune/README.md#reproduction)
with the release MCS SDK 2.3.1-agentos-e60776ac-cr2-four-board,
QEMU 10.2.1 TCG, one Cortex-A57 and 2 GiB. Host tests overlapped some
boots on the shared i9-14900KF. Set PROOF to this directory. Apply only
in the candidate copy with

    gzip -dc "$PROOF/joint.patch.gz" | git apply

Run the first command in each corresponding copy in table order. Then
run the second once each in stock and candidate order. Save the combined
output, exit status and image SHA256 immediately after each command.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300

From the evidence checkout, with the [SDL build](../cm5-join/README.md#host-regression-with-the-external-display-service), run

    make qualification-trace-joint-replay
    make qualification-trace-edges-replay qualification-trace-pack-replay qualification-trace-blocks-replay qualification-trace-tune-replay qualification-trace-reset-replay qualification-trace-release-replay
    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

All six [previous replays](prior.log.gz) passed. The [host suite](host.log.gz)
passed with 545 xtask tests, 17 ignored and 32 live SDL checks. Replay
success verifies the evidence, including the cost failures.
