# Separate requester and serial replenishment periods

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Boot order](order) · [Lab revision](base) ·
[Tools](versions) · [Raw receipts](paired/)

## Question

The [long requester control](../trace-deep-irq/) met direct p99 three
times but missed batch p99 every time in that comparison. The IRQ
binding variant had a separate one-way Send stall. Can a shorter
serial period help the batches without relying on budget donation?
Use independent active scheduling contexts. Each role retains a 4%
nominal CPU reservation, 56 extra refills, zero flags and the same
priority. The 25 ms period also halves the serial burst. This is a
joint burst and period change. The guest clock measures elapsed time
through scheduling, including time the host spends elsewhere.

| Profile | Requester budget / period | Serial | Collector |
|---|---:|---:|---:|
| stock | 2 / 50 ms | 2 / 50 ms | 2 / 50 ms |
| [deep](../trace-request-depth/deep.patch.gz) | 4 / 100 ms | 2 / 50 ms | 2 / 50 ms |
| [asym](asym.patch.gz) | 4 / 100 ms | 1 / 25 ms | 2 / 50 ms |

One Arm virt TCG vCPU, release seL4 MCS, 62.5 MHz guest counter.
Both arms run the same STATUS path under pool pressure with alternating
order. Each of 100 generations has one direct call and 64 batch calls
per arm, including four denied slots per batch. One notification
serves both traced records. Keep the one-second direct-to-drain limit.

## Reproduction

Use a fresh private Linux clone at the revision in base for launches.
Use the pinned SDK and vendor revisions from versions, populated
offline Cargo cache and the same QEMU. Use this directory outside
that clone as e. Set MICROKIT_SDK and SEL4_SDK to the recorded SDK,
CARGO_NET_OFFLINE=true and TMPDIR=/var/tmp. Create a fresh SCHED_WORK
directory outside the lab with an empty paired subdirectory. Run from
the unmodified clone for stock and restored. For asym and rx apply
asym.patch.gz. For deep apply ../trace-request-depth/deep.patch.gz.
Apply exactly one patch per trial with gzip -dc piped to git apply.
Reverse it with git apply -R before the next run. Reproduce the
[recorded order](order), setting n to each first column.

```sh
f="$SCHED_WORK/paired/$n"
target=test-trace-paired
if test "$n" = rx; then target=test-serial-rx-pressure; fi
rc=0
timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
echo "$rc" >"$f.rc"
gzip -n "$f.log"
test "$rc" = 0 || exit "$rc"
sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
```

Use the submitted reader for replay. Leave SCHED_WORK set for fresh
captures. Unset it to use the archive. Run the cost screen separately
from replay. A valid archive can fail the cost test.

```sh
make GUEST_OS=none qualification-trace-asymmetric-replay
make GUEST_OS=none qualification-trace-asymmetric-screen
cargo test --offline --locked -p xtask --lib private_period_image -- --nocapture
```

## Costs

Each cell shows median throughput loss / p99 latency increase in
percent. Negative values favor tracing. Require both unrounded results
strictly below 5 / 10 for all three scopes in every boot. Last column
gives maximum direct-to-drain age in milliseconds.

| Trial | Direct | Batch | Combined | Drain ms |
|---|---:|---:|---:|---:|
| asym-1 | 5.58 / -23.7 | 45.5 / 49.07 | 45.47 / 50.24 | 372.94 |
| deep-1 | -0.12 / 2.32 | -35.64 / 34.02 | -34.42 / 4.14 | 457.62 |
| stock-1 | -9.42 / -92.22 | 4.72 / 42.12 | 1.87 / 42.66 | 248.61 |
| deep-2 | 4.06 / 112.64 | -0.28 / 21.27 | 1.06 / 21.34 | 395.76 |
| stock-2 | -10.66 / -96.04 | -0.85 / -32.93 | -0.74 / -32.89 | 248.96 |
| asym-2 | 6.61 / -1.1 | 42.95 / 45.71 | 42.11 / 45.47 | 125.26 |
| stock-3 | 0.86 / 174.64 | 82.53 / 98.76 | 82.52 / 98.7 | 201.13 |
| asym-3 | 7.19 / 33.11 | 40.45 / 45.84 | 40.05 / 45.84 | 326.65 |
| deep-3 | 1.68 / 9.23 | 4.78 / 20.03 | 3.9 / 18.77 | 450.97 |

