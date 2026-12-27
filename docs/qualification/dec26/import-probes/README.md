# Receiver refusal checks during live migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Intervals](elapsed.tsv) · [Checks](checks.txt) ·
[Original campaign](../quarantine/#healthy-controls-and-timing)

At 9c1eef81, replacing the first guest's frequency rejection with null
preserved the entire series report including functional success. The
deadline still failed. A backwards timestamp or a changed dispatch
interval already failed replay before producing a report.

The [reader](../../../../xtask/src/qualification/receiver_series/probes.rs)
now checks the [importer's](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
negative submissions on live transfers with a remote grant. Require
one ordered series between the verified 512 MiB buffers and validation
(or commit on earlier transfers). Compare the boot volume check, device
and interrupt refusals and all five queues with the guest result.
Only receive queues 1 and 3 may have posted buffers. With at least two
posted, each must record the six chain faults in order. Frequency
rejection has an event only. The separate resource reader still
requires approval when the remote validator is present.

## Timing interpretation

Each value is a difference of guest controller events.jsonl us fields
from the same run. The event markers include scheduling, logging and
control overhead. They do not measure isolated VMM CPU time. The
[intervals](elapsed.tsv) start at source-write-held, after the cut
clock starts. The deadline uses the original callback measurement.

|Trial|Withdrawal|Buffers to wrong volume (µs)|Wrong volume to frequency (µs)|Callback (µs)|Callback minus both intervals (µs)|
|---|---|---:|---:|---:|---:|
|1|Storage|393543|355711|6426782|5677528|
|2|Network|336511|357255|6271615|5577849|
|3|Storage|33532|346285|6680398|6300581|

All three differences still exceed five seconds. This subtraction
holds other intervals fixed. It cannot predict a different workload.
No probes were removed. The held-write verification to buffer interval
also exceeded one second in each run. The original guest clocks, disk
and TCP checks and all thresholds remain unchanged.

## Reproduction

Use the [archived pairs](../quarantine/#healthy-controls-and-timing)
and follow the offline instructions there. Expect the identical report
and a deadline miss. Then use the extracted temporary directory in
the same shell for a length-preserving mutation of the first pair.

```sh
sed -i 's/"frequency_mismatch_rejected":true/"frequency_mismatch_rejected":null/' "$p/t1/guest/events.jsonl"
rc=0
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" \
    make GUEST_OS=none qualification-check-live-fence >"$out/negative.log" 2>&1 || rc=$?
test "$rc" = 2
grep 'invalid import probe' "$out/negative.log"
! grep -q '^{"all_callbacks' "$out/negative.log"
cargo test --locked --offline -p xtask --lib refusal_sequence_and_queue_receipts
make GUEST_OS=none qualification-check-live-net36
```

The measurements reuse three existing QEMU runs. No new migration,
hardware qualification or improvement in latency is claimed. The host
and archived files remain trusted. Coordinated forgery is out of scope.
