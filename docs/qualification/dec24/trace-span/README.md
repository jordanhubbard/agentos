# In-place trace batches under serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#in-place-paired-batch-production-492) ·
[Baseline](../trace-paired/README.md#interpreting-the-measurements)

The [experiment](span.patch) removes the second copy of a contiguous
75-byte batch. It retains the original one-writer ring layout. The
writer acquires the consumer cursor, checks free space including the
sentinel byte, and borrows the contiguous slot until publication.
It writes each A or D as the service reply is validated. Only the
release store after all 64 validations makes the record consumable.
An abandoned span never advances head. A subsequent write may overwrite
the abandoned bytes. The collector already maps this page and must
respect head. This rule provides synchronization, not secrecy from
the trusted collector.

Only the producer holds the temporary pointer. No other write may
interleave between reserve and commit. Rejected reservations leave
accounting to the original append for wrapping or partial records.
The publication and wait stay inside the timed batch. The individual
request, service, collector, signaling, decision order and original
CPU reservations stay unchanged. The [linked instructions](linked.txt)
show acquire and release in the [requester](requester.sha256).
See the [build flags](flags.txt) and [input hashes](code.sha256).

## Procedure

Use the [paired environment](../trace-paired/README.md#procedures)
and the December 23 qualification lock in a clean disposable checkout
of cf4a36c5aa. Set PROOF to this directory. The live soak shared the
machine during all three pilots. Host builds overlapped some boots.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_PAIRED AOS_TRACE_BATCH
git apply "$PROOF/span.patch"
sha256sum -c "$PROOF/code.sha256"
make test-log-ring-host CC=clang
clang -std=c11 -Wall -Wextra -Werror -I platform/include -O1 -g \
    -fsanitize=address,undefined -fno-omit-frame-pointer \
    tests/platform/test_log_ring.c -o _build/tmp/test-sanitized
timeout 60 _build/tmp/test-sanitized
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
```

The [host check](host.txt) and [sanitizers](sanitizers.txt) passed.
The reference comparison covers 4,080 cursor positions, six lengths
and six gaps, including full, wrapped and truncated writes. It compares
the complete page, tests invalid cursors, loss rollover, abandonment
and the unpublished head. The serial extracts include the header
through the PASS line with carriage returns retained.

## Results

|Serial|Measurements|Individual rate loss|Individual p99 increase|Batch p99 increase|Combined p99 increase|
|---|---|---:|---:|---:|---:|
|[1](1.txt)|[1](1.json)|3.28%|−2.55%|3.50%|4.34%|
|[2](2.txt)|[2](2.json)|5.47%|6160.93%|52.84%|53.46%|
|[3](3.txt)|[3](3.json)|5.17%|132.82%|−31.99%|−31.97%|

[Host tests and policy](test-host.txt) and all three functional boots
passed. Only boot 1 met all cost limits. Boot 2 measured 38,839 versus
2,431,681 direct ticks at p99. Its maximum traced request spent
2,714,727 ticks through IPC and 293 in validation and publication.
The maximum and p99 are different observations. This trial cannot
locate the delay in the p99 sample. The candidate remains a lab patch.