All nine paired boots completed. Stock passed once. Deep and asym
passed zero times. Every asym boot missed direct median throughput
and both limits for batch and combined. All three also had lower
traced batch throughput than plain by more than 40%. Stock itself
varied widely. The runs do not establish that changing one budget
alone caused the difference. Keep the production schedule and
[prior failed campaign](../../dec29/trace-bounded/) unchanged.

## Receipt separation

[Before](before.gz), replacing only the reported periods in asym-1
with stock allowed the ordinary per-boot reader to accept the
resulting log. This did not demonstrate acceptance of 30 boots.
[After](after.gz), the per-boot reader rejected the same edit and
its deep counterpart. [Control](control.gz) also required the original
stock log to remain acceptable. The final guard checks both diagnostic
images too. This is an exclusion list for known images. It relies on
trusted capture and storage. It cannot authenticate a replacement of
both image receipt and serial data.

## Follow-up timing probes

The original arms report a whole batch. They cannot by themselves
locate time before or after Signal. After the RX and restoration
boots, apply the asym patch for each spans row in order, substituting
`test-trace-slices` for the paired target. Reverse the patch again and
run the ordinary target for final. Instrumentation changes the image
and may change scheduling. These runs never count toward the screen.

### Archive challenges

For each challenge, copy the nine ordinary timing trials (log.gz, rc,
sha256) to paired in a fresh SCHED_WORK. Overwrite asym-2 with the three
files for deep-1 to reproduce [swap](swap.gz), or with asym-1 to reproduce
[duplicate](duplicate.gz). The replay must reject the mixed image and
the duplicate timing series respectively before trying to read the RX
or phase records. The two tests above used only these nine trial files.

To repeat the older [regression set](regressions), set e to this
directory and unset SCHED_WORK before the first command.

```sh
taskset -c 20-23 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
taskset -c 20-23 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

### Measured tail sensitivity

Each cell gives batch median loss / p99 growth in percent for these
three instrumented boots. The last columns subtract the named elapsed
phase within each traced sample before reranking all 100 samples.
The plain arm and direct intervals remain fixed. Signal ends at the
first requester timestamp on return from seL4_Signal. Wait extends
from there to the batch finish sample, including any yields, collector
work, preemption and host descheduling during that interval.

| Boot | Observed | Remove signal | Remove wait | Remove both |
|---|---:|---:|---:|---:|
| spans-1 | 3.95 / −1.23 | 2.74 / −1.54 | 0.94 / −1.23 | −0.03 / −1.54 |
| spans-2 | 12.88 / 36.26 | 11.83 / 36.00 | −0.05 / −27.57 | −1.05 / −30.76 |
| spans-3 | 4.72 / 79.67 | 3.93 / 79.38 | 1.69 / −6.25 | 0.86 / −6.64 |

Three, eight and four wait intervals respectively reached 25 ms.
No signal interval did. In these observations, eliminating all
Signal-to-resume time would leave both batch misses in place.
Eliminating the subsequent wait would bring all three instrumented
batches and combined windows inside both limits. This is a sensitivity
calculation. Dropping the wait would abandon the drain guarantee.
A follow-up should distinguish late collector completion from delayed
requester execution after tail publication under these same periods.
The original three asym boots lack these timestamps. Their much larger
rate losses cannot be attributed to this wait from the probes alone.

## Checks

All 15 QEMU Make launches returned zero. RX pressure and recovery
passed. Both restorations matched the fresh stock image. The [full
replay](replay.gz) accepted the evidence and recomputed the results.
The [cost screen](screen.gz) exited 2 with zero of three candidate
passes. No candidate promotion or new 30-boot campaign. [Final guard
test](full.gz) passed with both additional image substitutions.
[Host](host.gz) passed with 683 focused tests, 172 ignored.
[Historical regression](archive.gz) passed both Make invocations covering
74 targets. [Earlier run](prior.gz) preceded the additional diagnostic
exclusions. Production OS sources are unchanged. This is host-side
qualification work. No fresh OS gate or physical test was run.
