# Serial at 28 ms with the FIFO25 requester and collector

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Versions](versions) ·
[Replay](replay.gz) · [Screen](screen.gz)

**Reject this configuration.** All three trials missed both batch and
combined median targets. One of three fresh controls met all six limits.
No schedule was promoted and the strict 30-boot gate remains open.

The [12.5 ms experiment](../trace-fifohalf/) missed batch rate targets
despite passing direct costs. Here we tested whether moving serial to
a slightly longer period than the other two contexts could preserve
batch throughput while improving tail latency. The [private patch](trial.patch.gz)
changes serial from 1000 µs per 25 ms to 1120 µs per 28 ms relative to
[FIFO25](../trace-fifo25/). Both burst and period change. All six timed
boots used identical requester, serial and collector ELF hashes, 4%
per context, 56 extra refills, one QEMU Arm virt TCG vCPU and seL4 MCS.
The [launch checkout](base) differs from the [reader parent](parent).

Each boot alternated plain and traced order over 100 generations with
pool exhaustion. Each arm exercised a direct STATUS and a 64-call batch
including four denials. The traced batch includes notification and drain.
The combined rows use same-generation sums. Each cell below gives
median rate loss / p99 latency increase in percent against that boot's
plain arm. Strict limits are below 5 / 10. The pending deadline is 1000 ms.

| Boot | Direct | Batch | Combined | Max pending ms |
|---|---:|---:|---:|---:|
| fifo28-1 | 4.85 / -26.21 | 9.53 / -14.35 | 10.58 / -19.22 | 577.43 |
| fifo25-1 | -0.37 / -4.08 | 3.72 / -0.47 | 3.58 / -0.52 | 375.92 |
| fifo25-2 | 6.66 / 1.09 | 1.52 / 11.28 | 1.96 / 11.28 | 327.09 |
| fifo28-2 | 0.19 / -33.41 | 11.44 / 37.66 | 9.15 / 37.64 | 508.66 |
| fifo28-3 | 11.43 / -18.01 | 22.03 / 28.93 | 27.36 / 25.89 | 588.52 |
| fifo25-3 | 0.70 / 2.84 | 4.07 / 31.40 | 8.08 / 31.23 | 678.95 |

BATCH_BANDS counts samples within 1 ms of 25, 28, 50 and 56 ms.
Among 100 plain batches per boot, 63–68 controls versus 28–30 trial
samples fell near 25 ms. These elapsed intervals include scheduling
and host delays. They cannot identify a refill or explain causation.
The receive probe and restored stock boot passed. Substituting
fifo25-1.log.gz for fifo28-1.log.gz in a copy of paired and order
[failed replay](swapped.gz) on the image receipt. The host test
also mutates budget, period and profile in timed and receive records.

## Reproduce

Use the [private lab setup](../../jan01/trace-frame-five/) at the
launch revision for live runs only. Set TRACE_FRAME_LAB and MICROKIT_SDK
to absolute paths. Build paths affect hashes. Run commands separately.
Replay checks the archived protocol and identities. Screen additionally
requires three passes and is expected to return Make exit 2.

    unset SCHED_WORK FIFO28_SCREEN
    export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo28-live SCHED_WORK="$(mktemp -d)/live"
    make GUEST_OS=none qualification-trace-fifo28-replay
    make GUEST_OS=none qualification-trace-fifo28-screen
    make GUEST_OS=none qualification-trace-fifohalf-replay
    make GUEST_OS=none qualification-trace-fifo25-replay
    make GUEST_OS=none qualification-trace-fifo-drain-replay
    taskset -c 0-7 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
