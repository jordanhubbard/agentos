# Deadline diagnosis and grouped serial RX publication

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch order](order.txt) · [Tools and base](versions)

## Where the gate expired

The [first two failed gates](../cm5-tile-reply/) and the
[later continuing gate](../cm5-retire/#regression-evidence) used the
same Arm virt loader and interleaved serial RX image. Each published
the direct STATUS result and then ran the untraced control batch
before starting the traced batch. In all three the guest counter
had crossed 62,500,000 ticks before notification. Reducing only the
final collector wait cannot recover those particular deadlines.

| Generation | Direct ticks | Control ticks | Traced batch to signal | Total through drain check |
| ---: | ---: | ---: | ---: | ---: |
| 80 | 17,866 | 49,817,946 | 15,778,975 | 65,671,095 |
| 84 | 5,083 | 34,768,326 | 34,049,954 | 68,864,982 |
| 70 | 22,981 | 38,457,201 | 27,815,482 | 68,145,783 |

The total includes transitions, signal and subsequent polling. Counter
intervals include time descheduled. They cannot identify which thread
used that time. Two isolated retries of the last failure met the deadline
but missed throughput limits.

## Reading a new failure

The [launcher](../../../../xtask/src/cmd_test.rs) now prints a JSON row
with prefix `[xtask:test] trace drain failure` after the serial footer on
a matching paired drain failure. The original error and failed exit
remain authoritative. The [reader](../../../../xtask/src/qualification/trace_series.rs)
requires one matching failure, ordered peer and batch decisions and
consistent guest counters. A missing breakdown leaves the reason
unresolved. When present the replay checks the row against the serial
data and its position immediately before the failed verdict.

Use first_expired_boundary to distinguish an expired budget before
batch entry, before notification, on return from Signal or after it.
The control_kind field identifies the intervening work. The six
durations under ticks sum to finished. All other timestamps are
relative to the start of the traced direct call. A zero expired_poll
means the loop saw the tail catch up before reporting an overrun.
A receipt reflects this trusted test launcher and guest. No production
collector or tenant gains access to another producer.

## Experiment

Keep the [adjacent call order](../trace-rx-adjacent/) in both builds.
This includes setup in each arm's 65-call window and removes the
intervening control. Compare the stock append operations with a
[single capacity check](../trace-pair-space/) for the pair. The
producer still releases the direct and batch records separately.
It falls back to independent checks on wrap or insufficient room.
Both builds retain the same eight-word calls, 64 ordered decisions,
one signal, 32 rejected writes during stall, recovery, private slot,
budgets and one-second deadline. The shared host runs one Cortex-A57
TCG vCPU with affinity 24,26,28,30. These CPUs are shared. Host tests
and builds overlapped some trials on separate masks.

The host diagnostic was developed during acquisition. Its new output
is confined to failed launches. The reader checks guest image hashes,
ordered host input, console checkpoints and launcher summaries on
every successful run. It rejects reused timing columns, changed
decisions, missing windows and misplaced IRQ evidence. The failed
controls include only the first completed IRQ checkpoint. Replay
separates the failed launch from subsequent boards in the continuing
gate and checks its two host input writes and child-spawn failure.

## Results and decision

Keep the existing producer. Each cell reports median rate loss / p99
increase in percent against the plain arm on the same boot. The
combined sum excludes transition overhead. The window includes it.
Negative values favor the traced arm. Each limit must be strictly below
5 / 10, respectively. The largest traced window must stay below 1,000 ms.

| Boot | Direct | Batch | Sum | Window | Max drain ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| stock-1 | 19.91 / 4.17 | −0.50 / −6.96 | 12.93 / −6.61 | 13.42 / −6.61 | 787.28 |
| space-1 | 2.31 / −1.33 | 1.45 / 35.73 | 4.14 / 34.61 | 4.14 / 34.65 | 550.10 |
| space-2 | 0.71 / 8.85 | 0.44 / 9.49 | 0.63 / 9.67 | 0.64 / 9.72 | 647.73 |
| stock-2 | 1.77 / 6.82 | 0.98 / 13.57 | 0.93 / 13.49 | 0.93 / 13.48 | 501.00 |
| stock-3 | 45.32 / 0.12 | 10.78 / −20.80 | 11.55 / −14.09 | 11.55 / −14.09 | 650.71 |
| space-3 | 5.21 / 217.74 | 19.69 / 33.35 | 19.68 / 33.31 | 19.72 / 33.31 | 643.75 |
| space-pressure | unavailable | unavailable | unavailable | deadline failure | unknown |
| stock-pressure | 21.79 / −64.56 | 20.41 / −28.15 | 19.81 / −37.21 | 19.81 / −37.21 | 896.97 |

Only space-2 met all limits. The [pressure failure](space-pressure.log.gz)
left 61 complete decision batches and the first TX and IRQ checkpoint.
The launcher had not logged completion of its 40 bursts. The original
adjacent failure path recorded neither arm nor window duration. The
last visible record cannot identify which arm expired. Retain this
failure independently of every subsequent run. None of the RX
experiments qualifies as a boot in the 30-boot cost series.

## Failure instrumentation

The adjacent test parent now emits `window-expired` only after it has
sampled a failed window. The five fields give generation, traced flag,
direct ticks, batch ticks and total ticks. This branch leaves the
successful path's measurement boundaries and limits unchanged. The
launcher checks the serial prefix against which arm can have drained,
and reports direct, transition and batch duration. The batch includes
any drain in traced mode. A plain timeout involves no collector wait.
The batch_end category only localizes the first observed expired
boundary to that interval.

| Injection in generation 2 | Verdict | Elapsed ticks | Observed boundary |
| --- | --- | ---: | --- |
| [Withhold paired wake](withheld.log.gz) | failed | 62,670,194 | after_signal |
| [Delay plain batch](delay-0.log.gz) | failed | 68,935,333 | batch_end |
| [Delay traced batch](delay-1.log.gz) | failed | 62,826,414 | batch_end |

All three returned Make status 2. The first used 50 wait-loop yields
and spent 47,014,000 ticks after the skipped signal site. The latter
two used disposable patches that yield for at least one guest second
in the selected arm. These validate failure reporting only.

After removing the injections, stock [ordinary](test-serial-rx-adjacent.log.gz)
and [sustained RX](test-serial-rx-pressure-adjacent.log.gz) passed with
the reporting branch on CPUs 8,10,12,14. Peak windows were 249.32 and
395.65 ms. Ordinary window p99 increased 25.05% and sustained window
rate loss was 14.26%. Neither qualified. Do not attribute differences
between masks or builds to this branch.

The [diagnostic repeat](space-diagnostic.log.gz) applied the experimental
producer again with the new reporting branch, using the original
24,26,28,30 mask. The launcher sent all 40 bursts, overflow and recovery
inputs. This time the maximum traced window was 751.15 ms. Direct rate
loss was 15.65%. The repeat had a different guest image and cannot
supply missing counters for the earlier failure.

## Reproduce

[Measurements](measurements.jsonl) are the JSON lines emitted by
[replay](replay.gz). The reader verifies 19 captures including the three
failed gates, two historical retries, eight trial boots, three injected
failures and three post-change runs. Compressed command logs have matching
.rc files. The initial [build error](build.gz) came from restricting the
diagnostic helper to the qualification module. The [rebuild](build-fixed.gz)
exposes it to the launcher within cmd_test.

Use [the Arm setup](../../runbook.md) and the SDK in [versions](versions).
Use a disposable clean checkout with no concurrent OS builds. Run the
first eight trials on the base revision in versions. Keep every status
and transcript, including any failure. The guest source for these
trials predates the adjacent diagnostic branch. The archive verifier
runs on this commit without the SDK.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
space=docs/qualification/dec28/trace-pair-space/space.patch.gz
logs=$(mktemp -d)
for name in stock-1 space-1 space-2 stock-2 stock-3 space-3 space-pressure stock-pressure
do
    case "$name" in
        space-1|space-3) gzip -dc "$space" | git apply - || exit 1 ;;
        stock-2|stock-pressure) gzip -dc "$space" | git apply -R - || exit 1 ;;
    esac
    target=test-serial-rx-adjacent
    case "$name" in *pressure) target=test-serial-rx-pressure-adjacent ;; esac
    rc=0
    timeout -k 15 580 taskset -c 24,26,28,30 make -j4 "$target" \
        QEMU_TEST_TIMEOUT=300 >"$logs/$name.log" 2>&1 || rc=$?
    echo "$rc" >"$logs/$name.rc"
