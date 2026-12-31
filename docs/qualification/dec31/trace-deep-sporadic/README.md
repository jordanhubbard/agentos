# Sporadic requester with a 100 ms period · #492

[Criteria](criteria.txt) · [Launch order](order) · [Versions](versions) · [Images](images) · [Full captures](paired/)

The [previous comparison](../trace-dual-period/) changed the serial
budget and period. This experiment holds the service contexts fixed.
It compares the same deep requester with two refill policies.
An [older sporadic test](../../dec25/trace-irq-refills/) also changed
IRQ binding and used a smaller burst. Here the serial and collector
retain active scheduling, 2 ms per 50 ms each. The IRQ setup, priorities,
56 extra refills per context and nominal 4% shares are unchanged.

| Requester | Budget / period | ConfigureFlags |
|---|---|---|
| stock | 2 / 50 ms | 0 |
| deep | 4 / 100 ms | 0 |
| sporadic | 4 / 100 ms | seL4_SchedContext_Sporadic |

The [pinned kernel](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/include/kernel/sporadic.h#L159-L178)
distinguishes delaying available refills when the thread becomes
runnable from delaying them when it becomes current. The private
root checks the successful configuration arguments, including flag 1
on the requester and 0 on both services, before reporting the schedule.
That record cannot identify the cause of any individual long call.

## Decision

Retain the stock schedule. None of the nine paired boots met all six
costs. Each deep boot passed direct p99 but missed direct median rate.
Each sporadic boot missed direct and batch p99. This fails the screen
without earning another 30-boot run. The earlier failed campaign
remains binding. CPU affinity did not reserve the host. The timing
differences cannot establish a causal effect of the flag.

Cells show median throughput loss / p99 increase in percent relative
to the same boot's untraced arm. Negative favors tracing. Decisions
use unrounded guest ticks and strict limits below 5% / 10%.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 3.14 / 517.27 | 1.65 / 31.03 | 1.99 / 30.96 |
| stock-2 | 2.11 / 1874.06 | 2.03 / 102.99 | 2.4 / 102.93 |
| stock-3 | 9.52 / 589.96 | 43.07 / -23.69 | 43.1 / -23.69 |
| deep-1 | 6.11 / -80.2 | 0.67 / 58.61 | 1.08 / 58.89 |
| deep-2 | 5.95 / -0.84 | 1.66 / 57.7 | 1.69 / 57.62 |
| deep-3 | 6.46 / -39.66 | 11.27 / 61.82 | 11.46 / 40.01 |
| sporadic-1 | -0.22 / 15.2 | 10.8 / 27.93 | 12.01 / 0.68 |
| sporadic-2 | 8.5 / 1039.67 | 0.82 / 37 | 1.17 / 37 |
| sporadic-3 | 7.26 / 731.05 | 1.57 / 63.68 | -0.05 / 69.41 |

## How much could a faster STATUS path change?

The [reader](../../../../xtask/src/qualification/trace_post.rs)
computes SERVICE_CUT in guest ticks at 62.5 MHz. It keeps all 100
plain samples fixed. For each traced generation, grant up to C ticks
off direct elapsed time through STATUS return. Keep at least one tick
of that interval and preserve all later direct work. Grant up to 64C
ticks off the batch, retaining at least one tick overall. This is
generous because the total includes publication, wake and drain.
Only direct has individual through-return measurements in these logs.

Rebuild the sum within each generation before sorting. Increasing C
can only lower the three sets of order statistics, so binary search
finds the smallest integer cap meeting both original strict limits per
scope. Their maximum is the minimum cap for all six. A null means no
cap could suffice under the model. A zero must match a measured pass.
The original durations alone determine acceptance. The cap is a lower
bound on the largest per-call saving needed under these assumptions.
It is neither CPU cost nor a prediction of changing code or scheduling.

[The original 30 boots](../../dec29/trace-bounded/) now also yield
[service-cut.json](bounded.json) on replay. Only boots 3, 6, 8, 11,
27, 28 and 29 needed zero savings. Direct alone required more than
625,000 ticks (10 ms) in boots 4, 5, 10, 18, 23 and 25. In boot 4
the bound was 2,587,655 ticks, over 41 ms. A change confined to
shaving small fixed amounts off each call cannot recover those tails
at fixed scheduling. In boot 7 the separate direct and batch bounds
were 68 and 1,784 ticks but the combined bound was 26,659, illustrating
why totals must preserve generation pairing.

## Reproduce

Start with the [lab commit](base) and the [recorded SDK](versions)
in a private checkout. The [reader parent](reader-base) has no diff
against that commit for kernel, platform, services, tests/child-spawn,
Makefile or xtask/src/cmd_test.rs. Set MICROKIT_SDK and SEL4_SDK to
the recorded path. Use e for this archive's absolute path. For each
entry in order, start with clean lab sources. Apply one of the following
only for the corresponding profile. Use sporadic for rx, and no patch
for stock or restored. Reverse each patch before moving on.

    gzip -dc "$e/../trace-request-depth/deep.patch.gz" | git apply -
    gzip -dc "$e/sporadic.patch.gz" | git apply -

Run the paired target, substituting test-serial-rx-pressure for rx.
Keep combined output in paired/NAME.log.gz and the Make exit code and
image digest line in NAME.rc and NAME.sha256 respectively.

    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

On the evidence branch run

    make GUEST_OS=none qualification-trace-deep-sporadic-replay
    make GUEST_OS=none qualification-trace-deep-sporadic-screen
    cargo test --locked --offline -p xtask --lib service_cut
    make GUEST_OS=none qualification-trace-bounded-replay qualification-trace-call-series-replay qualification-trace-span-call-series-replay
    taskset -c 24-27 make -k GUEST_OS=none $(cat "$e/regressions")
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Validation and interpretation

[Replay](replay.gz) verified all nine comparison boots, RX pressure
and the restored stock boot. Each comparison used the same 100
generations with interleaved plain and traced work, 64 batch STATUS
outcomes per arm per generation, the original ordered trace delivery
and the unchanged one-second bound. The restored image SHA-256
matched the three stock images. [Screen](screen.gz) returned 2
with zero passing sporadic boots. The [duplicate test](mutation.gz)
returned 2 for duplicate guest timings. To repeat it, copy paired
to a private directory, replace sporadic-2.log.gz there with
sporadic-1.log.gz and set SCHED_WORK to the parent of that copy.
Replay also challenges flags on the wrong service, changed refill
capacity, budget, period and swapped reservations.

The deep boots needed direct savings of 36, 28 and 48 ticks but
the corresponding batch bounds were 73,560, 73,075 and 28,619
ticks per call. The sporadic boots were limited by direct at
100,931, 2,410,104 and 2,188,099 ticks. This makes a small
direct-only optimization insufficient for either series under the
model. Follow up on long gaps in the batch with the deep requester
before attempting a release campaign.

The [first synthetic check](units.gz) failed because the expected
combined cap omitted the direct saving. At cap one the batch
264 − 64 = 200 still misses the strict limit, while the sum
464 − 65 = 399 passes. The corrected test and independent
integer enumeration over 24 sample sets [passed](fixed.gz).
[Three archived campaigns](prior-final.gz) matched their original
failures, including the authority challenge on the bounded campaign.
The [host run](host.gz) passed with 671 focused tests and 155 ignored.
This is a private QEMU experiment and host analysis. No production
schedule or kernel change, new OS gate, physical qualification or
release claim follows.

All 54 [listed replay targets](regressions) passed on the
[final reader](regressions-final.gz).
