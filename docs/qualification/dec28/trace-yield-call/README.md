# Sharing STATUS while the completed child yields

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Boot order](order.txt) · [Lab patch](experiment.patch.gz)

## Hypothesis

The earlier [shared call](../../dec27/trace-call/) passed all six
cost limits in two of three pilots, but [only three of 30](../trace-call-series/)
in a longer campaign. In 13 of 18 batch rate misses the median gap
was near one reservation period. The earlier [child Yield trial](../../dec24/trace-park/)
met both batch limits in three of three boots. Test their combination
against the stock implementation on the same host.

Both arms issue the original eight-word STATUS calls. One non-inlined
function performs the exchange for both loops in the candidate. After
signaling completion a successful child in a nonzero generation uses
seL4_Yield instead of WFE. See the [child disassembly](child.asm.gz)
at 0x400118. Generation zero retains the withheld page test. The
requester, service and collector each have 2 ms per 50 ms. Their
priorities, mappings, queues, message checks, wake policy and one-second
deadline stay unchanged. One Cortex-A57 TCG CPU runs each QEMU virt
boot. The 62.5 MHz guest counter includes time off CPU. Other work,
including host-side checker builds on separate CPUs, overlapped this
experiment. This small comparison cannot attribute a change to either
component or isolate scheduler effects.

## Capture integrity

[Before](before.gz), replay accepted an entire reused sequence of 100
direct-through-drain intervals after changing one generation in each
direct, batch and IPC column. The two captures each passed their
independent summary cross-checks. [After](after.gz), series comparison
includes the ordered drain and adjacent window columns when present.
Reuse across boots is rejected even when the column changes position.
Within one adjacent boot the traced window and drain must agree.
The regression also verifies that two rejected variants do not
contaminate the accepted set and that a fresh variant still enters it.
This detects exact reuse. It cannot prove independence or authenticity.

A [second regression](phase-before.gz) found a truncated p99 tag
ignored in a historical peak-only report. The [updated reader](phase-after.gz)
checks phase order and decimal representation, including the two
peak rows before the two optional p99 rows. It still accepts clean
historical reports. The tests include prefixed, duplicate, reordered
and damaged reports. Live capture and replay use the same parser.

## Decision

Keep stock. Each boot measured 100 generations with one direct and
64 batch calls per arm. All 78,000 calls and the pressure, ordering,
loss, recovery and deadline checks completed. Maximum direct-through-
drain time was 46,695,774 ticks (747.13 ms). The separate candidate
[RX pressure run](paired/rx.log.gz) passed. Both configurations missed
at least one cost target on every boot. No candidate was promoted and
no new 30-boot series was started.

The [replay](replay.gz) compares the traced arm to the original plain
arm of that boot. Cells give median rate loss / p99 increase in percent.
Both must be strictly below 5 / 10 for each scope. Negative values
favor tracing. Comparisons use integer ticks before rounding.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[stock-1](paired/stock-1.log.gz)|−15.28 / 835.87|2.87 / 3.03|3.16 / 3.09|
|[yield-1](paired/yield-1.log.gz)|12.61 / −4.11|24.22 / 23.24|3.59 / 23.20|
|[yield-2](paired/yield-2.log.gz)|1.58 / −0.67|0.88 / 35.36|1.52 / 35.14|
|[stock-2](paired/stock-2.log.gz)|1.61 / 636.29|−8.15 / 57.55|−8.11 / 56.78|
|[stock-3](paired/stock-3.log.gz)|2.17 / −11.45|4.25 / 0.71|5.19 / 0.40|
|[yield-3](paired/yield-3.log.gz)|7.37 / −83.91|−19.42 / −2.82|−427.90 / 9.61|

Combined ranks use per-generation sums. In yield-3 their medians
were 2,562,992 plain and 485,504 traced ticks. The large reciprocal
rate difference illustrates how separately ranking each segment can
obscure a shift across a scheduling period. The direct median still
missed. Holding other observations fixed, shaving up to 77 ticks
per traced call after return would suffice on yield-3. Even removing
all direct work after IPC return cannot rescue yield-1 or yield-2.
The 77 ticks are a sensitivity calculation, not a measured saving.

## Reproduction

Use the four-board SDK in versions.txt, a private checkout, the
[lab setup](../../runbook.md) and PROOF set to this directory's absolute
path. In a separate checkout at the base, apply the decompressed
regression.patch.gz and phase-test.patch.gz to reproduce the two
previous failures. Run the filtered tests below. Use the revised
tree without those patches for the passing versions.

For live runs follow order.txt. Use the base for stock boots and
apply the decompressed experiment.patch.gz with git apply only in
the disposable candidate checkout. The checker changed during the
trial. All archived logs were rechecked with the final reader.
Host timing varies. The experimental child and requester changes
are excluded from the current build.

```sh
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
# Candidate only
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

# Current tree
cargo test --locked --offline -p xtask --lib changed_totals_cannot_reuse_one_ipc_or_drain_column
cargo test --locked --offline -p xtask --lib direct_p99_tracks_second_observation_with_stable_ties
make -j1 GUEST_OS=none qualification-trace-yield-call-replay $(cat "$PROOF/targets.txt")
cargo test --locked --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make -j1 test-child-spawn test-child-late-write QEMU_TEST_TIMEOUT=300
```

The [33 regression targets](regress.gz) include replay of the earlier
30-boot series. That check passes only if it reproduces the archived
cost failure. Historical measurements remain separate from the six
new pilots.

The [xtask suite](tests.gz) passed 687 tests with 81 ignored. It
includes all three historical adjacent boots and rejects reuse of
their plain windows as batch totals. The [withheld read](test-child-spawn.gz)
and [revoked write](test-child-late-write.gz) tests passed with stock
guest code and the revised host reader. These Arm QEMU observations
provide no physical timing or formal assurance.
The final [host regression](host.gz) also passed.
