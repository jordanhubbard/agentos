# Shared STATUS call with in-place paired decisions

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source, images and tools](versions) ·
[Live output](live.log) · [Verdict](series/result.json)

**Keep stock.** The [shared call alone](../trace-call-series/) met
direct limits in 20 of 30 boots. The [in-place pilot](../trace-pair-span/)
met batch and combined limits in all three paired boots. This separate
[candidate](candidate.patch.gz) combines the two. It retains the full
STATUS frame, both releases and one wake per pair. All six cost limits
held only in boots 14 and 18. The live Make exit was 2.

## What ran

Thirty sequential QEMU Arm virt boots used one Cortex-A57 TCG vCPU
each, ordinary clock, 62.5 MHz guest counter and the original active
reservations of 2 ms per 50 ms. Each of 100 generations per boot ran a
direct STATUS call and a 64-call batch on both arms, alternating order.
There were 390,000 measured calls. All launches count. The live run
took 1,226.028 s on a shared host. No other local tests were launched
by this campaign during collection.

All 30 passed [pressure and authority](series/authority.json), ordered
decisions, 32 stalled losses and recovery, [image, service and scheduling
checks](series/images.json) and [summary matching](series/summaries.json).
Peak direct-to-drain time was 37,741,602 ticks, 603.87 ms against 1 s.
These observations establish neither physical timing nor formal assurance.

## Where the costs failed

The first two columns show medians of per-boot ratios from
[timings.json](series/timings.json). The thresholds apply independently
on each boot. A rate loss of exactly 5% or p99 increase of exactly 10%
fails. A boot may miss both. See [boot numbers](series/costs.json).

| Scope | Median rate loss | Median p99 increase | Rate misses | p99 misses | Pass both |
| --- | ---: | ---: | ---: | ---: | ---: |
| Direct | 6.06% | 1.69% | 16 | 9 | 8 |
| Batch | 3.23% | 22.74% | 12 | 21 | 6 |
| Combined | 3.38% | 22.76% | 13 | 18 | 6 |

The previous shared-call series had 25.73% median batch rate loss
and 16 batch p99 misses. These separate campaigns have different
images and host conditions. They cannot isolate the effect of a copy.
Nine direct rate misses and eight direct p99 misses already occurred
[by IPC return](series/before-publication.json). Holding observed IPC
and batch times fixed, removing every tick [after direct IPC](series/post-return.json)
would add only boot 11. Further work needs to address time inside IPC
and batch scheduling. Guest elapsed ticks include descheduling.

## Replay and regression

The [campaign reader](../../../../xtask/src/qualification/trace_campaign.rs)
was added after collection. It ranks raw tick pairs independently,
sums within generation before sorting and cross-checks the decision
against the existing gate. Each costs.json was generated on replay.
It reports incomplete observations separately and cannot establish
authority or scheduling. The [replay](replay.gz) compares both sets
of 30 transcripts, including the old controls, with stored reports.
A green replay requires reproducing the M3 failure. The [duplicate
challenge](duplicate.gz) copied boot 1 over boot 3 in disposable replay
storage. The reader rejected boot 3, reported 29 functional launches
and retained the required count of 30.

[Host](host.gz) and [xtask](xtask.gz) tests passed, including exact
cutoffs, fractional medians, outliers in distinct generations and
missing observations. A separate [restored stock boot](restore.gz)
matched the stock image hash and passed functional checks. It missed
cost limits in every scope. It is excluded from the series. No kernel,
service, default requester or device authority changes were retained.
The full OS gate was outside this hosted measurement change.

## Reproduction

Use the [Arm setup](../../runbook.md) at the base in versions in a
clean disposable checkout with candidate.patch.gz copied to the path below.
Preserve the evidence directory printed by
the launcher, including launches that fail. Reverse the patch before
running the stock control. Run replay targets on the updated revision.

```
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset AOS_TRACE_REPLAY AOS_TRACE_ICOUNT AOS_SCHED_PROBE AOS_SCHED_OUT
patch=docs/qualification/dec28/trace-span-call-series/candidate.patch.gz
gzip -dc "$patch" | git apply -
rc=0
timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired || rc=$?
sha256sum _build/qemu_virt_aarch64/{loader.elf,agentos.img}
gzip -dc "$patch" | git apply -R -
echo "$rc"
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-trace-call-series-replay qualification-trace-span-call-series-replay qualification-trace-pair-span-replay policy-check
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check && cargo test --locked --offline -p xtask
```

The [first clean export](no-git.gz) lacked Git metadata required by the
qualification launcher. Both archived campaigns [replayed](clean.gz)
after initializing a disposable local Git repository over those sources,
with the Arm SDK variables unset. Use a Git checkout for replay.
