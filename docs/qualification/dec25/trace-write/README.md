# Arm collector acknowledgement and cost screen, December 25

Based on 3cb606e5. Criteria are in the criteria files. This is one
AArch64 QEMU board per boot. No physical UART, durability or cross-host
claim. See [#492](https://github.com/jordanhubbard/agentos/issues/492).

## Failure and repair

The old drain accepted five damaged replies after real PL011 writes.
To reproduce in a disposable 3cb606e5 tree, apply just the serial_pd.c
diff from this revision and apply old.patch.gz with gzip -dc and patch -p1.
Run make test-log-rings. The old verifier returned success despite the
explicit acceptance marker in old.serial.gz. With the corrected collector
the old verifier failed (fixed.rc 2) because seven notices replaced two.
The new verifier checks the sequence and rejects damaged transcripts.

In services/log-drain/log_drain.c the Arm ring path uses seL4_CallWithMRs
with zero padding. The serial_output_frame.h contract checks label and
full-width result, transport length, caps, payload length, status and
unused words before conversion. Existing slot and transferred byte checks
still apply. No new mapping, capability or retry. A valid-looking lie
by the driver remains possible.

The ring test driver sends ACK1 through ACK5, then independently damages
the payload length upper bits, result upper bits, MR7, label and transport
length. Each payload must appear once and cause one loss notice. Recovery
must also survive the partial write and bad slot cases. The host stall
test mutates the fields of success, busy and bad-slot replies.

## Reproduction

Use the repository SDK environment and matching source (inputs.gz lists
Git blob IDs). Logs are gzip streams with adjacent command exit codes.

```sh
cargo fmt --check -p xtask
cargo test --locked --offline -p xtask
make test-host
make test-log-rings
make test-log-fairness
make test-log-isolation
make test-log-collector-fault
make test-serial-rx-pressure
make gate
taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

Run the last command three times in the ordinary tree, then three times
in a separate copy with direct.patch.gz applied. That experiment writes
a healthy tagged line directly into the existing transfer page. Its
test-log-rings run passed. It is excluded from production.

Each cell shows median rate loss / p99 increase in percent. Negative is
better. All six protocol runs passed within the one second deadline.
The cost screen requires each loss below 5 and each increase below 10.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|paired1|3.72 / 5.73|2.70 / -33.66|2.95 / -32.74|
|paired2|5.30 / 15.94|9.49 / -20.19|9.79 / -20.11|
|paired3|-0.10 / -1.83|2.16 / -24.58|3.41 / -24.46|
|direct1|1.74 / -7.94|1.26 / 41.87|1.31 / 44.39|
|direct2|5.16 / 358.36|0.92 / 102.05|1.06 / 101.31|
|direct3|1.58 / 0.80|1.56 / 0.77|1.11 / 42.78|

Neither qualified for a fresh 30-boot campaign. These small samples
under concurrent host load cannot establish causality.

Both variants passed 65,025 line pairs and 16,384 concurrent records
with GCC and Clang. The host begin_drain unused parameter required
disabling that warning under -Werror. Run for each compiler and tree.

```sh
out=$(mktemp -d)
gcc -O2 -std=c11 -Wall -Wextra -Werror -Wno-unused-function -Wno-unused-parameter \
  -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include -I platform/include \
  -pthread -fno-strict-aliasing -fsanitize=address,undefined -fno-sanitize-recover=all \
  tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$out/log-serial-test"
timeout 70 "$out/log-serial-test"
```

## Instruction diagnostic

The plugin counts verified executed instructions between HINT 110 after
staging and HINT 111 after accepting a successful reply. CSV columns are
request through SVC inclusive and return through validation. Exclude the
markers, kernel, service and interrupted halves. The plugin matches virtual
addresses and instruction bytes in the collector text. Identical code at
the same address in another PD could alias. These counts for instrumented
code cannot measure elapsed time, scheduler delay or overall overhead.
Do not pool any *-build or *-count boot into timing evidence.

For each variant use a fresh disposable tree and a fresh absolute work
directory containing the pinned QEMU plugin header (see
../../dec24/trace-scheduler/header.sha256). The before patch restores
the prior drain and adds markers. The after patch instruments this revision.
For inline apply inline.patch.gz after after.patch.gz. The launcher
diagnostic string is inherited from the STATUS experiment.

```sh
d=$PWD/docs/qualification/dec25/trace-write
export SCHED_WORK=$(realpath "$work")
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$d/count.c"
k=before
gzip -dc "$d/$k.patch.gz" | patch -p1
taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
e=_build/qemu_virt_aarch64/log_drain.elf
export AOS_TEXT="$SCHED_WORK/$k.text" AOS_COUNT="$SCHED_WORK/$k.csv"
llvm-objcopy --dump-section .text="$AOS_TEXT" "$e" "$SCHED_WORK/copy"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
llvm-objcopy --dump-section .text="$SCHED_WORK/check" "$e" "$SCHED_WORK/copy"
cmp "$AOS_TEXT" "$SCHED_WORK/check"
sort "$AOS_COUNT" | uniq -c
```

Both samples had 277 complete writes. The old path used 37 + 12
instructions and the checked path used 53 + 58. Disassembly shows an
out-of-line serial_output_call with request packing and reply unpacking.

## Forced inlining experiment

Applying only inline.patch.gz to the ordinary tree and repeating the
same three paired runs and ring recovery kept the protocol intact.
With separate markers the 277 instruction samples all used 37 + 36.
Lower local instruction counts did not suffice to qualify the variant.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|inline1|-2.87 / 3.62|27.85 / -26.31|25.56 / -26.03|
|inline2|5.14 / 7.32|1.18 / 69.74|0.86 / 69.73|
|inline3|1.39 / 9019.40|1.45 / -20.57|1.89 / -20.64|

In inline3 direct p99 rose from 31,751 to 2,895,501 ticks at 62.5 MHz.
The traced sample spent 2,895,193 ticks in IPC and 308 on validation
and publication. That interval includes waiting. It does not identify
the cause of the wait. Neither experimental optimization is enabled.

## Regression result

Formatting, enabled xtask tests, test-host, the five named log and
pressure targets and make gate passed. The gate logged 27 Arm, 10 x86-64
and 10 RISC-V QEMU passes including two-guest routing and durable
reconciliation (selected evidence in vnet.tar.gz). Input Git blob IDs
matched after the run. Gate success does not enforce the cost screen.
