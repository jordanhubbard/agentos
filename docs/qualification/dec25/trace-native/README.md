# Native Arm serial status under pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Original criteria](criteria.txt) · [Copy criteria](copy/criteria.txt)

## Results

Keep the ordinary protocol. Only native 2 and copy 1 met all six limits.
Each cell shows median rate loss and p99 increase in percent for guest
elapsed ticks, including scheduling delays. Strict limits remain below
5% and 10% respectively. All six boots passed the functional paired
protocol. These lab images have a different transport and cannot count
toward ordinary qualification. The results do not isolate the effect
of one instruction or establish the kernel fast path.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[Native 1](1.log.gz)|11.44 / 4549.13|−5.00 / −1.96|−5.36 / −1.90|
|[Native 2](2.log.gz)|3.07 / −76.83|−3.31 / 0.64|−4.32 / −2.79|
|[Native 3](3.log.gz)|5.91 / −13.35|3.52 / 28.97|1.47 / 28.41|
|[Copy 1](copy/1.log.gz)|3.08 / −72.21|−26.36 / 0.21|−26.20 / −0.20|
|[Copy 2](copy/2.log.gz)|5.74 / 1448.82|−7.22 / −2.73|−7.19 / −3.10|
|[Copy 3](copy/3.log.gz)|4.00 / 76.67|13.91 / 2.43|18.69 / 2.11|

In native 1 the traced direct p99 spent 1,298,034 ticks through
return and 282 in validation and publication. Even eliminating that
entire latter interval would miss the limit against the 27,926 tick
control p99. The largest consumption delay in the six paired runs
was 12,510,891 ticks, about 200 ms at 62.5 MHz.

## What changed in the trials

The [native patch](native.patch.gz) reuses the [lab wire format](../../dec24/trace-register/README.md).
The client uses CallWithMRs. The service constructs three reply words
from the owned client slot directly, retaining the full-frame path.
Both share one slot range, open state and badge check. Only the
experimental label selects the one-word request. The client compares
all twenty bytes with the ordinary reply including a nonzero TX count,
sends malformed lengths and high slot bits, rejects a foreign slot,
and checks that sending a legacy close under the new label leaves
status unchanged. The response on malformed input must have zero data.

The [second patch](copy/native.patch.gz) also forces fixed-size copies
for complete contiguous 19-byte and 75-byte appends under Clang.
Short writes and wrap still use the original loop. The [ring model](copy/ring.log)
passed ASan and UBSan. Both [native](rx.log.gz) and [copy](copy/rx.log.gz)
also passed separate IRQ tests. The copy trial explicitly compares
both status replies during both bursts, overflow and recovery before
checking the compact reply against expected counts and flags.
IRQ runs are separate from the cost measurements.

## Reproduction

Use a disposable build at 18d17f53 with the [Arm setup](../trace-collector/README.md#setup)
and PROOF pointing at this directory. One Cortex-A57 under QEMU
10.2.1 TCG, Microkit 2.3.1-agentos-e60776ac-cr2. Three 2 ms per
50 ms reservations, unchanged priorities and extra refills.
The private copy had its own Git metadata. Base and reader manifests
record verified source blob IDs. The two patches are independent.

```sh
set -eu
for d in "$PROOF" "$PROOF/copy"; do
  gzip -dc "$d/native.patch.gz" | git apply -
  if test "$d" = "$PROOF/copy"; then
    out=$(mktemp -d)
    clang -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
      -I platform/include tests/platform/test_log_ring.c -o "$out/ring"
    timeout 60 "$out/ring"
  fi
  for target in test-trace-paired test-trace-paired test-trace-paired test-serial-rx; do
    timeout -k 15 540 taskset -c 4-7 make -j4 "$target" QEMU_TEST_TIMEOUT=300
  done
  gzip -dc "$d/native.patch.gz" | git apply -R -
done
```

## Ordinary cost decisions

The [launcher](../../../../xtask/src/cmd_test.rs) now compares integer
counter ticks directly for strict cost decisions. For the median rate
test, multiply the sum of the middle two plain durations by 20 and
require it to exceed 19 times the corresponding traced sum. For p99,
ten times the traced duration must be below eleven times the plain
duration. Displayed ratios are unchanged. Tests cover equality, both
sides of the limits, fractional medians and a single large outlier.

On the reader revision without either experimental patch run

```sh
cargo test --locked --offline -p xtask --lib trace_ -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
work=$(mktemp -d)
series=docs/qualification/dec25/trace-collector/series
for i in $(seq 1 30); do
  gzip -dc "$series/$i.log.gz" > "$work/$i.log"
  cp "$series/$i.rc" "$work/"
done
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
```

[Targeted tests](targeted.log.gz) passed 80 with five ignored. The
[host suite](host.log.gz) passed and [Rust](xtask.log.gz) passed
545 with 14 ignored. [Ordinary replay](offline.log.gz) returned 2
as expected for the existing cost misses. Eight [reports](replay.txt)
matched byte for byte, including timings and savings against the
[previous replay](../trace-handoff/README.md). No production scheduling,
transport or kernel changes. No hardware or release gate was exercised.
