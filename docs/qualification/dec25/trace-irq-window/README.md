# Trace collection with repeated PL011 bursts

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Prior IRQ context trial](../trace-donor/README.md)

## Separate schedule experiment

Changing the service budget attribution had previously helped the
batch path while individual calls missed p99. The [private patch](native.patch.gz)
also shortens the requester's budget and period to 1 ms per 25 ms.
The serial scheduling context is bound to its IRQ notification
after startup binding. Collector and serial retain 2 ms per 50 ms.
Extra refills, priorities, fixed pressure, full-frame protocol and
time limits remain unchanged. The root and launcher use a distinct
post-bind receipt. This trial checks binding and behavior. It does
not measure which context funded each dispatch.

Keep the ordinary schedule. All three paired boots passed protocol
checks, but only trial 2 met every cost limit. Each column shows
median rate loss and p99 increase in percent. Strict limits are
below 5 and 10. Negative numbers indicate faster traced measurements.

|Trial|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](1.log.gz)|12.28 / 0.91|−26.48 / −27.24|−26.44 / −29.58|
|[2](2.log.gz)|1.58 / 0.96|0.40 / −49.29|0.48 / −38.17|
|[3](3.log.gz)|1.75 / −0.77|0.44 / 19.75|0.44 / 19.79|

The [ordinary-size RX trial](rx.log.gz) also passed on this private
schedule. Only the active production driver is used below.

## Repeated input on the ordinary schedule

Run `make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300` from the
repository root with the [Arm setup](../trace-collector/README.md#setup).
This is a dedicated test image with the existing authorized RX test
slot. No new page, IRQ or production input authority is granted.
The host injects 1024 bytes after each tagged batch from 10 through
29 and 50 through 69. The producer checks STATUS before READ so the
fallback poll during READ cannot supply missing status counts.

|Generation|Cumulative byte count|Expected read|
|---|---:|---|
|40|20480|Oldest 511 bytes of the first window|
|90|40960|Oldest 511 bytes of the second window|
|95|41600|Oldest 511 bytes of the following 640-byte burst|
|99|41608|All eight recovery bytes|

The dropped-input flag must remain set after the first overflow.
Each retained byte, private page sentinel, paired serial decision,
pressure lifecycle, stalled collector and recovery are checked.
The 100 direct pairs and 100 batch pairs keep the one-second deadline.
The guest clock includes scheduling. These receive tests exercise
overload on QEMU. They cannot establish physical IRQ rates, DMA safety or a cost
qualification series. The repeated bursts do not establish resistance
to an unbounded interrupt storm.

|Active run|Maximum combined plain ticks|Maximum combined traced ticks|Maximum time through consumption in ticks|
|---|---:|---:|---:|
|[1](pressure1.log.gz)|46993296|31460112|46939543|
|[2](pressure2.log.gz)|15572346|18763532|21916426|
|[3](pressure3.log.gz)|15821298|28036401|28297142|

All three passed. The longest observed consumption interval was
751.033 ms at 62.5 MHz. A [one-byte omission](short.patch.gz) in the
generation 29 burst on the same guest image [failed](short.log.gz)
at the first checkpoint with count 20479 and flags 16. The two later
runs used the restored sender. [Standard RX](standard.log.gz) passed
on its own image. The [replay test](../../../../xtask/src/qualification/trace_register.rs)
requires matching loader and system image for all four high-input
runs, checks phase order, authority, recovery and timing summaries,
and excludes the experimental and RX boots from ordinary cost claims.

## Reproduction

Pilot base 954edf09, Arm virt, Cortex-A57, QEMU 10.2.1 TCG,
Microkit 2.3.1-agentos-e60776ac-cr2. The private copies had independent
Git metadata. The Git blob lists identify [pilot inputs](base.gz),
[first pressure inputs](first.gz), [active trials](active.gz) and
[reader](reader.gz). Subsequent changes after the first pressure
run were formatting and tests. Host load can affect guest time.
The active trials used CPUs 24–27, the ordinary RX control CPUs 4–7.
Several launches overlapped separate test or build activity.

Set PROOF to this directory and use a disposable copy of the pilot
base for this scheduling trial.

```sh
gzip -dc "$PROOF/native.patch.gz" | git apply -
for t in test-trace-paired test-trace-paired test-trace-paired test-serial-rx; do
  timeout -k 15 540 taskset -c 4-7 make -j4 "$t" QEMU_TEST_TIMEOUT=300
done
gzip -dc "$PROOF/native.patch.gz" | git apply -R -
```

On the reader revision run the following in a disposable copy.
Expect only the shortened input trial to fail here.

```sh
make test-serial-rx QEMU_TEST_TIMEOUT=300
make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
gzip -dc "$PROOF/short.patch.gz" | git apply -
make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
gzip -dc "$PROOF/short.patch.gz" | git apply -R -
make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
cargo test --locked --offline -p xtask --lib rx_pressure
make test-host
cargo test --locked --offline -p xtask
make gate
```

The [additional burst trial](donated.log.gz) used the reader revision
with native.patch.gz applied and ran the same test-serial-rx-pressure
target. It passed once. It does not show that hostile donors cannot
exhaust their contexts, or that an interrupted service will recover.
The [replay](replay.log.gz) covers the three active pressure runs,
the negative control, the ordinary RX run and the initial private
trials. The additional burst trial ran afterwards.

[Host tests](host.log.gz) passed and the [Rust suite](xtask.log.gz)
passed 548 tests with 15 ignored. The Make gate used the active
manifest, before adding the offline regression test to the reader.

The [gate](gate.log.gz) returned zero with 47 board PASS records,
including Arm, x86 and RISC-V image verification and two-guest
[VNET routing and durable reconciliation](vnet.tar.gz). The latter
includes reconstructed guest handles and spoof denial. The embedded
Git revision describes the scratch checkout, so use active.gz for
actual source identities. The expanded pressure target ran separately.
This gate does not include the 30-boot trace cost requirement in #492.
