# Full-width status receipts under Arm serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Previous pilot](../trace-fair/README.md)

## Final 30-boot qualification failed

[Live run](campaign.log.gz) and [offline replay](offline.log.gz) with [archived reports](offline.tar.gz) returned
2. The [timing reports](series/timings.json) matched except for the
replay flag. The [image identities](series/images.json) were consistent
for all 30. In the 29 completed boots the new status receipt, [authority
and pressure](series/authority.json), scheduling and [launcher timing
summaries](series/summaries.json) passed. Every auxiliary JSON report
matched on replay, excluding the run-specific result. Inspect numbered
log files in [series](series) for the full transcripts and .rc for the
harness verdict (0 success, 1 failed).

Only **6, 18, 28, 29 and 30** met all six strict cost limits. The table
counts only the 29 boots with complete measurements. Rate loss must be
below 5% and p99 increase below 10%. Misses in the columns can overlap.

|Scope|Rate misses|p99 misses|Pass both|
|---|---:|---:|---:|
|Direct|11|13|11|
|Batch|5|13|14|
|Combined|4|15|12|

In [boot 2](series/2.log.gz) generation 50 reached the one-second
deadline before signaling. At 62.5 MHz, 25,086,921 ticks through the
plain batch and transition plus 40,833,953 traced ticks before the
signal already totaled 65,920,874 ticks (1054.73 ms). The signal and
remaining wait took 119,158 and 33,776 ticks respectively with zero
yields. No other boot missed that deadline. The largest drain interval
in completed boots was 40,791,348 ticks (652.66 ms).

In 11 boots the [lower bound on direct latency through IPC return](series/ipc.json)
alone reached the cost limit versus the entire plain call. Two were
indeterminate and 16 below that limit. This includes dispatch and
descheduling. It cannot attribute a particular delay to the kernel,
service, requester or host. A cheaper append alone cannot repair the
11 observed misses if the other measured times stay fixed. Do not
infer a speedup or regression relative to a separate campaign from
these overlapping host runs.


## Why the comparison changed

In the [control boot](before.log.gz) the PL011 service returned
0x100000014 as the byte length of each successful STATUS reply.
The generic [IPC helper](../../../../kernel/agentos-root-task/include/sel4_ipc.h)
discarded the reply tag and narrowed MR1 to 20. The parent reported 100
successful paired samples. Those timings are ineligible. The same
[driver fault](high.patch.gz) produced a [terminal rejection](high.log.gz)
after changing the requester.

The [Arm requester](../../../../tests/child-spawn/parent_pd.c) now checks
a [full reply](../../../../kernel/agentos-root-task/include/contracts/serial_status_frame.h)
for both timed arms, the stall test, bad-slot probe and valid status
checks during RX and header tests. It sends all eight words as before.
The reply must have eight words, no transferred or unwrapped caps and
an exact match between label and MR0. Success requires a 20-byte
payload with SERIAL_OK. A bad slot requires four bytes containing
SERIAL_ERR_BAD_SLOT. Bytes beyond each payload must be zero. The
caller checks the expected decision and baud or RX counters as before.
A well-shaped false counter remains possible. No new capability or
service operation is involved. The generic IPC helper is unchanged.

[Host mutations](ring.log.gz) flip all 64 bits of all eight words and
four header fields in both response shapes. Varying baud, counters
and flags is allowed by the decoder. Both shapes also reject a matching
high bit on the label and opcode. The first [compile](type-conflict.log.gz)
found duplicate host types. The driver host fixture now uses the same
message and badge declarations as the decoder.

## Fault matrix

On the final requester each driver patch caused the specific terminal
failure `[child-spawn-parent] FAIL noncanonical serial status reply`.
The host also requires the live completion line exactly once before
the 100-pair completion line. A failure before completion cannot
supply it. Only these disposable builds modify the target driver.

|Injected fault|Patch|Serial|
|---|---|---|
|Bit 32 of MR1 set|[length](length.patch.gz)|[rejected](length.serial.gz)|
|Bit 32 of MR0 set|[opcode](opcode.patch.gz)|[rejected](opcode.serial.gz)|
|Nonzero MR7 after success|[residue](residue.patch.gz)|[rejected](residue.serial.gz)|
|Nonzero MR3 after bad slot|[denial](denial.patch.gz)|[rejected](denial.serial.gz)|
|Five returned words with the complete logical payload|[short](short.patch.gz)|[rejected](short.serial.gz)|
|Label disagrees with success|[label](label.patch.gz)|[rejected](label.serial.gz)|

Historical timing records remain readable. The [old 30-boot campaign](../trace-collector/README.md)
was [replayed](historical.log.gz) and rejected for [30 missing receipts](historical.tar.gz).
These checks assume the operator controls the launcher and artifacts.
A malicious generator of serial logs can fake text.
The [Rust regression](../../../../xtask/src/qualification/trace_series.rs)
also rejects a late, duplicated, prefixed or unknown version.

## Pilot and regression evidence

Three [pilot](pilot.gz) boots after the requester change and before
the new receipt passed the functional tests but each missed at least
one cost limit. Values show percent median rate loss / p99 increase.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](cost1.log.gz)|2.05 / −41.45|1.63 / 43.68|1.83 / 39.34|
|[2](cost2.log.gz)|5.97 / 0.86|0.94 / −24.65|1.06 / −24.64|
|[3](cost3.log.gz)|5.35 / 0.25|1.22 / 20.38|1.27 / 20.36|

The [pilot RX](rx.log.gz) and the final [41,608-byte RX](rx-final.log.gz),
[adjacent](adjacent.log.gz) and [batch](batch.log.gz) tests passed their
protocol checks. The [Rust tests](unit.log.gz) passed 550 with 15 ignored.
These exit statuses do not certify the paired cost limits.

## Reproduction

Use the [Arm setup](../trace-collector/README.md#setup) and
[tool versions](tools.txt). The private build copies have older Git
metadata. The [source manifest](source.gz) pins the actual C, assembly,
headers, Rust, TOML, Makefiles and linker scripts. The QEMU TCG runs
share one Linux host with separate CPU affinity masks. Deadlines
include descheduling. These are emulator measurements only.

```sh
proof=docs/qualification/dec25/trace-status-reply
taskset -c 16-19 cargo test --locked --offline -p xtask
taskset -c 24-31 make test-host
timeout -k 20 1800 taskset -c 24-31 make gate
for t in test-serial-rx-pressure test-trace-adjacent test-trace-batch
do
    timeout -k 15 540 taskset -c 24-27 make -j4 "$t" QEMU_TEST_TIMEOUT=300
done
timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired
```

For each fault use a fresh disposable copy. For example

```sh
gzip -dc docs/qualification/dec25/trace-status-reply/length.patch.gz | git apply
make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

For the original false pass use 453e1345 and apply high.patch.gz from
this directory. For offline replay start from a clean copy with the
final reader. Use the series directory here or in ../trace-collector.

```sh
work=$(mktemp -d)
for i in $(seq 1 30)
do
    gzip -dc "$proof/series/$i.log.gz" >"$work/$i.log"
    cp "$proof/series/$i.rc" "$work"
done
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
```

## Regression gate

The [pilot host](host.log.gz) and [pilot gate](gate.log.gz) passed before
the receipt requirement. The [final host suite](final-host.log.gz) and
[final gate](final-gate.log.gz) passed with the final reader and requester.
The latter contains 47 board passes across Arm, x86 and RISC-V, including
[two-guest routing and durable reconciliation](vnet.tar.gz).
The separate 30-boot failure is outside the ordinary gate.
