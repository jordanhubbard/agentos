# Checked Arm status fields and the publication deadline

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Previous full series](../trace-status-reply/README.md)

## What changed

The [ordinary requester](../../../../tests/child-spawn/parent_pd.c)
checks all eight response words before converting them back into a
56-byte message. The timed loops use only status and baud after
validation. The [disposable candidate](fields.patch.gz) shares the
same wire decoder but returns only those two fields in the timed loops.
The status result and legal length for each case are already checked by
[the full-frame validator](../../../../kernel/agentos-root-task/include/contracts/serial_status_frame.h).
Both arms still check all data and padding constraints. The rest of
the requester still reconstructs the full response when needed for RX
counters and the residue check. No extra grant, driver, schedule, clock
or deadline change was used for the comparison.

[Control code](a1.asm.gz) ends the common helper with seven pairs of
32-bit stores to the result. In the [candidate](b1.asm.gz), both timed
call sites use status_fields_call, with a linked size of 332 bytes
versus 384 for the original helper. Instruction counts and timing
cannot be inferred from code size. The test image emits a lab marker
after sampling to exclude its results from ordinary qualification.

## Where the one-second deadline expires

The [host reader](../../../../xtask/src/qualification/trace_series.rs)
writes cutoffs.json with one entry per paired drain failure with
a validated breakdown. Each entry identifies the boot and input log
digest. The guest clock runs at 62,500,000 ticks per second. The four
timestamps are elapsed from the beginning of the traced direct call,
so they include any intervening untraced work. The first timestamp
at or above the limit determines the classification.

|Label|First observed at or beyond the limit|
|---|---|
|before_batch|Start of the traced batch|
|before_signal|Pre-signal sample after completing the batch decisions and publishing the record|
|signal|First sample after the signal call|
|after_signal|Final sample after checking for ring consumption|

The signal labels refer to sample points. The diagnostic cannot
identify which thread consumed time inside an interval. An empty
report can also mean that no failure provided a valid breakdown.
Always check result.json and timings.json for the actual verdict.

Replaying the [previous campaign](previous.json) identified the only
deadline failure at generation 50 of boot 2. The pre-signal timestamp
was 65,920,874 ticks and the requester had no yields after signaling.
The [previous timings](../trace-status-reply/series/timings.json)
matched except for the replay flag. Image, authority, summary, IPC,
long-pair, savings and crossing files matched exactly. Replacing the
second capture with a [withheld wake](../../dec24/trace-cutoff/withheld.log.gz)
gave [after_signal](withheld.json) with 174 yields. This second replay
is a negative test with mixed inputs. Both series correctly failed.

## Alternating pilots

Keep the ordinary requester. One of three candidates and zero of
three controls met every cost limit. Both series completed 100 paired
generations per boot with the original deadline. Each cell is median
rate loss / p99 increase in percent from guest ticks. The bounds are
strictly below 5 and 10. Negative values mean the traced measurement
was faster in that sample. The six launches ran in the order shown
on a shared machine. These samples cannot establish a causal speedup.

|Arm QEMU boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[A1](a1.log.gz)|8.65 / 599.17|24.44 / −29.81|25.28 / −29.77|
|[B1](b1.log.gz)|6.17 / 70.41|8.76 / −2.35|10.17 / −2.32|
|[B2](b2.log.gz)|3.87 / 81.76|4.32 / −15.69|12.85 / −7.07|
|[A2](a2.log.gz)|−1.04 / −15.08|1.34 / 2.61|1.40 / 38.88|
|[A3](a3.log.gz)|4.84 / −63.06|5.67 / 29.32|2.56 / 28.39|
|[B3](b3.log.gz)|3.30 / −0.41|0.99 / −31.85|1.30 / −16.20|

The direct traced p99 sample in B2 spent 2,739,316 ticks through
return and 267 more before finishing. Its plain counterpart took
1,507,219 total ticks. These intervals include scheduling.
[Mixing the six logs](mixed-verdicts.json) into positions 1–6 of the
old series in this order rejected all three lab boots and accepted the
controls for measurement only. No new aggregate claim follows.

## Reproduction

Use [the previous setup](../trace-status-reply/README.md#reproduction)
with a disposable checkout of 21739309. Arm QEMU 10.2.1 TCG uses a
single vCPU and a 62.5 MHz counter. The scratch Git metadata predates
the [actual inputs](base.gz). A is the original tree. For B apply
the patch from this directory in the disposable tree. Reverse it before
switching back. PROOF is the absolute path to this directory.

```sh
gzip -dc "$PROOF/fields.patch.gz" | git apply
timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
gzip -dc "$PROOF/fields.patch.gz" | git apply -R
```

On the [reader revision](host-source.gz), run the following from
the repository root. Both offline commands are expected to reject
the input series. Check cutoffs.json in the printed evidence directories.

```sh
taskset -c 4-11 cargo test --locked --offline -p xtask
taskset -c 4-11 make test-host
work=$(mktemp -d)
series=docs/qualification/dec25/trace-status-reply/series
for i in $(seq 1 30)
do
    gzip -dc "$series/$i.log.gz" >"$work/$i.log"
    cp "$series/$i.rc" "$work"
done
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
gzip -dc docs/qualification/dec24/trace-cutoff/withheld.log.gz >"$work/2.log"
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
```

[Host tests](host.log.gz) passed and the [Rust suite](unit.log.gz)
passed 551 with 15 ignored. There is no target change in the reader.

## Candidate fault checks

With the fields patch applied, [receive pressure](rx.log.gz) passed
using `make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300`. Rebuild
the paired target with one additional private driver patch at a time.
The [length](../trace-status-reply/length.patch.gz),
[denial](../trace-status-reply/denial.patch.gz) and
[residue](../trace-status-reply/residue.patch.gz) faults produced the
expected noncanonical reply failure in [length](fault-length.serial.gz),
[denial](fault-denial.serial.gz) and [residue](fault-residue.serial.gz).
The initial denial exercises the preflight call. A [delayed patch](delayed.patch.gz)
corrupted MR3 only on bad-slot response 98. After the initial refusal
and eight refusals per generation, the [serial trace](delayed.serial.gz)
shows twelve completed generations before the measured path rejected it.