done
git diff --exit-code -- tests/child-spawn/parent_pd.c
```

On this revision, use the following checks. The three injected cases
must return 2 and emit a matching failed verdict and diagnostic. Check
the log even on an expected exit code. For the separate experimental
repeat apply the same space patch once, run the pressure target on
24,26,28,30 and reverse the patch before the gate.

```sh
set -eu
proof=docs/qualification/dec28/trace-rx-space
for patch in docs/qualification/dec24/trace-cutoff/withheld.patch "$proof"/delay-?.patch
do
    target=test-trace-adjacent
    case "$patch" in *withheld.patch) target=test-trace-paired ;; esac
    git apply "$patch"
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 || rc=$?
    git apply -R "$patch"
    test "$rc" = 2
done
for target in test-serial-rx-adjacent test-serial-rx-pressure-adjacent \
    test-log-collector-fault test-log-fairness test-log-isolation
do
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300
done
make GUEST_OS=none qualification-trace-rx-space-replay
make GUEST_OS=none CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all' \
    test-log-ring-host test-trace-pair-space
make test-host
cargo test --locked --offline -p xtask
timeout -k 30 2250 taskset -c 8,10,12,14 make -k gate
```

## Regression results

The [clean source export](clean.gz) reproduced all 19 measured rows
byte for byte without the SDK. [Sanitizers](sanitized.gz), [host
tests](host.gz), the [collector fault](test-log-collector-fault.log.gz),
[fairness](test-log-fairness.log.gz) and [three isolation
cases](test-log-isolation.log.gz) passed. The earlier [archive
regressions](archive.gz) include the paired producer, RX and kernel
clock checks. No scheduler, service API or default producer change
was selected. These results cover emulation and host tools only.

In [the gate](gate.gz) the interleaved RX run completed with maximum
drain 402.12 ms. Direct rate loss and p99 increase were −3.08% and
5.96%. Batch measured 2.41% and 23.59%. The combined measurement was
3.04% and 45.24%. Keep the missed limits and earlier failed gate in
the record. The direct default child-spawn run also missed the cost
target. Neither the short test nor replay replaces the 30-boot series.

The new interleaved image has a different hash. In an [object
comparison](identity.gz) using the gate's interleaved compile command,
the two parent objects differed with debug information and matched
after llvm-objcopy --strip-debug. For this comparison, run the logged
clang command for parent_pd.c with AGENTOS_SERIAL_RX_TEST and without
AGENTOS_TRACE_ADJACENT in kernel/agentos-root-task. Write to a scratch
object file. Repeat using clang -ivfsoverlay with use-external-names
false to substitute the base revision of parent_pd.c and
child_spawn_contract.h at their original paths. Strip each scratch
object, then compare with cmp. This establishes equality only for the
stripped parent objects. Treat the complete images as distinct.

The gate exited zero with 47 board checks passing, including the
two-guest network test. The [final host-side checks](final-checks.gz)
passed Rust formatting, the xtask suite (631 main tests, 80 ignored),
three historical replays and policy-check. The failed space-pressure
capture remains a separate negative result.
