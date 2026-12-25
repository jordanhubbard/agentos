# Wrap and shortage cost for paired trace records

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Patch](wrap.patch) · [Replay](../../../../xtask/src/qualification/trace_calls.rs)

For a fixed-length append, the available prefix may reach the end
of the page before the end of the input. The experiment replaces
the fallback byte loop with at most two copies bounded by that
prefix. It keeps the original contiguous fast path, publishes the
head once with release ordering and increments loss once after
a partial write. Only the writer and a post-measurement marker
change in the Arm pilots.

## Host observations

The [benchmark](../../../../tests/platform/log_boundaries.c) uses the
same 19 and 75 byte lengths as the paired workload. For each compiler
and writer, rotate all eight cases over 32 rounds of 100000 appends.
The partial case has space for all but one byte. The wrapping case
moves the split across all nonempty prefix positions. Check the
aggregate retained count and loss, final head and final retained bytes.
The compiler barrier exposes each page before recycling it. These
measurements include cursor setup, and exclude IPC, notification,
concurrent consumption, scheduling inside seL4 and UART service.

Medians in ns per operation, averaging the two middle totals before
dividing by the iteration count. Compare within each row. Use
[Clang original](original-clang.jsonl), [Clang candidate](candidate-clang.jsonl),
[GCC original](original-gcc.jsonl) and [GCC candidate](candidate-gcc.jsonl)
for all observations.

|Bytes|Wrap|Short|Clang 23 original → candidate|GCC 15 original → candidate|
|---:|---|---|---:|---:|
|19|No|No|2.74 → 2.96|2.85 → 2.32|
|19|No|Yes|13.96 → 7.30|19.55 → 10.12|
|19|Yes|No|13.50 → 9.17|21.22 → 6.22|
|19|Yes|Yes|13.94 → 9.68|18.60 → 11.96|
|75|No|No|3.64 → 3.88|2.79 → 2.76|
|75|No|Yes|68.26 → 10.41|63.95 → 19.69|
|75|Yes|No|64.58 → 9.04|65.63 → 14.35|
|75|Yes|Yes|65.18 → 10.05|65.94 → 14.25|

Both [Clang](clang.txt) and [GCC](gcc.txt) passed 346800 sanitized
whole-page comparisons. The host test forces wrap or shortage on
every iteration of those cases. Most appends in the paired trial fit
directly. The guest uses a different compiler target and runtime.

## Arm QEMU results

All three paired boots passed functional checks. Signed [median rate
loss / p99 latency increase](data.jsonl) in percent must stay below
5 / 10 on each scope per boot.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|1|5.89 / −98.62|91.82 / −64.42|90.39 / −64.39|
|2|−2.90 / 4774.79|0.70 / 0.11|0.67 / 0.11|
|3|6.29 / 3408.33|−0.72 / 1.96|−0.71 / 1.40|

No boot met all limits. The isolated improvements do not establish
an application benefit. Keep the original writer.

## Reproduce

Use the [paired setup](../trace-paired/README.md#procedures) and
[board source IDs](base.gz) at ccf63201 with a private checkout.
Include the benchmark and its Make target from the evidence revision
for the host comparison. Point PROOF at this directory.

```bash
set -eu
git apply "$PROOF/wrap.patch"
make test-log-ring-host
for cc in clang gcc; do
    "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
        -fno-sanitize-recover=all -Iplatform/include \
        docs/qualification/dec24/trace-icount/bounds.c -o "_build/bounds-$cc"
    "_build/bounds-$cc"
done
for i in 1 2 3; do
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
for mode in candidate original; do
    for cc in clang gcc; do
        taskset -c 18 make -s qualification-log-boundaries CC="$cc" >"$mode-$cc.jsonl"
    done
    if test "$mode" = candidate; then git apply -R "$PROOF/wrap.patch"; fi
done
```

Run `cargo test --locked --offline -p xtask two_span_trace_append`
on the evidence revision to check the three guest receipts and all
1024 host rows. Timing will vary.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 518 tests with ten ignored on the [host sources](host.gz).
