# Shorter scheduling periods at both serial endpoints

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Images](images) ·
[Tools and topology](versions)

The [earlier observer](../trace-endpoint-share/) recorded delays on
both sides of serial IPC. Increasing either endpoint's share alone
failed to reproduce acceptable costs. Test a different intervention.
Halve both endpoints' periods and budgets together. They retain 4%
each with smaller bursts and more frequent opportunities to replenish.
This does not synchronize refill queues or guarantee a shorter wait.

| Image | Requester | Serial | Collector |
|---|---:|---:|---:|
| Stock | 2/50 ms | 2/50 ms | 2/50 ms |
| [Deep](../trace-request-depth/deep.patch.gz) | 4/100 ms | 2/50 ms | 2/50 ms |
| [Short pair](shortpair.patch.gz) | 1/25 ms | 1/25 ms | 2/50 ms |

Keep active contexts, 56 extra refills, flags zero and priorities
150/225/235. Only the experimental pressure builds change. The root
checks arguments and bindings before recording the schedule. The
reader challenges the budget, period, role assignment, flags and
refill count. The original capability checks, service workload,
recovery, loss checks and delivery deadline remain in effect.

## Ordinary results

Each entry shows median throughput loss / p99 latency increase in
percent. Negative numbers favor tracing. Decisions use unrounded
guest ticks and strict limits of 5% and 10% on every scope.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 6.57 / 14.38 | -0.17 / 1 | -0.31 / 1 |
| stock-2 | -6.32 / -91.83 | -162.94 / -43.41 | -131.55 / -43.4 |
| stock-3 | 1.19 / 2977.33 | 0.78 / 24.37 | 0.9 / 24.36 |
| deep-1 | 4.62 / 3.33 | 2.22 / 25.27 | 2.19 / 25.59 |
| deep-2 | 6.68 / 1844.08 | 5.78 / 1.31 | 5.67 / 1.15 |
| deep-3 | 14.52 / -98.19 | -2.74 / 54.86 | -2.69 / 54.92 |
| shortpair-1 | 9.96 / 149.16 | 3 / 24.19 | 2.92 / 27.18 |
| shortpair-2 | 10.29 / -1.09 | 1.98 / 2.23 | 1.92 / 48.83 |
| shortpair-3 | -2.28 / -33.13 | 1.68 / 16.82 | 1.78 / 16.8 |

Retain stock. Only stock-2 met all six cost limits. Short pair met
batch and combined rate limits on all three boots. Combined p99
failed on all three. In particular the second trial met batch p99
and direct p99 but missed combined p99 by a wide margin. Adding
separately ranked p99s would obscure the order of the actual paired
observations. The direct rate failed twice. The shared QEMU host and
three samples per schedule do not isolate a causal effect.

## Execution order

The [parent](../../../../tests/child-spawn/parent_pd.c) runs the traced
direct call first on odd generations and second on even ones. It uses
the same rule for batches. The [reader](../../../../xtask/src/qualification/trace_release.rs)
reports POSITIONS for the pinned comparison sets. Arrays list first
then second, each with 50 observations per arm. Crossings count
samples at or above 110% of the original full plain p99 using integer
ticks. At most one traced crossing is allowed per scope, across both
positions. The reader independently reconciles that rule against the
original p99. For the full arm median it records observations at ranks
50 and 51, with generation as a deterministic tie break and a tie flag.

In the [previous comparison sets](previous.gz) covering 12 endpoint
share, nine dual period and nine deep sporadic boots, the first direct
call had a higher median than the second in 29 of 30 plain arms and
30 of 30 traced arms. Of 60 traced direct middle observations, 59
came from the first call under this tie break. Six had ties.
Across those boots 23 traced direct crossings occurred in first
position and 28 in second. These counts describe separate experiments,
including failed schedules. They do not form a 30-boot qualification.

In the nine new comparisons the first direct median was higher
in all nine plain and all nine traced arms. First position supplied
17 of 18 traced direct middle observations with no ties. The six
first-position and seven second-position traced direct crossings
show why optimizing the first call alone could leave p99 misses.

| Short pair boot | Plain direct median first / second (ticks) | Traced direct median first / second (ticks) | Traced direct crossings first / second | Traced batch crossings first / second |
|---|---:|---:|---:|---:|
| 1 | 2989 / 2054 | 3274 / 2177 | 1 / 2 | 2 / 2 |
| 2 | 3042.5 / 1872.5 | 3188.5 / 1967 | 0 / 0 | 1 / 0 |
| 3 | 3129.5 / 1995.5 | 3171 / 2073 | 0 / 0 | 1 / 1 |

Order is coupled to generation parity, previous activity and the
rotating denial pattern. No attribution to cache state or refill
behavior follows. The next diagnostic should invert order in a
private build while preserving the generation workload and measure
whether this effect follows position or parity. Keep both arms and
the original order for acceptance.

## Validation

[Replay](replay.gz) accepted the nine comparisons, [receive pressure](paired/rx.log.gz)
and [stock restoration](paired/restored.log.gz). The restored image
matches all three stock digests. The [cost screen](screen.gz) returned
2 for zero of three successful short pairs. The earlier failed
[30-boot campaign](../../dec29/trace-bounded/) remains open.
No production change or physical qualification follows.

The [position test](unit-middle.gz) covers odd/even arm placement,
ties, a strict equality miss, large ticks and truncated inputs.
In a copy of paired, replacing shortpair-2.log.gz with shortpair-1.log.gz
[returned 2](duplicate.gz) for duplicate timings. Set SCHED_WORK to
the copy's parent to repeat the challenge. The [host suite](host.gz)
passed with 673 focused tests and 158 ignored. All [60 regression targets](regressions)
passed on the [final reader](archive-final.gz), including all three
earlier comparison sets. The [initial archive run](archive.gz) preceded
restricting position output to pinned comparison sets and recording
the middle ranks.

## Reproduce

Use a private checkout at [base](base), the recorded submodules and
release SDK, Clang, QEMU and offline Cargo cache. The [reader parent](reader-base)
matches this lab revision for kernel, platform, services, tests/child-spawn,
Makefile and xtask/src/cmd_test.rs. Use the recorded build path for byte
identity. Set e to this evidence directory's absolute path. Follow
[order](order) and apply only the selected image patch, reversing after
each run. Stock and restored use unmodified sources. The rx entry uses
the short pair patch and test-serial-rx-pressure.

    gzip -dc "$e/shortpair.patch.gz" | git apply -
    gzip -dc "$e/../trace-request-depth/deep.patch.gz" | git apply -

Save combined output under paired/NAME.log.gz, Make status in NAME.rc
and image digest line in NAME.sha256 for each launch.

    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

In the evidence checkout with SCHED_WORK unset use the following.

    make GUEST_OS=none qualification-trace-short-pair-replay
    make GUEST_OS=none qualification-trace-short-pair-screen
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
