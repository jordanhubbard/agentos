# Refill limits on opposite sides of STATUS

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Previous campaign](../trace-span/README.md) ·
[Earlier coupled limits](../trace-coupled/README.md)

Base 4e229c59. Shared Linux i9-14900KF host, QEMU 10.2.1 Arm virt,
one Cortex-A57 TCG vCPU, 2 GiB, Microkit 2.3.1-agentos-e60776ac-cr2
release. No physical execution. Use independent disposable builds
with the same SDK. No scheduler or workload change selected.

## Asymmetric schedules

[Criteria](criteria.txt). The earlier lab reduced both endpoints
to zero or one extra refill. Here the experimental contexts split
40 extra refill entries 1:4 or 4:1, still within their existing
objects. These are separate limits. Neither endpoint borrows any
entries or CPU time from the other. All three roles keep 2 ms per
50 ms. The two experiments and the baseline use 8/32/56, 32/8/56
and 56/56/56 extra refills in requester, driver, collector order.
The table uses the requester count and round as the run ID.

Apply [8](8.patch.gz) or [32](32.patch.gz) to the base using
`gzip -dc "$patch" | patch -p1`. Leave the 56 tree unchanged.
Run in table order without retries or other qualification jobs
started by this experiment. The host also runs unrelated work.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

[Guest counter data](data.jsonl) at 62.5 MHz. Each cell gives
median rate loss / p99 increase in percent. Strict limits are
5 / 10. All nine protocol checks passed. Only 32-3 met all costs.
The asymmetric schedules therefore stop at the pilot stage.

|Run|Direct|Batch|Combined|
|---|---|---|---|
|[56-1](56-1.log.gz)|5.01 / 2.79|-2.81 / 49.14|-3.26 / 48.88|
|[8-1](8-1.log.gz)|2.44 / 106.87|41.92 / -4.64|42.94 / -3.4|
|[32-1](32-1.log.gz)|15.24 / 9.31|2.03 / 23.29|-0.2 / 23.28|
|[32-2](32-2.log.gz)|-15.34 / -1.57|0.58 / 23.23|0.02 / 22.9|
|[56-2](56-2.log.gz)|26.36 / 4.9|49.89 / 19.58|34.78 / 19.59|
|[8-2](8-2.log.gz)|8.77 / 6.1|4.75 / 23.32|5.06 / 24.74|
|[8-3](8-3.log.gz)|-4.42 / -3.15|3.46 / 49.49|1.83 / 49.46|
|[32-3](32-3.log.gz)|-43.97 / -2.11|4.02 / -1.41|4.03 / -1.35|
|[56-3](56-3.log.gz)|3.26 / -0.46|32.53 / 0.79|32.79 / 0.64|

## Verifying the actual configuration arguments

[Fault criteria](check-criteria.txt). The base root checked the
context object size and role policy before reporting successful
binding. A smaller count also fits that object. Change only the
requester's configured count to eight and keep the original claim.
Apply [old fault](old-fault.patch.gz) to the base and
[new fault](new-fault.patch.gz) to this revision in separate trees.
Repeat the paired command above on CPUs 0,2,4,6.

The [old run](old-fault.log.gz) passed with the ordinary pressure
receipt. The [new run](new-fault.log.gz) failed the scheduling
check, exit 2. In the [unmodified run](trace-paired.log.gz) the
root explicitly reports 56/56/56 and flags 0/0/0 alongside the
existing budget and priority record. It compares the same arguments
it passes to ConfigureFlags after successful configuration and
binding. This relies on the trusted root and serial capture. It
does not read back live kernel state or authenticate an image.

The live reader checks the unique refill line immediately before
the priority record. Replay tracks refills_verified in images.json
separately from earlier schedule and priority checks. Using the
[replay procedure](../trace-pump/README.md) with the
[previous logs](../trace-span/series) reproduced timing rows,
authority and existing image fields. [Replay](old-replay.log.gz)
rejected the old series with zero explicit refill records.

## Regression on the revised source

Use separate build trees for the following concurrent suites.

    taskset -c 20-23 cargo test --offline --locked -p xtask
    taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    timeout -k 20 2400 taskset -c 1,3,5,7,9,11,13,15 make gate QEMU_TEST_TIMEOUT=300
    for t in trace-equal trace-slices trace-adjacent trace-early child-late-write
    do
        timeout -k 15 580 taskset -c 24-27 make -j4 "test-$t" QEMU_TEST_TIMEOUT=300
    done
    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300
    for t in trace-paired serial-rx-pressure child-spawn trace-cpu-pair
    do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "test-$t" QEMU_TEST_TIMEOUT=300
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[Rust](final-xtask.log.gz) passed 590, ignored 15. [Host](final-host.log.gz)
passed, optional RemoteOS SDL skipped. Equal work, slices, adjacent,
early notification, late write, paired, RX pressure and ordinary child
checks passed. [Three waves](parallel.tar.gz) passed on 24 concurrent
pressure test instances, eight at a time. [CPU comparison](trace-cpu-pair.log.gz)
passed protocol and failed costs.

All 30 ordinary boots passed [functional checks](series/timings.json),
the one-second deadline and [refill checks](series/images.json).
17 passed direct, 19 batch and 19 combined. Only boots 1, 11, 15,
16, 17, 18, 24, 26, 29 and 30 passed every cost. [Live](campaign.log.gz)
and [replay](offline.log.gz) both failed costs. All timing rows and
auxiliary reports matched excluding replay and result metadata.

[Every direct miss](series/ipc.json) exceeded the p99 threshold even
using traced IPC alone against the full plain time. Two also missed
median rate. Ten of the 13 observed traced p99 operations spent at
least 25 ms inside the interval from requester preparation through
reply validation, including scheduling. This cannot identify the
individual scheduling context responsible. [Optimistic replay](series/post-return.json)
could recover zero additional full passes by removing direct post-return
work. Improving p99 requires addressing earlier delays.

[Negative replay](replay-criteria.txt) used another copy of the
decompressed inputs. In 1.log only, substitute 56/56/8 for 56/56/56
on the root trace refills line and rerun the same replay. The
[reader](altered.log.gz) rejected refill evidence on boot 1 only.
The first comparison found the expected changed log hash. Excluding
that hash and replay metadata, the timing report matched exactly.

The [OS gate](gate.log.gz) passed 47 checks including two-guest VNET
routing and durable reconciliation.
