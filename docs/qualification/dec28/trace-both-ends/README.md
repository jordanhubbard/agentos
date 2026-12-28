# Combined trace producer and collector trial

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions and base revision](versions) ·
[Launch order](order.txt) · [Logs and image identities](paired/) ·
[Measurements](measurements.jsonl)

## Decision

Keep the existing implementation. All three trial boots missed the direct
rate limit. Even stopping the traced interval at IPC return would leave
the first two above the limit at the recorded timings. On ends-2, requests
1 and 18 already exceeded the p99 budget at return, before either trace
write. With 100 samples the second largest determines p99. Plain p99 was
340,668 ticks in that boot and 2,961,239 ticks in ends-3. These observations
include descheduling. They do not identify a causal change in IPC cost.

The [disposable patch](experiment.patch.gz) combines the
[single capacity check](../trace-pair-space/), the [shared STATUS
call](../trace-call-series/) and the [two-record collector](../trace-twin/).
When both records fit, the producer checks capacity once and publishes
each record independently. The collector can write both complete lines
in one UART request if its acquired snapshot contains both. One wake
still covers the pair. No additional capability or mapping is used.

Each entry gives median rate loss / p99 increase in percent relative to
the same boot's plain arm. The thresholds are strictly below 5 and 10.
The separate RX run injected serial traffic. It has its own image and
does not count toward either three-boot comparison.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | 25.99 / 0.91 | 50.90 / 24.76 | 50.82 / 24.69 |
| ends-1 | 27.85 / −87.54 | 0.37 / −3.16 | 0.49 / −3.25 |
| ends-2 | 13.15 / 758.82 | 5.56 / 22.31 | 6.38 / 1.15 |
| stock-2 | −42.44 / 1.57 | 4.57 / 19.98 | 5.43 / 19.81 |
| stock-3 | 1.09 / −0.38 | 1.88 / 24.46 | 1.19 / 24.40 |
| ends-3 | 11.29 / −8.82 | 22.45 / −16.27 | 21.27 / −26.14 |
| RX | −4.97 / 0.26 | 3.62 / −56.86 | 5.53 / −56.87 |

All 700 generations passed protocol and deadline checks. The longest
direct-through-drain observation was 34,167,156 ticks at 62.5 MHz
(546.67 ms). No new 30-boot campaign was warranted. These are single
Cortex-A57 TCG observations on a shared Linux host. Some host tests ran
on separate CPUs during acquisition. No physical performance claim follows.

## Boundary tests

The [host test](../../../../tests/platform/test_log_serial.c) acquires
the cursor before, between and after two releases at every ring offset.
It checks the exact first prefix, final bytes including tags, tail, byte
accounting, losses and WRITE count. For the trial the middle case alone
requires two WRITEs. Both [stock](stock-clang.gz) and [trial](both-clang.gz)
passed Clang and GCC ASan/UBSan. In private copies, inserting
`cursor->head = get_ring(slot)->head;` immediately after the local tail
initialization in drain_turn made both [GCC](attack-gcc.gz) and
[Clang](attack-clang.gz) abort on the snapshot boundary assertion.
The host harness captures UART bytes through the dispatcher.

On QEMU the patched collector passed [fault](test-log-collector-fault.gz),
[fairness](test-log-fairness.gz) and [three isolation cases](test-log-isolation.gz).
The [replay](replay.gz) substitutes the batch from 16 generations earlier
at each position from 17 through 100. Record types, sizes, tags and all
64 decisions still match. Both readers reject the stale generation.
[Initial replay](initial-replay.gz) mistakenly expected identical diagnostics
from the two readers. The corrected test checks each diagnostic separately.
The [earlier producer suite](space-regression.gz) passed with the shared reader.

Both replays passed from a [clean index export](clean.gz) without the
SDK or Git metadata. A subsequent full xtask run there failed 17 tests.
Some unrelated tests locate the repository using git rev-parse, and a
panic holding the shared environment lock caused more failures. Running
git init only in the disposable export, with no source edits, allowed the
[full rerun](clean-git.gz) to pass (628 library tests, 72 ignored, plus
integration tests). Use an initialized checkout for that broader suite.
The [host suite](host.gz) and [xtask](xtask.gz) also passed locally.
After removal of the experimental patch, the [full gate](gate.gz)
exited successfully with 47 board checks, including the two-guest
VNET test. That gate covers the restored tree only.

## Reproduce

For offline checks use a populated Cargo cache, a C toolchain, patch and
gzip. The Make targets build the candidate in temporary storage. Run on
the stock tree.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none qualification-trace-endpoints-replay
make GUEST_OS=none qualification-trace-pair-space-replay
for cc in clang gcc
do
    make GUEST_OS=none CC="$cc -fsanitize=address,undefined -fno-sanitize-recover=all" test-trace-endpoints
done
```

For live trials use a private initialized checkout and the [Arm
environment](../../runbook.md) with MICROKIT_SDK set. Keep one build
path. Follow order.txt, applying the patch when entering an ends group
and reversing it before stock. Leave the patch applied for RX and the
three collector targets. Preserve output and exit status per launch.

```sh
proof=docs/qualification/dec28/trace-both-ends
gzip -dc "$proof/experiment.patch.gz" | git apply -
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
for t in test-serial-rx-pressure test-log-collector-fault test-log-fairness test-log-isolation
do
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300
done
gzip -dc "$proof/experiment.patch.gz" | git apply -R
make test-host
cargo test --locked --offline -p xtask
timeout -k 30 2250 taskset -c 8,10,12,14 make -k gate
```
