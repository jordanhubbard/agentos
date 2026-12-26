# Exact fixed-pressure STATUS replies

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Experimental patch](exact.patch.gz)

## Trial

The fixed requester can issue only two kinds of STATUS queries. The
collector owns slot zero throughout this probe. The parent queries
either that foreign slot or its own idle slot. Compare every returned
word and all four transport fields with the expected outcome selected
by the requested slot. This folds frame and idle-slot validation into
a single mismatch reduction. Keep the ordinary reader for clients with
active counters. Keep reply validation inside the measured region for
both arms, including the original application checks.

Use bf89d234, the [lab setup](../../runbook.md), Clang 23, Microkit
2.3.1-agentos-e60776ac-cr2 four-board and QEMU 10.2.1 TCG Arm virt
with one Cortex-A57. Use one private build directory throughout.
PROOF is the absolute path of this evidence directory. Apply the
patch for exact only, reversing it for stock. Preserve the indicated
order and exit codes, even when costs miss. For each launch run

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

Keep 100 generations under pool exhaustion, 64 ordered batch decisions
per generation, 32 full-ring drops, recovery and the one-second limit.
The 62.5 MHz guest counter includes descheduling on the shared Linux
host. The host also ran replay and host checks during this series.
A replay pass checks consistency independently of the cost verdict.

## Replay identity

Replacing all three duo loader digests with the stock digest used to
pass the [old checker](before.log.gz). The [new checker](after.log.gz)
compares the loader, OS and bounded PL011 capture mode on every receipt
of the pinned scan, tags, blend, duo and exact comparisons. Older
unpinned series retain their existing checks. A manifest match does
not authenticate the machine that generated a transcript.

    dir=$(mktemp -d)
    cp -r "$PROOF/../trace-duo/paired" "$dir/"
    for f in "$dir"/paired/duo-*.log.gz; do
      gzip -dc "$f" | sed 's/07bc4daf2b0e2155f71be323b70a8e4c71d7856082d45453de21b86156e82fde/e0b9a35a48681206c302da9f9113b6aafe8ffd9b1076956e7777b4387f7fa055/g' | gzip -nc >"$dir/change.gz"
      mv "$dir/change.gz" "$f"
    done
    make qualification-trace-duo-replay SCHED_WORK="$dir"

The last command must fail on duo-1. The [first tags replay](missing.log.gz)
lacked the archived receipts in the local build copy. Use the original
evidence checkout for each replay or set SCHED_WORK to the matching
absolute evidence directory.

## Results

[Six paired boots](paired/) passed functional checks across 600
generations. [Recompute](replay.log.gz) with
`make qualification-trace-exact-replay` from the evidence checkout.
Each cell gives median rate loss / p99 latency increase in percent.
Negative values indicate improvements within that boot.

| Launch | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 20.67 / −1.40 | 5.57 / 24.63 | 5.41 / 24.44 |
| exact-1 | −15.57 / 602.06 | 49.06 / −6.28 | 49.07 / −6.28 |
| exact-2 | 10.12 / −91.88 | −0.32 / −1.25 | −0.29 / −1.46 |
| stock-2 | 26.15 / 680.71 | 1.11 / −3.73 | 1.27 / −3.69 |
| stock-3 | 2.16 / −15.19 | 30.27 / 1.37 | 30.05 / 1.37 |
| exact-3 | 24.50 / −1.56 | −0.14 / 25.85 | −0.10 / 25.92 |

Zero boots on either build passed all six costs. Keep the original
requester. No new 30-boot campaign or aggregate claim. The
[experimental disassembly](exact.asm.gz) shows the direct call at
0x402d64 followed by comparisons and reduction before the timestamp
at 0x402df0. Compare the [stock code](stock.asm.gz). Removing all
measured time after that return timestamp while holding IPC durations
fixed would still leave 568.78% direct p99 increase on exact-1 and
7.15% and 21.33% direct rate loss on exact-2 and exact-3 respectively.
These are sensitivity calculations on the same samples. They do not
separate kernel time from descheduling or predict physical latency.

With the patch applied, [make test-log-ring-host](rings.log.gz)
passed, including 1,536 single-bit mutations across both response
types and two wrong-slot checks. [make test-host](host.log.gz) passed
on the replay changes with the SDL helper, 548 main xtask tests
passing and 22 ignored. The following eleven replay targets passed
separately. Their logs are replay-NAME.log.gz.

    for name in release reset tune blocks pack edges joint scan tags blend duo; do
        make "qualification-trace-$name-replay" || exit 1
    done

The [identity unit test](unit.log.gz) checks both digests, legacy
capture and an incorrect capture limit. The [RX run](rx.log.gz)
verified 41,608 bytes, 1,300 rejections and four TX checkpoints.
The [old injection](old-fault.log.gz) no longer matched driver context.
With the [refreshed fault](counter.patch.gz), reporting one received
byte on the idle slot [failed](invalid.log.gz) as required with
`FAIL unexpected fixed status reply` and Make status 2. Neither extra
boot contributes to the paired timings.

    gzip -dc "$PROOF/exact.patch.gz" | git apply
    make test-log-ring-host
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
    gzip -dc "$PROOF/counter.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

Use a disposable build for these commands. Both target changes remain
experimental. The committed implementation only changes replay and tests.
