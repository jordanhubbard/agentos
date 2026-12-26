# Serial pressure, shared ring lifetime and report integrity

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#collector-private-snapshot-492) ·
[Earlier cost evidence](../trace-rerun/README.md)

The requester emits human-readable timing fields through the serial
service after the samples finish. The collector also uses this service
for tagged trace lines. There is no reservation across serial requests.
These experiments use release SDK 0.8.0, Arm virt TCG QEMU 10.2.1 on
one vCPU, a 62.5 MHz counter and private rings. Other QEMU jobs ran on
the same host. Times include scheduling. No hardware result follows.

## Two collector lifetime experiments

The [first patch](collect.patch) copied up to 4,079 bytes into one
collector-private buffer before returning storage to the producer.
The single collector clears consumed positions as it formats lines.
One buffer suffices because the collector drains rings serially.
Producer reuse after release cannot change the copy. A malicious
producer can still race the initial copy. A collector crash before
output could lose bytes already acknowledged. No new mapping or
privileged interface was introduced.

All three launches failed after saturation. The collector was still
emitting the retained bytes while the parent printed timing fields.
The host rejected an [invalid digit](1.log), a [bad timing row](2.log)
and [incomplete phases](3.log). Do not reconstruct those timings.
The [unmodified collector](current.log) passed a separate functional
boot with the stronger order check. It missed all three cost tests.

The [held variant](held/held.patch) restored the original release point
after UART calls return. A host test poisoned wrapped ring storage in
the first serial callback and checked that the second line remained
intact. New data was accepted after release. This protects only bytes
already copied. Output routines can still report failed transmissions.
Consumption never establishes physical delivery.

|Held boot|Direct rate loss / p99 change|Batch|Combined|
|---|---:|---:|---:|
|[1](held/1.log)|5.99% / +3493.61%|1.41% / +31.49%|1.54% / +31.49%|
|[2](held/2.log)|7.03% / −95.23%|0.72% / +134.34%|0.95% / +134.10%|
|[3](held/3.log)|9.41% / +6314.06%|0.88% / −1.30%|1.01% / −1.30%|

Both variants passed their respective host integration checks, GCC
and Clang address and undefined behavior sanitizers, log ring QEMU
checks, all three isolation probes and collector fault tests. The
unmodified collector failed each patch's specific host assertion
([early](old.log), [held](held/old.log)) as expected. The early test
requires space back during the callback. The held test requires
the second record to survive deliberate overwriting during that
callback. Neither variant qualifies for adoption. The shipped collector
retains its original synchronous behavior and memory footprint.

## Replay and live validation

The previous reader checked each kind independently. An altered
[real log](../trace-frame/1.log) still passed after swapping a direct
decision and its batch. The [regression](red.log) failed as expected.
The first binary-only filter selected zero tests. The regression is a
library test. An initial separate host run in a partial workspace
without .git failed 17 cases. The full checkout passed the rerun.
See bin.log.gz, lib.log.gz and held/xtask.log.gz.

The [shared live and offline check](../../../../xtask/src/cmd_test.rs)
requires readiness, 100 alternating peer and batch outcomes, exactly
the expected loss notice and then recovery for the same producer.
Existing checks still verify generation numbers, decisions, slots,
clock, scheduling and timing fields. The [series reader](../../../../xtask/src/qualification/trace_series.rs)
requires a single matching board verdict. A competing PASS or FAIL
invalidates the receipt. It rejects instrumented driver results.
A compromised producer or host could still fabricate output.

## Reproduce the collector trials

