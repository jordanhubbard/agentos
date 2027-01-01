# Long serial burst and short requester under pool exhaustion

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Lab revision](base) ·
[Toolchain and topology](versions) · [Captures](paired/)

## Question

The [opposite schedule](../trace-asym-drain/) had 47 waits of at
least 25 ms after Signal returned, versus five under stock in the
instrumented comparison. Can a longer serial burst and more frequent
requester replenishment keep the cost of serving traced batches within
the original limits? Compare to the same requester with a shorter
serial burst to isolate the change at the serial service. Each change
couples budget and period. The collector retains 2 ms every 50 ms.

| Build | Requester ms | Serial ms |
|---|---:|---:|
| Stock | 2/50 | 2/50 |
| [Short pair](../trace-short-pair/shortpair.patch.gz) | 1/25 | 1/25 |
| [Long serial](longserial.patch.gz) | 1/25 | 4/100 |

Separate active MCS contexts keep 4% each, 56 extra refills, flags
zero and priorities 150/225/235. The root checks the values used to
configure and bind the three contexts. No IRQ donation. Each paired
run on Arm virt TCG uses one vCPU and 100 generations under exhaustion.
Each arm includes one direct STATUS call and 64 batched calls with
four denials. Tracing appends two records with one notification. The
one-second bound starts at the traced direct call and ends after drain.
Elapsed ticks include guest scheduling and emulator stalls. These boots
do not have the previous collector timestamps.

## Reproduction

Use the [asymmetric launch procedure](../trace-asymmetric/#reproduction)
with this directory as e. The [revision](base) and SDK are unchanged.
Use the [recorded order](order) with longserial.patch.gz for longserial
and rx, ../trace-short-pair/shortpair.patch.gz for shortpair, and no
patch for stock and restored. Reverse each patch before continuing.
Keep the lab private. Use the submitted reader in a separate checkout.
Pass SCHED_WORK for fresh captures or unset it for the archive.

```sh
make GUEST_OS=none qualification-trace-long-serial-replay
make GUEST_OS=none qualification-trace-long-serial-screen
unset SCHED_WORK
cargo test --locked --offline -p xtask --lib exchanged_endpoint_periods_cannot_claim_stock
taskset -c 20-23 make -k GUEST_OS=none qualification-trace-{asymmetric,asym-drain,short-pair,bounded,call-series,span-call-series}-replay
taskset -c 20-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Ordinary series admission

An [initial test](before.patch.gz) on 45b9d0664 with these captures
changed only the longserial-1 schedule line to stock. The ordinary
single-boot reader [accepted it](before.gz), failing the negative
test. This did not demonstrate a passing 30-boot campaign.

The [reader](../../../../xtask/src/qualification/trace_series.rs)
now checks the image digest against 16 distinct private scheduling
builds. The regression loads each real capture, matches its pinned
digest, rewrites schedule and refill labels as needed, verifies that
those labels pass stock checks, and requires rejection for the private
image. This includes older builds of the same schedule with different
digests. The separate pilot reader still checks the exact schedule,
image and loader before evaluating timing. A private digest list cannot
authenticate the archive or detect every unknown build. An operator
who can rewrite both identity and serial data remains trusted.

## Measurements

Each cost cell gives median rate loss / p99 increase in percent.
Negative values favor tracing. Use unrounded ticks for the strict
5% / 10% checks in all three scopes. The last column includes any
intervening plain operations in the publication deadline.

| Run | Direct | Batch | Combined | Maximum drain ms |
|---|---:|---:|---:|---:|
| longserial-1 | 0.68 / -83.96 | 1.04 / 19.7 | 1.42 / 19.62 | 452.13 |
| shortpair-1 | 3.7 / -2.17 | 2.33 / 20.76 | 2.23 / 1.33 | 227.62 |
| stock-1 | -3.26 / -5.57 | 5.65 / 32.25 | 3.49 / 32.29 | 350.54 |
| shortpair-2 | 9.01 / 762.03 | 3.53 / 16.5 | 3.74 / 16.52 | 250.24 |
| stock-2 | -0.07 / 27.7 | 7.05 / 93.97 | 7.05 / 97.32 | 245.63 |
| longserial-2 | 4.21 / 167.57 | 1.51 / 18.69 | 1.65 / 18.61 | 501.19 |
| stock-3 | 0.07 / -21.82 | 5.37 / -1.36 | 4.14 / -1.34 | 299.66 |
| longserial-3 | -3.51 / 12.42 | 1.42 / 73.83 | 0.9 / 74.44 | 550.48 |
| shortpair-3 | -2.3 / 0.92 | 2.17 / 99.54 | 2.61 / 99.34 | 473.72 |

All three long-serial runs met all three median targets. All three
missed batch and combined p99. In [replay](replay.gz), POSITIONS
counts traced batch intervals reaching or exceeding 110% of plain p99.
First/second position counts were 0/2, 0/2 and 2/5. The third run
therefore still misses even if every second-position crossing could
be fixed while leaving first-position times unchanged.

BATCH_SAVINGS reranks the 100 traced batches after subtracting a
uniform number of ticks down to a one-tick floor with plain values
fixed. The smallest reductions meeting both batch limits were
1,531,173, 1,486,252 and 8,022,260 ticks (24.50, 23.78 and 128.36 ms).
In the third run even a full 100 ms serial period per batch would
be insufficient under this model. In runs two and three the direct
IPC p99 alone exceeded the direct limit by 761,116 and 27,319 ticks.
These bounds do not identify a cause or predict new scheduling.
Keep stock. This evidence does not support another attempt confined
to the post-IPC append or a single missed serial refill.

## Verification

All eleven QEMU commands exited zero including RX overflow and recovery
and [restoration](paired/restored.sha256) of the unchanged stock image.
The [cost screen](screen.gz) exited 2 as expected with zero of three
passes in each group. No new 30-boot run. The [host suite](host.gz)
passed with 684 focused tests and 174 ignored. [Final regressions](final-regress.gz)
passed the six older replays including reproduction of all three
historical 30-boot cost failures. The authority challenge still
failed before costs. The earlier [guard](guard.gz) and [regressions](regress.gz)
preceded final RX exclusion.

For the negative runs supply a private SCHED_WORK with the stock and
shortpair triplets plus longserial-1 in paired/. For longserial-2,
copy all three files from [shortpair-2](swapped.gz) or
[longserial-1](repeated.gz) under the new name. Replay exited 2 at
the wrong image or repeated guest series respectively. No OS source
change, fresh OS gate, physical measurement or qualification claim.
