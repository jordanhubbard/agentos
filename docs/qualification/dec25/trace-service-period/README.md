# Serial service period and drain latency

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
Keep the ordinary scheduler and wait policy. The only target change here
is diagnostic output under AGENTOS_TRACE_SLICES.

## Paired pilots

[Criteria](criteria.txt) and [individual results](costs.tsv). Each cell
in the TSV reports median rate loss / p99 latency increase in percent.
Each boot must stay strictly below 5% / 10% for direct, batch and combined
measurements. All 18 paired boots passed the pressure protocol and one
second deadline. Zero met every cost limit. No candidate advanced to 30.

The first nine used ddb74137 with the [scaled requester](../trace-scaled/README.md)
at 8 ms per 200 ms with 248 extra refills. Collector stayed at 2 ms per
50 ms. Each serial reservation has the same nominal 4% share and 56 extra
refills. The scaled control passed direct costs once in three, so the
earlier three passes did not reproduce consistently.

|Serial budget / period (ms)|ID|Direct passes|Batch passes|Combined passes|
|---|---|---:|---:|---:|
|2 / 50|scaled|1|0|1|
|1 / 25|sp25|2|0|0|
|0.5 / 12.5|sp12|2|0|0|

## Where the traced batch ends

[Diagnostic criteria](slice-criteria.txt) and [captures](slices/).
Nine separate diagnostic boots passed. The v2 reader requires one
signal-slices row per generation. After decision 64 the requester
already reads the counter immediately before Signal, on resuming, and
after checking consumption. Save those offsets after timing, then emit
them after the run. Preserve all original in-loop work and deadlines.
The first interval includes append and bookkeeping. The second can include
collector work or descheduling. The last includes observing the shared
tail, any yields and waiting to run. None measures CPU time alone.

Each cell gives total ticks across 300 generations / number of intervals
at least 25 ms. The guest counter runs at 62.5 MHz.

|ID|Decision 64 to Signal|Signal to resume|Resume to finish|
|---|---:|---:|---:|
|scaled|145368 / 0|10939461 / 2|114276033 / 26|
|sp25|113550 / 0|16228174 / 2|318608470 / 48|
|sp12|629192 / 0|8004984 / 0|234487501 / 17|

91 of 95 long phases were after resumption. This cannot distinguish
a late tail update from a late requester observing an earlier update.
The next useful measurement is to timestamp the collector's release
store relative to that same requester's yield and return. These data
cannot explain direct IPC spikes before publication.

## Poll before yielding

[Criteria](poll/criteria.txt) and [captures](poll/). Return to ordinary
2 ms per 50 ms for all roles and 56 extra refills. Compare immediate
yield (base) with checking for consumption for at most 100 or 500 us
from resumption before falling back to yield (p100, p500). The window
does not restart on each iteration. The one second limit still runs
from the direct request. Batch costs passed once for base, once for
p100 and never for p500. Direct p99 missed on all three p100 boots.
Extra polling consumes requester budget and lacks a demonstrated benefit.

## Reproduction

Shared Linux i9-14900KF, Ubuntu clang 21.1.8, QEMU 10.2.1 Arm virt,
one Cortex-A57 TCG vCPU, 2 GiB, release Microkit 2.3.1-agentos-e60776ac-cr2.
Host regression and gate jobs overlapped some pilots. Do not infer
hardware timing or a causal schedule effect from these small samples.

Use separate disposable source trees per profile. Set PROOF to this
directory's absolute path. For the first nine use ddb74137. For the
diagnostic and polling runs use the revision containing this report.
Apply one compressed patch per tree, no patch for base. Select the
schedule patches in this directory for paired and diagnostic period
tests, or poll/p100.patch.gz and poll/p500.patch.gz for the final group.
Run one launch at a time in order ABC, CAB, BCA for A/B/C equal to
scaled/sp25/sp12 or base/p100/p500. Use test-trace-slices only for
the diagnostic group. Retain both output streams, status and image hash.

    gzip -dc "$PROOF/$profile.patch.gz" | patch -p1
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

Run from the unpatched revision containing this report.

    make qualification-trace-service-period-replay
    make qualification-trace-admission-replay
    cargo test --offline --locked -p xtask
    make test-host
    make gate

[Replay](replay.log.gz) verifies the nine schedule pilots and nine
diagnostic captures, image receipts, role bindings, timing uniqueness,
metrics and exact reconciliation of the three intervals with the
post-decision total. Polling pilots are separate. In private copies
of slices/scaled-1.log.gz replacing the first Signal offsets with
1 and 2 or changing after_resume in the printed JSON both failed
replay as expected. See [clock](regression/clock.log.gz) and
[summary](regression/summary.log.gz). Legacy v1 is for tests of archived
data only. The live reader rejects it.

[Host tests](regression/post-host.log.gz) passed except the optional
RemoteOS SDL check without a binary. [Rust](regression/post-xtask.log.gz)
had 592 passes and 18 ignored. Both dedicated replay commands passed
separately including [prior admission evidence](regression/admission.log.gz).
[OS gate](gate.log.gz) passed with 47 PASS markers including two-guest
VNET. It ran on the same target and live reader while the offline
period replay and its Make rule were being added.
