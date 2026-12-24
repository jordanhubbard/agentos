# Full-width Arm PL011 headers

[Issue 505](https://github.com/jordanhubbard/agentos/issues/505) ·
[Criteria](../../acceptance.md#full-width-pl011-request-headers-505-492) ·
[Prior operation tests](../serial-authority/README.md)

An endpoint holder could send a full frame with register 0 or 1 above
UINT32_MAX. The shared unpacker narrowed both fields. A conflicting label
also went unchecked. An RPC identified as STATUS could therefore close an
owned slot. Medium severity, high confidence. This violates the wire
contract without bypassing the caller badge. The old driver
[closed the probe slot](before.log) in the negative control.

The PL011 receive loop now compares the label, opcode and exact length
before narrowing. It decodes up to three little-endian u32 fields from
MR2 and MR3. Requests and replies still occupy eight registers. Check the
IRQ badge before interpreting message info because a notification can
retain stale IPC metadata. Clear all unused reply registers. Other
services using the generic codec have separate contracts.

Use the [QEMU lab environment](../../runbook.md), SDK 0.8.0, QEMU
10.2.1 TCG, Arm virt, one Cortex-A57 vCPU. For the control at eb299c19f5
take only the parent and xtask marker changes from this revision.
Run make test-serial-rx QEMU_TEST_TIMEOUT=300 and expect exit 2.
With the decoder in place, repeat and require both input bursts and
`malformed headers denied, slot intact`. The test checks the response
label, register count, opcode and empty reply, queries the same slot
and closes it successfully. An independent slot carries diagnostics.
The three bad headers run outside the timed loop and only in the
ordinary child and IRQ test profiles.

    make test-log-ring-host
    make test-serial-rx QEMU_TEST_TIMEOUT=300
    make run-tests BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300
    make test-child-spawn test-child-late-write QEMU_TEST_TIMEOUT=300
    make test-log-rings test-log-isolation test-log-collector-fault QEMU_TEST_TIMEOUT=300
    make test-host
    cargo test --locked --offline -p xtask
    make gate QEMU_TEST_TIMEOUT=300

The [host test](test-log-ring-host.log) checks all six header lengths
against the C request types, every upper bit and adjacent byte counts.
[Arm QEMU](test-serial-rx.log) exercised actual calls and IRQs. The
[contract runner](run-tests.log) exercises valid configuration as well
as rejection. Existing sender authority, scheduler, batch size and
notification policy are unchanged. No physical UART was involved.

All focused targets and the [OS gate](gate.log.gz) exited zero. The gate
recorded 47 board checks. The optional RemoteOS SDL binary was absent.
The offline Rust suite reported 477 passes and 10 ignored. focused.gz,
gate.gz and series-inputs.gz contain the same 1,885 Git object IDs and
paths for C, assembly, linker, Rust and build sources in separate trees.

## Requester scheduling experiment

The [disposable patch](requester/requester.patch) doubles only the
pressure parent reservation to 4 ms every 100 ms. Serial and collector
stay at 2 ms every 50 ms. All retain 4% shares and extra refills. Require
one binding of each role with the exact settings and a distinct UART
marker. Run only in a disposable checkout with the [combined source
manifest](../intent-cancel/checks.gz) and original pressure tests.

    git apply docs/qualification/dec24/serial-header/requester/requester.patch
    timeout -k 15 540 taskset -c 8-11 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

Three sequential boots on [one image](requester/images) passed the
protocol checks. No boot met all costs. These are rate losses and p99
increases in percent. Negative values mean improvement. Concurrent QEMU
work contributed uncontrolled host load. The variant is rejected.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](requester/1.log)|11.32 / −87.97|52.75 / 38.80|52.22 / 38.83|
|[2](requester/2.log)|10.55 / 212.68|7.26 / 2.96|7.86 / 3.10|
|[3](requester/3.log)|11.56 / −52.25|−107.13 / 13.87|−106.74 / −2.09|

Replacing the first three ordinary records and exit codes in a separate
replay directory with these three pilots left 30 functional samples.
The [ordinary verifier](requester/rejected.log) rejected the mixed profile.
[Schedule checks](requester/rejected.json) failed on precisely boots 1–3.

## Standard paired cost

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
Rebuild in the private lab with no AOS overrides and run
`taskset -c 24-27 make qualification-trace-paired`. Each of 30 boots
must meet the original limits of less than 5% rate loss and less than
10% p99 latency increase for all three intervals. Each boot has 100
generations, a 62.5 MHz guest counter and a one-second deadline.
Medians below describe per-boot changes. They do not determine acceptance.

|Interval|Median rate loss|Median p99 change|Rate misses|p99 misses|Both limits met|
|---|---:|---:|---:|---:|---:|
|Direct|3.48%|−1.91%|9|9|14/30|
|64 calls|0.91%|1.69%|0|6|24/30|
|Combined|0.95%|2.09%|0|9|21/30|

All 30 passed function, scheduling and [authority](series/authority.json).
Only **9/30** met every cost limit. On each of the nine direct p99 misses
the traced p99 sample spent at least 99.57% of its time through IPC return.
That interval differed from the corresponding untraced p99 by at least
25,813 ticks. Validation and publication on the traced p99 samples took
at most 518 ticks. Scheduling can intervene anywhere. This shared-host
run does not identify a causal effect of the [decoder](../../../../services/serial-mux/serial_pd.c)
or qualify physical service latency.

[Live](live.log) and [offline](offline.log) both exited 2 on cost.
Repeat offline from the checkout root.

```sh
set -eu
src=docs/qualification/dec24/serial-header/series
work=$(mktemp -d)
for rc in "$src"/*.rc
do
    n=$(basename "$rc" .rc)
    cp "$rc" "$work/"
    gzip -dc "$src/$n.log.gz" >"$work/$n.log"
done
status=0
AOS_TRACE_REPLAY="$work" make qualification-trace-paired >"$work/run.log" 2>&1 || status=$?
test "$status" = 2
dir=$(sed -n 's/^Qualification evidence: //p' "$work/run.log")
cmp "$dir/timings.json" "$src/offline.json"
cmp "$dir/authority.json" "$src/authority.json"
sed 's/"replay": true/"replay": false/' "$dir/timings.json" | cmp - "$src/timings.json"
```
