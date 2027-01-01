# Requester replenishment and paired serial writes

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch order](order) · [Lab](base) ·
[Reader parent](reader) · [Toolchain](versions)

## Question

In the [aligned writer trial](../trace-joined/), two of three boots
already missed direct p99 by IPC return. Reducing publication cost
alone could not fix those samples. A [longer requester period](../trace-deep-irq/)
previously met direct p99 three times with batch misses. Test that
requester with the [paired collector](../trace-group/), which met
batch costs three times in its first pilot. Keep the stock requester
code. The scheduler change doubles both burst and period. It preserves
nominal CPU share and changes the time a depleted requester may wait.

| Arm virt profile | Requester budget / period | Collector |
|---|---:|---|
| stock | 2 / 50 ms | original |
| group | 2 / 50 ms | paired |
| deep | 4 / 100 ms | original |
| deepgroup | 4 / 100 ms | paired |

Serial and collector each retain 2 / 50 ms in all four builds. All
three active contexts have 56 extra refills, zero flags and priorities
150/225/235 in requester, serial and collector order. Each generation
alternates the order of plain and traced arms under pool exhaustion.
Both arms exercise one direct and 64 batch STATUS calls with four
denials per batch. One wake covers the two traced records. Retain
the full one-second deadline through drain, including intervening
plain work. The guest counter at 62.5 MHz includes scheduling and host
delays. These runs do not count how often two records were ready
together. The host component test checks that path and failed replies.

## Reproduction

Follow the [private lab procedure](../trace-asymmetric/#reproduction)
using this directory's lab revision, SDK, QEMU, CPU set and order.
Start each launch from the clean lab. Apply the indicated patch with
gzip -dc piped to git apply, then reverse it after recording results.

| Launch | Patch |
|---|---|
| stock and restored | none |
| group | [collector](../trace-group/trial.patch.gz) |
| deep | [requester](../trace-request-depth/deep.patch.gz) |
| deepgroup and rx | [both](trial.patch.gz) |

For each name n save the log, status and image receipt as in the
procedure. Also save this text receipt before changing builds.

```sh
sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain}.elf >"$SCHED_WORK/paired/$n.elf"
```

Use llvm-objdump -d on child_spawn_parent.elf for deep-1 and
deepgroup-1. From this checkout unset SCHED_WORK to replay the
archive or set it to fresh evidence with matching binary pins.

```sh
make GUEST_OS=none qualification-trace-deep-group-replay
make GUEST_OS=none qualification-trace-deep-group-screen
cargo test --locked --offline -p xtask --lib deeper_requester_cannot_recycle_prior_factor_controls
cargo test --locked --offline -p xtask --lib cannot_claim_stock
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The reader binds exact loader, image, requester and collector hashes.
A shared set rejects reused guest timing columns, including matches
against 38 prior captures reserved before this pilot. The records
assume trusted archive storage. The screen uses each boot's own
plain arm. No comparison across builds replaces that baseline.

## Results

Cells report percent median rate loss / percent p99 growth with
thresholds strictly below 5% and 10% respectively before rounding.
Negative numbers indicate a higher rate or a lower p99.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| stock-1 | 7.14 / 14.36 | -3.88 / 1.58 | -4.1 / 1.44 | 296.33 |
| stock-2 | -3.21 / 5.74 | -0.79 / 25.04 | -0.53 / 25.05 | 445.74 |
| stock-3 | 8.19 / -8.55 | 2.97 / 20.92 | 2.69 / 20.93 | 401.31 |
| group-1 | 4.84 / -24.6 | 4.67 / -43.15 | 3.56 / -43.59 | 404.44 |
| group-2 | 3.12 / 1.84 | -2 / 2.84 | -2.27 / 2.85 | 352.25 |
| group-3 | -2.68 / 295.11 | 4.09 / 48.75 | 3.53 / 48.74 | 403.96 |
| deep-1 | 0.74 / 39.92 | 1.41 / 27.49 | 1.53 / 27.4 | 398.05 |
| deep-2 | -0.47 / 1063.01 | 17.44 / 21.95 | 17.85 / 21.94 | 347.67 |
| deep-3 | 6.35 / -90.56 | 3.55 / 10.28 | -0.53 / 10.37 | 683.39 |
| deepgroup-1 | -2.56 / -8.88 | 7.29 / 28.78 | 3.41 / 28.71 | 452.85 |
| deepgroup-2 | 1.8 / -26.9 | -3.53 / 34.02 | -3.3 / 34.13 | 289.25 |
| deepgroup-3 | 3.7 / -96.65 | 3.66 / 3.09 | 2.74 / 3.79 | 356.21 |

The 12 timed requester ELFs were identical. Each of the two collector
builds also matched byte for byte by digest across the six relevant
measurements. The combined change met both direct limits three times.
Its traced direct p99s were 40.38, 32.37 and 1.51 ms against plain
44.32, 44.28 and 45.01 ms. The ratios reflect both arms.

The first two combined boots missed batch and combined p99. Their
traced batch p99s rose from 195.97 to 252.37 ms and from 150.77 to
202.06 ms. Boot 3 passed with 197.37 to 203.48 ms. Boots 2 and 3
thus produced similar traced tails and different verdicts. The first
two differences are close to a 50 ms replenishment period. Elapsed
times alone cannot attribute either delay to a particular context.

Collector only passed two of three here, [two of three in its first
pilot](../trace-group/) and [one of three in the aligned comparison](../trace-joined/).
The exact collector-only image missed in every series. No series
justifies promotion. Keep the stock path and the strict 30-boot gate.

In the [replay](replay.gz), MINIMUM_GENERATIONS reports seven
traced batches in each failed combined build boot to meet both batch
limits if any one batch can save at most 50 ms. This holds the plain
arm fixed and reranks the samples. It is a sensitivity calculation.
Optimizing just the single worst generation cannot resolve these
misses. The next experiment should target repeated batch waits.

## Validation

All 14 [boots](paired/) passed protocol, including RX pressure and
restored stock. The [screen](screen.gz) failed with Make status 2
because only one combined boot met all costs. The collector identity
check passed. [Host](host.gz) passed with 688 focused tests and 179
ignored. [Guards](guard.gz) bind private schedule and auxiliary images
to archived launches. The [freshness check](controls.gz) rejected prior
controls. [Regression replays](regress.gz) covered joined, lanes, group,
asymmetric and offset during development before the final auxiliary
image pins. No production OS change, new OS gate or hardware claim.

Three negative checks ran the replay target with SCHED_WORK pointing
at separate copies of paired. Each returned Make status 2.

* [Previous sample](prior.gz) copied deep-1 from trace-asymmetric over
  the same name. The duplicate guest series failed.
* [Changed schedule](changed.gz) replaced the three budget and period
  pairs in deepgroup-1.log.gz with the stock 2000/50000 marker. The
  reader refused to normalize a stock schedule as experimental.
* [Swapped launch](swapped.gz) copied all four group-1 receipts over
  deepgroup-1. Both linked files match, yet the OS image pin failed.
