# Requester period and refill capacity · #492

[Criteria](criteria.txt) · [Base](base) · [Versions](versions) · [Launch order](order) · [Captures](paired/)

The [previous trial](../../dec30/trace-request100/) changed the
requester period and the maximum extra refills together. Here three
fresh configurations use the same checkout, loader, emulator, SDK
and CPU affinity. The [private patch](deep.patch.gz) leaves refill
capacity unchanged. Each requester receives a nominal 4% CPU share.

| Profile | Requester budget / period | Extra refills | Comparison |
|---|---:|---:|---|
| stock | 2 / 50 ms | 56 | Unmodified pressure workload |
| deep | 4 / 100 ms | 56 | Change burst and period from stock |
| req100 | 4 / 100 ms | 8 | Change refill capacity from deep |

In all three, the serial service and collector keep 2 / 50 ms with 56
extra refills. Priorities remain 150 / 225 / 235 and flags zero.
The stock reader rejects both private schedules. Offline replay checks
the exact schedule, image identity and original timing rows. It also
rejects exchanged service and parent reservations, a changed refill
count and off-by-one period or budget. Rotating launch positions helps
expose run variation. These trials cannot distinguish individual kernel
events from descheduling or establish a causal effect size.

## Reproduction

Use a private checkout at the recorded base on the Linux host with
the pinned Microkit SDK, SEL4_SDK set to the same path, offline Cargo
cache and the recorded toolchain. Set e to this evidence directory
outside the checkout. Apply only one patch at a time. For deep use

    gzip -dc "$e/deep.patch.gz" | git apply -

For req100 use the [earlier patch](../../dec30/trace-request100/req100.patch.gz).
Leave stock and restored unpatched. For each row in order, use

    /usr/bin/timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

For rx use deep and substitute test-serial-rx-pressure. Save combined
stdout and stderr as paired/NAME.log.gz and exit code as paired/NAME.rc.
Reverse each applied patch with git apply -R before the next row.
Rebuilding elsewhere can change the hashes. This checkout differs from
the previous lab path. Its ELF loader and the earlier loader have
[different full hashes but identical bytes after llvm-objcopy --strip-debug](stripped.sha256).
That comparison does not establish equality of the bundled OS images.
Use the new exact pins only for these archived runs. Replay on the
evidence branch with

    make GUEST_OS=none qualification-trace-request-depth-replay
    make GUEST_OS=none qualification-trace-request-depth-screen
    make GUEST_OS=none qualification-trace-request100-replay qualification-trace-phase-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Decision

Keep stock. No configuration passed all six costs even once across
its three trials. All deep direct p99 comparisons passed. Two deep
direct rate comparisons and two deep batch p99 comparisons failed.
The strict screen requires three complete passes before a fresh
30-boot campaign. Each cell below reports median throughput loss /
p99 latency increase as percentages relative to that boot's own
plain arm. Negative values favor tracing. Evaluate the unrounded
limits at 5% and 10%, respectively.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 1.28 / 2.60 | 5.57 / 62.47 | 5.35 / 62.10 |
| stock-2 | -5.54 / -93.40 | 1.95 / 32.24 | 1.81 / 32.22 |
| stock-3 | 1.17 / 1127.40 | 6.73 / -18.92 | 6.57 / -18.09 |
| deep-1 | 6.41 / -4.36 | 0.11 / 8.15 | 1.21 / 8.15 |
| deep-2 | 3.92 / -42.44 | 35.94 / 41.97 | 27.78 / 42.49 |
| deep-3 | 5.07 / -2.05 | 7.94 / 67.09 | 7.39 / 29.55 |
| req100-1 | 5.14 / -99.18 | 9.78 / 65.45 | 9.75 / 64.04 |
| req100-2 | 9.55 / 17.43 | 2.18 / 29.51 | 1.79 / 28.06 |
| req100-3 | -4.48 / -93.00 | 12.31 / 27.82 | 7.46 / 27.90 |

## Where the measured time went

The [replay](replay.gz) prints MEASURED_WINDOWS for each boot and arm.
[Grouped sums](windows.json) span three boots and both arms per row.
Each arm contributes 100 direct and 100 batch samples per boot.
Long counts cover whole direct intervals through STATUS return lasting
at least 25 ms. Post is the rest of the direct interval, including reply
checks. Batch includes all 64 STATUS calls and any timed publication
and drain. Times are elapsed guest seconds at 62.5 MHz and include
descheduling. These sums omit time outside the two measured windows.
They are descriptive and never replace the per-boot rank tests.

| Profile | Long direct IPC / 600 | Through return | Post | Batch | Sum |
|---|---:|---:|---:|---:|---:|
| stock | 9 | 0.446 | 0.051 | 25.471 | 25.968 |
| deep | 10 | 0.543 | 0.097 | 29.120 | 29.760 |
| req100 | 11 | 0.564 | 0.002 | 27.619 | 28.185 |

The earlier 6 versus 13 long direct IPC observations for req100 and
stock did not recur. The deep schedule accumulated 3.650 s more
batch time than stock. Its two direct rate misses crossed the limit
after IPC return according to DIRECT_RATES. Most of the accumulated
deep post time came from **plain** samples, including two intervals
over 25 ms. It would be incorrect to count the aggregate post time
as trace writing overhead. Optimizing only the direct copy would
leave the measured batch misses unresolved at these fixed timings.

All 11 QEMU boots passed protocol including [RX](paired/rx.log.gz)
and [restoration](paired/restored.log.gz). The latter matched stock
bytes but missed batch and combined costs. The [strict screen](screen.gz)
exited 2. In a disposable archive copy, replacing deep-1.log.gz with
req100-1.log.gz failed the [sidecar check](swap.gz). Also replacing
deep-1.sha256 failed the [independent image pin](swap-both.gz).
[Prior replays](prior.gz) and [host tests](host.gz) passed, with 667
focused tests and 153 ignored. Only the offline reader, Make targets
and evidence change here. No production schedule change, OS gate
claim or physical qualification.
