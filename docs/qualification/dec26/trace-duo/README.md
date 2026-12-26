# Longer reservations on both ends of serial IPC

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight criteria](criteria.txt) · [Private patch](duo.patch.gz) ·
[Arm QEMU receipts](paired/)

## Experiment

The [shorter serial period](../../dec25/trace-service-period/) left
the batch gate unmet. Test whether giving both participants room for
a longer burst reduces stalls during the 64 STATUS decisions.
Each receives 8 ms per 200 ms and 248 extra refills. Each scheduling
context consumes 3 KiB more storage. The collector keeps 2 ms per
50 ms and 56 extra refills. Stock uses the collector settings on all
three roles. All roles retain a nominal 4% share. A longer period can
increase the wait after budget depletion. Nothing here establishes
bounded progress under hostile load.

Use [the lab setup](../../runbook.md) with QEMU 10.2.1, the
2.3.1-agentos-e60776ac-cr2 four-board SDK, Clang 23 and a single
emulated Cortex-A57. Use separate working directories at 4980d992.
Apply the patch only in the experimental copy. PROOF is the absolute
path of this directory. In the table order, run the paired command
and digest from the indicated copy. Run RX separately on the experiment.

    gzip -dc "$PROOF/duo.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

The shared Linux host also ran host checks during the series. The
62.5 MHz guest counter includes scheduling delays. These observations
do not isolate host interference or establish physical performance.

## Measurements

Each cost cell gives median rate loss / p99 latency increase in percent.
Require strictly below 5 / 10 for each scope. Negative means faster in
that sample. The maximum interval from direct start through drain
includes the intervening plain operation and is in guest ticks.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | 17.89 / 3.79 | 1.85 / 27.63 | 1.63 / 27.63 | 25,010,128 |
| duo-1 | −4.55 / −71.52 | 6.41 / −0.66 | 3.26 / −0.54 | 24,900,135 |
| duo-2 | −2.68 / 41.09 | 10.03 / 2.88 | 7.63 / 3.37 | 24,676,156 |
| stock-2 | 4.11 / 1.18 | 1.43 / −1.08 | 1.35 / −1.06 | 21,912,786 |
| stock-3 | 5.41 / −99.21 | 1.62 / 45.91 | 0.90 / 45.90 | 15,728,683 |
| duo-3 | 11.39 / 124.51 | 4.25 / −47.62 | 5.86 / −47.60 | 25,581,658 |

All 600 generations passed protocol checks. Only stock-2 passed all six
cost checks. Keep the ordinary schedule. No candidate advanced to a new
30-boot campaign.

The [replay](replay.log.gz) shows why fewer long waits alone cannot
qualify this change. Across 300 traced batches per configuration,
199 stock and 73 experimental batches took at least 25 ms. At 100 ms,
the counts were 68 stock and 73 experimental. The candidate had fewer
moderate waits and retained the long ones. Its traced batch medians
were 3.07–4.62 ms against 46.94–51.06 ms for stock. The gate compares
each to its own plain baseline. In duo-2 the median went from 172,437.5
to 191,664 ticks, losing 10.03% of the plain rate.

In duo-3 generation 70 spent 11,194,116 ticks after IPC return. Even
discarding all post-return time across the boot would leave traced IPC
p99 at 64,707 ticks versus plain total p99 at 52,315. Further reductions
in publication work alone cannot repair that observed tail. This bound
holds only with the measured IPC durations fixed.

## Replay integrity

Run `make qualification-trace-duo-replay` from the evidence checkout.
It checks the two pinned images, binding markers, workload and timing
rows. It also changes the period, refills, flags and priority fields
individually and requires rejection. A successful replay preserves cost
failures.

All paired driver pilots in trace_release.rs have per-generation IPC
rows. Legacy series elsewhere can omit them. The earlier driver checker
also accepted a recent log with the entire IPC series and its summary
deleted. Reproduce on 4980d992, then rerun with this change.

    dir=$(mktemp -d)
    cp -R docs/qualification/dec26/trace-blend/paired "$dir/"
    f="$dir/paired/blend-1.log.gz"
    gzip -dc "$f" | sed -E '/^peer-ipc /d;s/"direct_components":\[\{[^]]+\],//g' | gzip -nc >"$dir/change.gz"
    mv "$dir/change.gz" "$f"
    make qualification-trace-blend-replay SCHED_WORK="$dir"

The [old replay](before.log.gz) returned success. The [new replay](after.log.gz)
rejected the missing 100 intervals. The new duo target exercises this
deletion in memory and checks that the otherwise consistent historical
format is still readable. [Host tests](host.log.gz) passed with 547 main
xtask tests and 21 ignored. The following ten earlier suites all passed
replay. Their logs are stored here as replay-NAME.log.gz.

    for name in release reset tune blocks pack edges joint scan tags blend; do
        make "qualification-trace-$name-replay" || exit 1
    done

Only the offline checker and Make targets changed in the product tree.
The experimental schedule remains a private patch. No OS release gate
or physical acceptance is claimed.

The separate [receive-pressure boot](rx.log.gz) passed with 41,608 bytes,
1,300 rejections and four verified transmit checkpoints. Its image differs
from the paired pilot. Its samples are excluded from the cost table.
