# In-place batch publication on Arm

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Measured timing rows](data.jsonl)

Keep the existing append path. All three QEMU boots completed the
protocol and missed at least one performance limit. For each scope
the table shows median rate loss and p99 increase in percent.
Limits remain strictly below 5% and 10% respectively.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|24.97 / 0.02|6.42 / 19.32|6.55 / 18.49|
|[2](paired-2.log.gz)|2.79 / 5098.89|0.80 / 2.76|0.87 / 2.46|
|[3](paired-3.log.gz)|0.73 / 9587.23|−1.92 / 33.16|−0.68 / 33.61|

The two largest traced direct samples in boot 2 spent at least
2,619,003 ticks each through IPC return. Plain end-to-end p99 was
50,383 ticks. In boot 3 those values were 2,905,500 and 30,002.
With 100 observations the second largest determines p99. Removing
all subsequent publication time at fixed IPC timings would still
miss the direct limit in both boots. These intervals include
descheduling. Timing on a shared host cannot establish causality.

## Ownership and integrity

The [lab patch](reserve.patch) takes a single acquire snapshot of
the consumer cursor inside the batch timer. If 75 contiguous bytes
are available with one byte left unused, it writes the header and
64 replies in place and publishes the newline and complete record
with one release store. Wrap and shortage retain the existing append
semantics. This requires one non-reentrant producer and a stable
mapping until commit. The collector already maps the whole page.
An unpublished partial record is visible to a raw page reader even
when it is inaccessible via the normal cursor protocol. No new
access was granted. A producer fault can leave unpublished bytes.

[Clang](clang.txt) and [GCC](gcc.txt) each compared 636,480 page
images against append, checking all starting offsets with 0 through
76 bytes free and an empty ring, both with and without a modeled
drain before commit. This is a sequential host comparison. The
[replay test](../../../../xtask/src/qualification/trace_calls.rs)
checks three unique timing sequences, common images, schedule,
authority, pressure, ordered decisions and reported costs. It also
rejects a truncated line, missing byte and duplicated byte at the
modeled split in generation 87. Starting from zero, the 25-byte
ready line, 86 pairs of 94 bytes and one 19-byte publication place
the batch at byte 4048 of 4080. The replay corruptions are offline
negative tests. The guest did not report its chosen branch.

## Reproduction

Use the [paired setup](../../dec24/trace-paired/README.md) in a
disposable checkout of ff8c8ee6 with PROOF pointing to this
directory and work to an empty temporary directory. The [pilot
manifest](pilot.gz) records the two changed sources. Use a single
Cortex-A57 on Arm virt TCG, 62.5 MHz guest clock, unmodified
2 ms per 50 ms reservations and one-second deadlines.

```sh
git apply "$PROOF/reserve.patch"
for n in 1 2 3; do
  timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
for cc in clang gcc; do
  "$cc" -O2 -std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined \
    -fno-sanitize-recover=all -Iplatform/include "$PROOF/check.c" -o "$work/check-$cc"
  timeout 30 "$work/check-$cc"
done
```

Repeat measurements can vary. On the [reader sources](host.gz)
without the patch run [replay](replay.log), [host](host.log.gz)
and [xtask](xtask.log.gz) regressions.

```sh
cargo test --locked --offline -p xtask --lib reserved_batch -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```
