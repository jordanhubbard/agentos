# Retained scheduling context with a smaller burst

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [SDK, kernel and host](versions) ·
[Launches](order) · [Captured logs and hashes](paired/)

## Decision

Keep production unchanged. The yielding policy shortened all three
observed lifetimes, but only yield2 met all six tracing costs. The
[screen](screen.gz) exited 2. No candidate warranted a new 30-boot
campaign. The [previous stock campaign](../trace-bounded/) remains
failed. These diagnostics do not establish an OS or hardware guarantee.

| Boot | Elapsed s | Charged µs | Peak excess µs | Direct | Batch | Combined |
|---|---:|---:|---:|---:|---:|---:|
|long1|91.6735|536360|9633|5.55 / −31.86|−1867.23 / 32.02|−1829.91 / 31.90|
|short1|13.7217|91611|0|5.06 / 455.22|−30.33 / −0.75|13.14 / 24.04|
|yield1|11.4527|13961|0|4.23 / 185.27|85.27 / 1.23|85.09 / 1.16|
|yield2|11.7647|14152|0|3.65 / −98.68|−29.50 / −6.14|−39.75 / −6.13|
|short2|15.6295|105116|0|3.66 / −78.37|9.72 / 46.58|10.72 / 46.55|
|long2|87.7838|481595|9214|2.63 / 9289.56|−3.42 / 0.08|−3.32 / −0.25|
|long3|90.7320|510494|9735|−0.69 / −88.01|40.79 / 99.30|28.34 / 99.34|
|short3|14.1004|98895|273|1.93 / 2783.01|0.87 / −8.74|5.68 / −8.73|
|yield3|11.9442|14783|0|1.12 / 4916.34|30.43 / 78.11|36.00 / 78.10|

Elapsed covers generation one through teardown of generation 100.
Peak excess is cumulative charge above the earned rate, floored at
zero. Cost pairs show median throughput loss / p99 increase in percent.
Negative means faster. Each comparison uses the same boot's plain arm,
strict limits of 5 / 10 and unrounded ranks.

All three yielding runs met direct median throughput. On yield1 and
yield3 the traced IPC alone already had p99 of 46,769 and 2,776,451
ticks, respectively, against full plain p99 of 18,295 and 55,351.
Even a zero-cost writer after those calls would miss both tails at the
observed baseline. On yield2 the full plain p99 was 2,697,872 ticks.
That large denominator matters when interpreting its pass.

The [stall](paired/stall.log.gz) kept generation 50 silent. Timeout
accounting recorded 125,922,791 ticks and the remaining 50 children
completed. Total charge was 29,416 µs over 14.7761 guest seconds.
[Stock](paired/stock.log.gz) restored image 659b03f7 and passed the
protocol. It missed batch and combined median costs (80.52% and 79.72%).

[Replay](replay.gz) passed all five Make targets below, including
the bounded replay's deliberate authority rejection. [Host tests](host.gz)
passed with 660 xtask tests and 144 ignored. The checker rejects a
one-microsecond first-prefix excess, swapped reservation receipts and
substitution of a diagnostic image into stock evidence.

## Question

The [original retained context](../../dec28/trace-context-reuse/)
limits cumulative CPU across child replacement, but a completed child
can spend the rest of its budget waiting. The [interval measurements](../trace-interval-cpu/)
found completed children still executing during some long direct calls.
A [fresh context with Yield and word copies](../trace-yield-words/) missed
the tracing limits. This experiment keeps the original byte writer and
tests the lifetime of a single scheduling context across 100 replacements.

| Policy | Child CPU reservation | After signalling |
|---|---|---|
| A, long | 10,000 µs per 1,000,000 µs | WFE loop |
| B, [short](short.patch.gz) | 1,000 µs per 100,000 µs | WFE loop |
| C, [yield](yield.patch.gz) | 1,000 µs per 100,000 µs | Yield loop |

Each retains one percent of one CPU. Under MCS the pinned kernel's
[handleYield](../../../../vendor/sel4/src/api/syscall.c) charges the
remaining head refill but restores the consumption counter to exclude
the surrendered time. A malicious child need not cooperate. Root creates
one scheduling context outside the generation pool and withholds
SchedControl. The parent checks unbinding, revocation and stale slots.
The terminal generation-zero withheld-page probe is unchanged.

One Cortex-A57 TCG vCPU runs seL4 Arm virt. Each measured generation
has a plain and traced direct STATUS and two 64-call batches with
alternating order, pool pressure and a one-second deadline through drain.
The paired workload and service budgets stay fixed. Independent of that
deadline, an unresponsive child has a two-second completion wait after
both arms. The 62.5 MHz guest clock can include host descheduling.
This is a shared Linux host. No physical latency inference follows.

## Accounting

At every prefix require total charged microseconds at most one initial
burst plus floor(elapsed ticks / 6,250). Reducing the initial burst
must not change the 10,000 microseconds earned per second. The checker
requires all 100 generation numbers, cumulative times covering both
arms, consistent consumption and a final charge above one burst.
It also requires a positive charge and the full wait within the stalled
generation. This bound applies to prefixes from launch. It cannot
establish arbitrary sliding-window guarantees or account for the
parent's own CPU time.

## Reproduce

For the offline evidence use the current tree.

    make GUEST_OS=none qualification-trace-retained-burst-replay qualification-trace-context-reuse-replay qualification-child-timeout-replay qualification-trace-yield-words-replay qualification-trace-bounded-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-retained-burst-screen

Replay checks the captures. The screen additionally requires a short
policy that meets the direct, batch and combined limits in each of
three ordinary boots and has no longer total elapsed time than the
corresponding long control. A screen pass alone would still leave the
independent 30-boot requirement.

For new measurements use a clean disposable checkout at the recorded
base with matching submodules. Copy the two compressed patches outside
that checkout and set D to their absolute directory. Set both SEL4_SDK
and MICROKIT_SDK to the SDK in versions. Set CARGO_NET_OFFLINE=true
with dependencies cached and TMPDIR=/var/tmp. Use these calls in the
recorded ABCCBAABC order. For A omit both patch commands. For B use
variant=short and for C use variant=yield. Patch once per launch and
reverse before the next launch. Archive logs and exit codes independently.

    variant=short
    gzip -dc "$D/$variant.patch.gz" | git apply -
    timeout -k 10 540 taskset -c 8,10,12,14 make -j4 test-child-budget-reuse QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$D/$variant.patch.gz" | git apply -R -

The first long control used a 600 second host timeout. For the tenth
launch apply the yield patch, substitute test-child-budget-timeout and
reverse the patch. For the eleventh run test-trace-paired from clean
sources. The temporary host changes in the two patches only implement
the short accounting test at base. Keep the current validator for
archived evidence. The patches are specific to the retained serial tests.
