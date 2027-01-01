# Requester refill capacity under interrupt-bound serial scheduling

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Experimental patch](pilot.patch.gz)

## Which throughput failures could publication alone fix?

The paired campaign now writes two more fields under ipc in
before-publication.json. Both compare against the entire plain
direct operation. direct_crossings identifies the generations reaching
110% of its p99 by STATUS return and afterwards. direct_rates compares
median throughput at return and at the end. It evaluates the 5% limit
using 19 times the sum of the two middle traced values against 20 times
the corresponding plain sum. Equality fails. No duration is subtracted
from the measured verdict. Descheduling, the kernel, driver, client
code and intermediate checks all contribute to the return timestamp.

A miss by return would persist even if all later work took zero ticks,
with earlier observations held fixed. A miss that appears afterwards
only establishes room for improvement. Some validation must still run,
and any real change may affect scheduling.

The [60-boot regression](phase.log.gz) checks the compressed originals,
exit codes, SHA-256 digests and per-boot attribution. For the
[interval series](intervals.json) 24 of 30 boots completed. Nine
missed direct throughput, two already by return. All six direct p99
misses were already present by return. In the [older series](status-reply.json)
29 boots completed but none had the full IPC breakdown. Its ipc
entries stay null, as do those of failed boots.

[Compared with the earlier reader](compare.txt) at 5b9de058,
the 14 other analysis files per series were byte-identical.
Removing the new keys reproduced the earlier before-publication.json
values. Both the [interval](intervals-result.json) and [older](status-reply-result.json)
replays preserved the incomplete-series verdict. Run the following
on the unpatched checkout. Both full replays must exit 2 for the
recorded incomplete series. Check result.json to exclude setup errors.

```sh
set -eu
cargo test --locked --offline -p xtask --lib trace_series::before
make qualification-trace-direct-phases
for name in intervals status-reply
do
    records=$(mktemp -d)
    for i in $(seq 1 30)
    do
        source_file="docs/qualification/dec25/trace-$name/series/$i"
        gzip -dc "$source_file.log.gz" >"$records/$i.log"
        cp "$source_file.rc" "$records/"
    done
    rc=0
    AOS_TRACE_REPLAY="$records" make qualification-trace-paired || rc=$?
    test "$rc" = 2
done
```

## Scheduling trial

The [previous three sporadic requester pilots](../../dec25/trace-irq-refills/)
had two joint passes and one direct median miss. A scheduling context
with 56 extra refills has fewer extra entries than the 64 calls in a
batch. We tested whether more capacity helps this workload. One call
need not consume one refill. No refill queue occupancy was measured.

The pilot increases requester context storage from 1 KiB to 2 KiB,
uses 120 extra refills and sets its sporadic flag. Root additionally
binds the active serial context to its sole UART notification. Both
services retain 56 extra refills and zero flags. All three keep 2 ms
every 50 ms and priorities 150, 225 and 235 respectively. The
comparison to stock changes three things together. It cannot isolate
the effect of any one change. The host checks the private scheduling
receipts and image digests separately from the ordinary campaign.
No isolation or budget donation guarantee follows from this trial.

## Reproduction

Use 110350e0 with the [four-board build setup](../../runbook.md),
Clang 23, release Microkit 2.3.1-agentos-e60776ac-cr2 and QEMU
10.2.1 TCG Arm virt, one Cortex-A57. Use one private build directory
and the order below. Set PROOF to the absolute path of this directory.
Apply the patch only to pilot and RX, and revert with git apply -R
before stock. For each boot retain the combined log, exit code and
system image hash immediately. The mask on this i9-14900KF allows
four logical CPUs. Host compilation and offline checks on other
logical CPUs overlapped some boots. No real-time host guarantee applies.

    gzip -dc "$PROOF/pilot.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

After the last paired boot, substitute test-serial-rx-pressure
for test-trace-paired. RX has separate timing and pressure checks.
Run the [replay](pilot.log.gz) with
`make qualification-trace-sporadic-irq-replay` on the final unpatched
checkout. It checks archive integrity, both image identities, the
schedule and counters, ordered events, pressure, loss, authority and
timing summaries. It rejects altered refill counts, sporadic flag,
IRQ binding, period or priorities. These are functional checks and
do not override measured cost failures.

## Paired observations

Each cell reports median throughput loss and p99 latency increase in
percent. Both must be strictly below 5 and 10 respectively. Negative
values indicate faster traced samples. Maximum drain uses guest ticks
at 62.5 MHz. Stock-1 had a plain direct p99 of 63,262 ticks compared
with 2,914,599 traced, hence the large percentage.

| Run | Direct | Batch | Combined | Max drain |
| --- | --- | --- | --- | ---: |
| stock-1 | 25.18 / 4507.19 | −85.15 / 24.60 | −83.11 / 24.65 | 21808493 |
| pilot-1 | 38.15 / −0.07 | 1.39 / 1.11 | 1.46 / 1.14 | 28179857 |
| pilot-2 | 21.91 / −3.45 | −48.27 / 0.10 | −50.45 / 0.15 | 23536344 |
| stock-2 | 8.71 / −2.69 | 48.31 / 26.55 | 48.41 / 24.95 | 28199008 |
| stock-3 | 3.85 / −34.89 | −0.64 / 2.86 | 0.15 / 2.76 | 18809124 |
| pilot-3 | 7.86 / −0.13 | 0.07 / 17.94 | −0.09 / 17.89 | 31314548 |

All six [paired boots](paired/) passed the protocol and one-second
deadline. Only stock-3 passed all cost limits. The first two pilots
already missed direct throughput at STATUS return. Their full plain
medians were 2,883 and 3,010 ticks while traced medians at return
were 4,442 and 3,731. Pilot-3 had 7,454 plain and 7,633.5 at return,
inside the throughput limit until publication and final checks. This
does not identify the cause of the scheduling delay. Leave the
production schedule unchanged. No pilot qualifies for promotion
to the 30-boot campaign.

The separate [UART pressure run](paired/rx.log.gz) processed 41,608
bytes, denied 1,300 malformed requests and verified four TX checkpoints.
[Replacing pilot-2 with stock-2](swap.log.gz), including its digest
and exit code, failed the image check as required. The [host suite](host.log.gz)
and [18 earlier replay targets](regressions.txt) passed. Direct p99
crossings for the 17 series in the [previous archive](../trace-encoded/archive.txt)
matched exactly after sorting. These replays reuse existing observations.
