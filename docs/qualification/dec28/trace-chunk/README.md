# Contiguous collector reads with a shared STATUS path

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base revision and tools](versions.txt) ·
[Run order](order.txt) · [Trial patch](experiment.patch.gz)

## Decision

Keep stock. One candidate and zero stock boots met all six limits.
The [replay](replay.gz) verifies all 600 generations and the separate
RX pressure run. Each paired boot used one Cortex-A57 TCG CPU with
2 ms per 50 ms for each of requester, service and collector. The
longest direct-through-drain observation was 34,362,803 ticks at
62.5 MHz (549.80 ms). No 30-boot cost claim follows.

Each cell gives median rate loss and p99 latency increase in percent.
Negative values indicate an improvement relative to that boot's plain
arm. Limits are strictly below 5 and 10 respectively.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | 3.17 / −9.42 | 4.00 / 1.23 | 4.19 / 17.86 |
| stock-2 | 2.89 / −95.70 | 86.26 / 214.63 | 86.07 / 205.33 |
| stock-3 | 7.61 / −0.25 | 3.53 / −18.49 | 3.40 / −18.45 |
| chunk-1 | 0.47 / 304.59 | −3.13 / 25.42 | −3.66 / 41.61 |
| chunk-2 | 20.39 / 1181.04 | 24.32 / 18.65 | 24.27 / 18.11 |
| chunk-3 | 2.69 / −4.31 | 3.01 / 2.96 | 1.38 / 2.94 |

The plain batch median varied from 381,069.5 to 6,078,238 ticks.
Host contention and guest descheduling can affect both arms. On
chunk-1, the traced direct p99 took 157,727 ticks against 38,984
plain. Of those traced ticks, 157,607 elapsed through IPC return.
For chunk-2, 3,102,245 of 3,102,791 elapsed through return.

The new BATCH_SAVINGS diagnostic holds each direct observation fixed,
subtracts up to a common number of ticks per traced batch (leaving
at least one), recombines by generation and ranks again. A binary
search finds the smallest cut passing both strict limits. On stock-1,
the batch already passed but the combined scope would need 1,219,031
ticks per batch. On both failed candidate boots no batch cut can
repair the direct result. This calculation includes time off CPU,
cannot predict rescheduling and leaves all measured verdicts unchanged.

## Design

The stock collector checks wrap, remaining line capacity and snapshot
end on each character. The candidate bounds a contiguous span before
the loop and checks each volatile byte once for newline and sanitization.
It accounts for consumed bytes after the loop. The Arm [candidate](chunk.asm.gz)
has successive byte loads and newline checks starting at 0x401240.
Compare the [stock collector](stock.asm.gz). Both use one serial WRITE
per complete line and at most four records per turn. The candidate also
uses the [shared STATUS function](../../dec27/trace-call/) for both
plain and traced calls. The experiment cannot separate these two effects.

## Host checks

The new collector test crosses 254 partial line lengths with 255 ring
wrap positions. A maximum-length payload contains DEL bytes. Its newline
and four more lines arrive after the first snapshot. The test checks
tagged bytes, write counts and consumed bytes and requires the shared
tail to stay fixed until the second turn. Both versions passed all
64,770 cases under GCC and Clang with address and undefined behavior
sanitizers. The host test substitutes the UART sink.

[Host CPU times](ns.txt) use the [existing benchmark](../../dec25/trace-one-pass/pairs.c).
Median thread CPU time for 250,000 pairs changed from 153.74 to
148.14 ms with Clang and from 162.46 to 153.56 ms with GCC. This
comparison isolates the collector and excludes seL4 IPC and scheduling.

## Replay and reproduction

Use the [lab setup](../../runbook.md), SDK in versions.txt and a private
checkout. Set PROOF to this directory's absolute path. Run the live
tests in order.txt with the original guest sources for stock and apply
the decompressed experiment patch only for chunk and RX. Other host
compilation and tests ran on separate CPUs during some launches.
The offline diagnostic uses the current checkout without the patch.

```sh
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
make -j1 GUEST_OS=none qualification-trace-chunk-replay $(cat "$PROOF/targets.txt")
cargo test --locked --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

For each version use a fresh scratch directory. Apply only the collector
part of the experiment patch for the candidate. Run each benchmark five
times in the recorded order with 1,000 warmup pairs per invocation.

```sh
tmp=$(mktemp -d)
for cc in clang gcc
do
    flags="-O2 -DAGENTOS_TEST_HOST -iquote . -iquote kernel/agentos-root-task/include -I platform/include -pthread -fno-strict-aliasing"
    "$cc" $flags -fsanitize=address,undefined -fno-sanitize-recover=all \
        tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$tmp/$cc"
    timeout 60 taskset -c 24-27 "$tmp/$cc"
    "$cc" $flags docs/qualification/dec25/trace-one-pass/pairs.c \
        tests/platform/log_serial_driver.c -o "$tmp/$cc-pairs"
    taskset -c 24 "$tmp/$cc-pairs"
done
```

The [34 existing replay targets](regress.gz) completed successfully,
including reproduction of earlier cost misses. The [host checks](host.gz)
cover formatting, policy, make test-host and the offline xtask suite
with 689 passed and 84 ignored. These observations cover the host
checker and the QEMU experiment. They provide no physical timing claim.
