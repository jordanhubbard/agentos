# Requester handoff before serial pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and revision](versions) ·
[Order](order.txt) · [QEMU transcripts](paired/)

## Scheduling question

In the [previous experiment](../trace-words/) two direct calls had
missed their latency target by IPC return. Can the requester give
another runnable thread a turn between exhausting the pool and
issuing the first call? In the pinned [MCS implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/api/syscall.c#L545-L555),
Yield charges the current head refill and corrects consumed accounting.
It can incur a substantial wait. It cannot guarantee which thread
runs next or that either party gets a full fresh budget.

Both images add [four intervals](clock.patch.gz) per nonzero generation.
The [second patch](yield.patch.gz) enables one requester Yield. Both
retain 2 ms per 50 ms per participant, 56 extra refills and priorities
150/225/235. The separate child keeps its own context. The requester
allocates 60 chunks and verifies exhaustion before the admission
interval. Both measured arms run under that same pressure.

The guest samples the 62.5 MHz counter at generation entry, after
exhaustion, immediately before and after peer_probe, and after teardown
checks. Thus total time covers setup, admission, the entire probe and
teardown, including waiting for the child. The probe includes both
arms, validation, setup and final stalled collector check. The
outer interval is deliberately broader than the deadline for any
individual request. Only the recorded generations count toward
these totals. They exclude startup and the later serial dump.
Clock reads and scheduling affect the results on a shared TCG host.

## Companion writer checks

[Host and fault evidence](boundaries/) completes the checks for the
[earlier discarded producer](../trace-words/candidate.patch.gz).
See [order](checks.txt). Each version ran 30 rotating counter,
string and fixed-size host comparisons of 100000 operations per mode.
The 16-byte fixed record bypasses the 19-byte specialization.
The additional boundary benchmark exercises that path with 32
rotating rounds of 100000 operations per condition. Each round
checks byte totals, loss count, final cursor and retained payload.

| Median host ns per append | Stock | Trial |
|---|---:|---:|
| 16 bytes, rotating cursor | 3.445 | 3.519 |
| 19 bytes, contiguous | 4.123 | 3.919 |
| 19 bytes, one byte short | 9.223 | 10.028 |
| 19 bytes, wrapping | 11.046 | 11.474 |
| 19 bytes, wrapping and short | 10.130 | 12.327 |
| 75 bytes, contiguous | 1.324 | 1.301 |

Each source version passed three Arm QEMU client isolation boots
and one collector write fault boot. Each client probe required the
expected fault and clean output after loss. With the collector faulted,
CC verified retained bytes after 32 drops on three requests. These
checks cover the shared logging path. The 19-byte pressure operation
ran in the earlier paired workload. Host results exclude seL4 IPC.

## Results

All six diagnostic boots passed the 100-generation protocol, authority,
pressure, ordered decisions, loss, recovery and individual one-second
deadline checks. Only direct-1 met all cost limits. No scheduling change
advanced to an ordinary 30-boot campaign. [Stock restoration](restore.gz)
passed the live protocol and matched the previous uninstrumented digest.

Each cost column gives median rate loss / p99 latency increase in
percent. Limits are strictly below 5 / 10. Total and admission seconds
sum all generations. Maximum includes admission plus complete probe.

| Boot | Direct | Batch | Combined | Total s | Admission s | Max ms |
|---|---:|---:|---:|---:|---:|---:|
| direct-1 | −15.48 / −2.53 | 2.47 / −18.34 | 2.17 / −17.84 | 32.737 | 0.000079 | 449.42 |
| yield-1 | 13.27 / 92.99 | −14.72 / 0.15 | −29.64 / 0.13 | 19.600 | 0.895413 | 404.31 |
| yield-2 | −8.55 / 2980.39 | 4.80 / 23.71 | 6.12 / 24.58 | 32.396 | 1.022897 | 601.62 |
| direct-2 | −15.11 / −11.15 | 3.43 / 24.88 | 3.79 / 24.42 | 33.778 | 0.000091 | 402.40 |
| direct-3 | 8.36 / 80.25 | 10.25 / 5.75 | 8.72 / 3.56 | 10.157 | 0.000038 | 151.72 |
| yield-3 | 14.46 / −86.77 | 36.30 / −49.08 | 28.31 / −49.14 | 14.755 | 1.853608 | 519.00 |

[Replay](replay.gz) reports negative constant post-return budgets
for rate in yield-1 and yield-3, and latency in yield-2. Holding
these IPC intervals fixed, even removing all traced work after
return cannot pass each boot. The second and third pairs also show
increased maximum admission plus probe time. No consistent whole
generation benefit was observed.

The [reader](../../../../xtask/src/qualification/trace_turn.rs) checks
timing rows against the call and batch intervals, refuses reused
captures and requires the exact loader, images and markers. Ordinary
qualification excludes these images and diagnostic rows. The
[negative replay](negative.gz) independently removed a turn row,
swapped a mode label, deleted a client recovery receipt and removed
one collector-fault check. Each damaged copy failed. The
[first regression run](history.gz) detected a duplicate target name.
After renaming the new replay, [all 59 checks](history-final.gz)
passed, including reproduction of the two archived M3 cost failures.
The [xtask library](rust.gz) passed 641 tests and ignored 90.
The [host suite, policy and formatting](host.gz) passed.
A [final live isolation run](isolation-final.gz) with the shared
recovery markers passed and matched all three stock image digests.
No full OS gate or physical hardware test ran.

## Reproduction

Use cached Cargo dependencies. The first two commands replay archived
captures without a board SDK.

```sh
d=docs/qualification/dec28/trace-admission
make GUEST_OS=none qualification-trace-turn-replay
make -k GUEST_OS=none $(cat "$d/targets.txt")
cargo test --offline -p xtask
make test-host
make GUEST_OS=none policy-check
cargo fmt -p xtask -- --check
```

Use a disposable initialized checkout for new boots, setting MICROKIT_SDK
and SEL4_SDK to the SDK in [versions](versions). Adjust CPU affinity as
needed. The isolation suite produces local image copies. Fresh timings
vary. Keep log files for failures as well as successes.

```sh
set -eu
d=docs/qualification/dec28/trace-admission
w=$(mktemp -d)
gzip -dc "$d/../trace-words/candidate.patch.gz" > "$w/words.patch"
for build in stock words; do
  if test "$build" = words; then git apply "$w/words.patch"; fi
  for t in qualification-log-cost qualification-log-boundaries test-log-collector-fault test-log-isolation; do
    timeout -k 15 650 taskset -c 8,10,12,14 make -j4 GUEST_OS=none "$t" QEMU_TEST_TIMEOUT=300 BUILD_TMP_DIR="$w/host-$build" > "$w/$build-$t.log" 2>&1
  done
done
git apply -R "$w/words.patch"
for change in clock yield; do gzip -dc "$d/$change.patch.gz" > "$w/$change.patch"; done
git apply "$w/clock.patch"
for boot in direct-1 yield-1 yield-2 direct-2 direct-3 yield-3; do
  case "$boot" in
    yield-1|yield-3) git apply "$w/yield.patch" ;;
    direct-2) git apply -R "$w/yield.patch" ;;
  esac
  timeout -k 15 500 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 > "$w/$boot.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
git apply -R "$w/yield.patch"
git apply -R "$w/clock.patch"
make test-trace-paired QEMU_TEST_TIMEOUT=300
sha256sum -c "$d/../trace-words/paired/stock-1.sha256"
```