Use separate disposable trees at 61f457e45c with the [paired build
dependencies](../trace-paired/README.md#procedures). PROOF is this
directory. For the second variant use held/held.patch instead of
collect.patch. The second launcher also used the shared order check
before the final instrumented-driver exclusion. The inputs files
record the exact component hashes, including the local Cargo.lock.

```sh
set -eu
unset AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT
ulimit -c 0
git apply "$PROOF/collect.patch"
make test-integration
for compiler in gcc clang
do
  "$compiler" -std=c11 -Wall -Wextra -Wno-unused-function -Wno-unused-parameter \
    -fsanitize=address,undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST \
    -iquote kernel/agentos-root-task/include tests/platform/test_log_serial.c \
    tests/platform/log_serial_driver.c -o _build/tmp/collector-test
  timeout 10 _build/tmp/collector-test
done
for id in 1 2 3 test-log-rings test-log-isolation test-log-collector-fault
do
  target=$id
  case "$id" in [123]) target=test-trace-paired ;; esac
  rc=0
  timeout -k 15 550 taskset -c 20-23 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
  echo "$rc" >"$id.rc"
done
```

For the negative host controls restore only services/log-drain/log_drain.c
in those disposable copies and rebuild the corresponding host test.

## Requester report framing

The early release failure also exposed a separate requester problem.
The prefix used serial_log_puts, which flushes even without a newline.
The first number then began a second serial request. The requester now
buffers a non-newline prefix with space for five 20-digit numbers,
four spaces and a newline. The newline flushes the complete row.
This changes post-sample reporting and failure messages. It changes
neither the 62.5 MHz clock reads nor the synchronous collector.
A longer record from a different producer may still span multiple
UART requests. No global console atomicity or authentication follows.

Use an unpatched checkout with the paired dependencies.

```sh
set -eu
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_REPLAY
cargo test --offline --locked -p xtask
make test-host
for target in test-trace-paired test-trace-adjacent test-serial-rx test-trace-batch
do
  timeout -k 15 490 taskset -c 24-27 make -j4 "$target" QEMU_TEST_TIMEOUT=300
done
timeout -k 30 3600 taskset -c 12-19 make gate QEMU_TEST_TIMEOUT=300
timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired
```

The four pressure cases passed functional checks. Each missed at
least one cost limit. Serial input used both private socket injections.
The [campaign file list](framing/files.gz) gives 1,883 Git blob IDs
and paths for the checked C, Rust, assembly, linker, TOML and Make
inputs in the private build copy. It excludes SDK files, generated
files, untracked dependencies and submodule internals. The local
Cargo.lock hash is in [final.inputs](framing/final.inputs). The gate
and four individual launches used the same target files and the
earlier [host verifier](framing/gate-host.patch), before exclusion
of the instrumented driver marker. The final host suite includes
this exclusion. The gate used a separate Cargo build directory.

## Serial request boundary probe

The [driver probe](framing/wire/driver.patch) counts validated write
requests beginning with peer- or batch-. After request 304 it writes
a lab marker through the existing UART. This is an intentionally
disruptive negative control outside the qualification campaign.
Use two private copies with identical Arm paired settings. In the
first use tests/child-spawn/parent_pd.c from 61f457e45c. In the second
use the new requester. Apply the driver patch in both. Run
`timeout -k 15 540 taskset -c 28-31 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300`.

The [prior requester](framing/wire/before.log) emitted a prefix
separately. The marker appeared between peer-drain and its number.
The parser rejected the row. The [first changed build](framing/wire/after.log)
timed out after 300 seconds, ending with the network virtualizer ready
and no requester result. Its image was 6,555,384 bytes. The [repeat](framing/wire/repeat1.log)
passed with 304 complete writes, but produced 7,841,528 bytes.
The digest comparison failed, so this is a distinct build. The earlier
binary was overwritten by rebuilding. Its digest and transcript remain.
[Parallel publication](../parallel-bundle/README.md) investigates the
observed overlapping generation. No root cause is assigned to the timeout.

The [initial gate](framing/gate.log.gz) exited zero with 25 Arm, ten
RISC-V and ten x86 QEMU passes. It used the previous kernel Makefile.
See the [final host suite](framing/final-host.log.gz) and [xtask tests](framing/final-xtask.log.gz).
The optional remoteos-sdl binary was absent. No claim covers that
external component. The later Makefile has its own gate evidence.

## Ordinary 30-boot campaign

[Result](framing/series/result.json) · [All measurements](framing/series/timings.json) ·
[Replay](framing/series/replay.json) · [Process log](framing/campaign.log)

The uninstrumented framed requester and original synchronous collector
ran sequentially on CPUs 20–23 for 1,048.814 seconds. This used the
previous kernel Makefile and the final host reader. Other gate,
soak and lab processes ran concurrently on the host. Every launch
completed the protocol and verified the 2 ms per 50 ms scheduling
receipts for all three roles. The 100 pairs per launch contain
13,000 measured serial requests each boot, or 390,000 across the
series. The exact cutoffs remain less than 5% median rate loss and
less than 10% p99 latency increase per boot. The middle columns
report medians over the 30 per-boot comparisons.

|Measurement|Rate loss|p99 increase|Rate misses|p99 misses|Pass both|
|---|---:|---:|---:|---:|---:|
|Direct publication|3.54%|4.97%|7|12|13/30|
|64-call batch|0.69%|1.35%|0|10|20/30|
|Combined|0.72%|1.21%|0|10|20/30|

Only nine boots passed all three comparisons. Both live and offline
Make commands returned 2 on the cost gate. The earlier 10/30 campaign
had two protocol failures. These data cannot establish a performance
improvement or a causal reduction in failures. Keep #492 open.
To replay from the repository root, use the same locked dependencies.

```sh
set -eu
src=docs/qualification/dec24/trace-snapshot/framing/series
work=$(mktemp -d)
for receipt in "$src"/*.rc
do
  case "$receipt" in */replay.rc) continue ;; esac
  name=$(basename "$receipt" .rc)
  cp "$receipt" "$work/"
  gzip -dc "$src/$name.log.gz" >"$work/$name.log"
done
rc=0
AOS_TRACE_REPLAY="$work" make qualification-trace-paired >"$work/run.log" 2>&1 || rc=$?
test "$rc" = 2
run=$(sed -n 's/^Qualification evidence: //p' "$work/run.log")
cmp "$run/timings.json" "$src/replay.json"
```

The replay matched the live JSON after removing only the replay flag.
A successful file comparison reproduces the failed cost verdict.
