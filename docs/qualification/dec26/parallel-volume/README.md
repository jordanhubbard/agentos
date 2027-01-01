# Concurrent destination volume checks in the remote live lab

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Series](series.json) · [Checks](checks.txt) ·
[Prior sequential runs](../live-matched/)

**One of three callbacks met the five-second limit.** Both withdrawal
orders passed the integrity, clock, ownership, denial and final stop
checks. The series failed. These observations concern seven management
VMs and two QEMU Cortex-A57 boards on one host.

## What overlaps

After RAM and timer verification, the [controller](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks the paused destination disk through both its original descriptor
and the independent NBD provider. The [volume checker](../../../../xtask/src/qualification/handoff/checkpoint/warm.rs)
checks the paused state and the provider's open file identity before and
after successful readback. A scoped worker uses positional reads on
the retained descriptor and validates its name and digest. The controller
retains QMP access and runs the NBD readback and denial probe. The join
runs on either error. The QEMU write denial follows both checks and
still precedes local commit. No grants or guest CPU budgets changed.

The [reader](../../../../xtask/src/qualification/receiver_series.rs)
requires matching timings in the event and guest receipt, a preceding
early NBD readback with denial for the same volume, and consistent
intervals across each pair of reads. It rejects mixed modes across
a series. Evidence files and controller processes remain trusted.

|First withdrawal|Attached µs|NBD µs|Combined µs|Minimum overlap µs|Stop through dispatch upper bound µs|Application µs|Transfer µs|
|---|---:|---:|---:|---:|---:|---:|---:|
|Storage|28889|32551|32602|28837|3111027|6645693|29552654|
|Network|30323|34876|34910|30288|2237702|4019082|21713119|
|Storage|28999|31852|31881|28969|2889199|5529458|25482021|

Minimum overlap subtracts combined elapsed time and one microsecond of
rounding allowance from the sum of both intervals. It measures
concurrency only. It cannot explain the full variation in application
time. The network-first sample alone cannot establish an advantage to
that order. All three observed zero backward clock samples. Maximum
disk record gaps reached 6.473, 4.496 and 6.370 s respectively.

## Fault boundary

The [temporary injection](damage/injection.patch.gz) flipped the final
byte of the private 64 MiB receiver disk after import. The
[NBD readback](damage/destination-early.log) differed from the digest
recorded at standby population. The [worker](damage/result.json)
returned a digest error. The [guest timeline](damage/phases.jsonl)
contains no local commit, guest writer admission or dispatch. Both
guardians reported zero remaining children. The NBD error has precedence
when both checks fail. A separate component test exercises descriptor
mismatch with a successful companion operation.

The [remote timeline](damage/controller.jsonl) records sealing both
resources, committing remote ownership and granting Beta both services.
This path starts on source storage revocation and proceeds independently
of receiver validation. The clocks have different process origins.
A local refusal does not undo remote decisions. The test did not show
concurrent writable guests or establish recovery from this state.
[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) tracks
reconciliation after this failure.

## Reproduce

Use the [matched lab environment](../live-matched/#reproduce) with the
same CPU mask, SDK, guest, management dependencies and storage filters.
For the fault only, in a private disposable checkout, apply the decompressed
damage/injection.patch.gz with git apply and run the first Make command.
Use an unmodified checkout for the campaign.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
unset AOS_FENCE_FIRST
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
timeout -k 20 3400 taskset -c 0-15 make qualification-live-fence-series
```

The injected run and the [campaign](campaign.json) both exited 2.
The archive contains selected records, provider logs and guest serial
streams. Management command lines are omitted. The [original paths](pairs.jsonl)
are identifiers only. Offline replay should reproduce series.json and
fail on the application deadline.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/parallel-volume/receipts.tar.gz -C "$out"
p="$out/proof"
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" \
    make GUEST_OS=none qualification-check-live-fence
```

In independent copies of trial one, replay rejected a renamed pair
marker, a one-microsecond change to the attached duration, a null
denial flag, and a combined duration shorter than either operation in
both the event and the guest receipt. Each retained the 262144-byte
event allocation and produced no series report.
