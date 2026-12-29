# One reservation with in-place decision recording

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order.txt) · [Tools and base](versions)

## Design

The [single capacity check](../trace-pair-space/) avoids a second
acquire when the direct and batch records fit in one contiguous range.
It still copies all 75 batch bytes after completing 64 STATUS calls.
This [test-only patch](span.patch.gz) keeps the full 19-byte direct
record and writes each validated decision to its final position.
The [helper](span.h) writes the 10-byte header and newline at the
start of the measured traced batch. A wrapped or short reservation
uses private storage and ordinary append, including partial loss.
The original two release points and one notification remain.

Only the parent writes this ring. The token is private to the parent
and derives from the same ring's checked direct append. No other write
or reset may intervene. Readers must honor head. A privileged observer
with the page mapped can see intermediate writes. This adds no mapping,
capability or IPC and provides no confidentiality from the collector.
The candidate is limited to the finite paired test.

## Checks

The [host comparison](../trace-pair-space/check.c) covers all 4,080
heads, eight capacities and four consumer advances. It compares the
full page after each append and checks the head at each decision.
The [threaded test](../../../../tests/platform/test_log_handoff.c)
checks 50,000 pairs, partial data retention and loss counter wrap.
The [serial test](../../../../tests/platform/test_log_serial.c)
runs the stock collector and serial dispatcher with a host UART sink.
At every offset it drains after the header and again after each of 64
decisions. Only the direct record may appear before the second release.
It then requires both tagged lines exactly once and in order. See
[GCC](drain-gcc.gz), [ASan and UBSan](drain-san.gz) and [ThreadSanitizer](drain-tsan.gz).

Each boot uses one Cortex-A57 vCPU on Arm virt under TCG. The active
requester, serial and collector each retain 2 ms per 50 ms, priorities
150/225/235 and 56 extra refills. Both arms issue one direct and 64
batched STATUS calls per generation, alternating order across 100
generations. The trial retains the 32 stalled writes, loss checks and
recovery. The counter runs at 62.5 MHz and includes off-CPU time.
The host was shared. Host checks used separate affinity masks.

## Decision

**Retain the stock producer.** All six paired boots passed the
protocol checks. Each row gives median rate loss / p99
latency increase in percent against the plain arm in the same boot.
Each pair must be strictly below 5 / 10. Negative values favor tracing.
The final row exercises sustained input separately.

| Boot | Direct | Batch | Combined | Max drain ms |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | −23.53 / −3.25 | 0.62 / 25.51 | −0.37 / 25.52 | 350.21 |
| span-1 | 9.55 / 0.28 | 0.82 / 1.56 | 1.64 / 1.56 | 651.60 |
| span-2 | 4.13 / 1144.66 | −2.09 / 1.99 | −1.40 / 2.02 | 301.12 |
| stock-2 | −21.38 / −3.59 | 46.15 / 1.14 | 46.12 / 1.18 | 346.44 |
| stock-3 | −35.58 / 4.95 | 8.32 / 0.57 | 8.31 / 1.28 | 443.40 |
| span-3 | 4.75 / 2833.14 | −0.53 / −30.79 | −0.30 / −30.47 | 300.09 |
| span RX | −10.30 / −3.36 | 0.99 / −49.06 | 1.18 / −34.57 | 99.19 |

Batch and combined costs cleared both limits in every paired candidate
boot. Each missed a direct limit. The second and third had plain direct
p99 of 208,430 and 100,316 ticks. In the third, traced IPC alone had
p99 of 2,927,925 ticks. Optimizing only the stores after IPC cannot
eliminate that observed delay with scheduling held fixed. Counter
samples cannot distinguish guest scheduling from host interference.
The separate RX pass cannot replace a paired miss. There is no new
30-boot aggregate or physical timing claim.

## Reproduction

Use the [Arm setup](../../runbook.md) and a disposable clean checkout
with no concurrent OS builds. Keep a separate transcript for every run.
The trial uses the ordinary clock with
the patch applied only on candidate boots. Preserve every nonzero exit.

```
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
p=docs/qualification/dec28/trace-pair-span
logs=$(mktemp -d)
for n in $(cat "$p/order.txt"); do
    case "$n" in
        span-1|span-3) gzip -dc "$p/span.patch.gz" | git apply - || exit 1 ;;
        stock-2) gzip -dc "$p/span.patch.gz" | git apply -R - || exit 1 ;;
    esac
    target=test-trace-paired
    test "$n" != rx || target=test-serial-rx-pressure
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$logs/$n.log" 2>&1 || rc=$?
    echo "$rc" >"$logs/$n.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$logs/$n.sha256"
done
gzip -dc "$p/span.patch.gz" | git apply -R -
make GUEST_OS=none qualification-trace-pair-span-replay
make GUEST_OS=none test-trace-pair-span CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all'
make GUEST_OS=none test-trace-pair-span CC='gcc -fsanitize=thread -fno-pie -no-pie'
make GUEST_OS=none qualification-trace-pair-space-replay qualification-trace-endpoints-replay $(cat docs/qualification/dec28/trace-pair-space/targets.txt)
make test-host
cargo fmt -p xtask -- --check && cargo test --locked --offline -p xtask
```

## Regression evidence

[Replay](replay.gz) checks the launch and image pins, timing rows,
summaries, authority, pressure, refills, ordered decisions and loss
recovery. The direct cost verdict must also agree with independently
computed integer median and p99 comparisons. The [six rows](measurements.jsonl)
are in replay order, stock 1 through 3 then span 1 through 3. The
second candidate had one latency crossing by IPC return and two
after return. The third had four by return. The [22 previous replay
targets](archive.gz) passed. The [host tests](host.gz) and [xtask
tests](xtask.gz) passed after correcting an initial formatting failure
in the new reader. The .rc files beside compressed logs
record command status.

After reversing the patch a [separate stock boot](restore-stock.gz)
matched the initial image SHA-256 and passed protocol checks. It missed
direct, batch and combined p99 limits at 1590.87%, 40.04% and 40.06%.
This boot is outside the trial. No full OS gate or 30-boot run was
performed for this experimental change.

The [clean index export](clean.gz) reproduced all six measurement rows
byte for byte without the Arm SDK.
