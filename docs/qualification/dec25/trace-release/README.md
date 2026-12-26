# Collector progress during serial waits

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
[Measurement plan](criteria.txt) · [Driver checks](write-criteria.txt) ·
[Follow-up](updated-criteria.txt) · [Replay](replay.log.gz)

## Decision

Decode the eight-byte PL011 WRITE payload from MR2 after the existing
full-frame, label and byte-count checks. In [serial_pd.c](../../../../services/serial-mux/serial_pd.c)
both test dispatch and the real receiver use serial_write. It checks
the slot and badge before touching any client state or transfer page.
The high word still goes through the per-caller length cap. The existing
UART loop and full-frame reply encoding retain partial-write reporting,
bounded stalls and zero padding. No authority, scheduling or collector
policy change.

The [original ELF disassembly](paired/old-1.asm.gz) has a registered
handle_write at 0x4010a8 reached via table dispatch. The [revised ELF](paired/write-1.asm.gz)
branches for 0x2003 at 0x40078c, loads MR2 at 0x400924 and goes to
0x400ab4 for a direct call to serial_write at 0x4016a8. Other operations
still use the table. Text grew from 31,232 to 31,432 bytes.

[Paired measurements](paired/) from six launches in order old-1,
write-1, write-2, old-2, old-3, write-3. Values are median rate loss /
p99 increase in percent for 100 generations per launch, both strictly
below 5 / 10 required per scope. Every protocol and deadline passed.

|Driver|Direct|Batch|Combined|
|---|---:|---:|---:|
|old-1|2.53 / 1001.34|10.43 / 1.66|8.19 / -0.23|
|old-2|-2.38 / -93.50|4.35 / -0.30|4.73 / -0.27|
|old-3|-1.42 / 6794.73|-0.14 / -0.67|0.11 / -0.78|
|write-1|4.60 / 2425.43|0.60 / -0.53|1.02 / -0.49|
|write-2|2.29 / -98.74|1.59 / 3.03|1.33 / 3.02|
|write-3|2.54 / -89.81|3.87 / -36.60|5.73 / -36.54|

Batch limits passed on all three revised boots. Joint passes remained
one in three for each driver. In write-1 direct traced p99 was 2,839,901
ticks versus 112,452 control. IPC alone reached 2,839,775 traced p99
before publication. These are separate order statistics. In write-3 the
combined median rate failed despite separate passes. No 30-boot promotion
or aggregate improvement claim. Delays during direct IPC
still occur before the subsequent collector WRITE.

## Diagnostic runs

The [previous study](../trace-service-period/README.md) could see when
the requester resumed but had no observation inside the collector.
The [private patch](probe.patch.gz) samples the 62.5 MHz physical counter
at entry to the parent's nonempty drain turn, after the first record,
and just before handing back the snapshot. In this diagnostic image
alone, the collector writes those three timestamps into the last 24
consumed bytes before the release store. The parent reads them after
acquiring completion and before appending again. Indexing wraps within
the same page. The producer can forge its own data. This probe is only
for the cooperative test client and grants no new mappings. It is absent
from the paired measurements and the runtime driver.

The [reader](../../../../xtask/src/qualification/trace_release.rs)
checks the image receipts, schedule, authority, metrics and all 100
ordered generations per boot. It intersects each post-resume wait of
at least 25 ms with four intervals and counts which accounts for most
of the wait. The last includes the timestamp copy, tail store and any
delay before requester observation. A collector can be descheduled at
any sample. The values cannot isolate the exact store instruction,
attribute all delay to the UART, or measure pure CPU time.

|Three boots each|Any yield|Long waits|Before drain|Through first record|Rest of drain|After final sample|
|---|---:|---:|---:|---:|---:|---:|
|stock|24|19|0|2|16|1|
|scaled|40|33|0|5|17|11|
|sp25|126|49|0|9|24|16|
|updated|15|12|0|3|8|1|

All long waits included a yield. Stock and updated use the ordinary
2 ms per 50 ms per role. Scaled changes requester to 8 ms per 200 ms
and 248 extra refills. Sp25 also changes serial to 1 ms per 25 ms.
Updated uses the revised WRITE driver. Long waits decreased from 19
to 12 between stock and updated in these samples. The diagnostic
instructions, shared host load and small sample preclude causal claims.

## Negative controls

[Denial plan](deny-criteria.txt). Send five real seL4 calls with
poisoned unused registers. Check foreign and out-of-range slots, wrong
payload length, mismatched label and a truncated frame including the
reply length, error, cap fields and padding. The [initial probe](deny.log.gz)
printed success too early and violated the workload's idle TX invariant.
The [corrected version](delayed.log.gz) reports after generation 100
and passed. Corrupting one byte of the actual driver denial caused
the expected failure [before](corrupt.log.gz) and [after](broken.log.gz)
moving that marker. No cost credit for any injected run.

In private copies of stock-1.log.gz, deleting generation one's release-edge
row or replacing it with the following impossible timeline failed replay
as expected. See [absent](absent.log.gz) and [late](late.log.gz).

    release-edge 1 1 2 4294967295 0 0

## Reproduction

Base 94e99b4a, QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU, 2 GiB,
Microkit 2.3.1-agentos-e60776ac-cr2 release, Ubuntu clang 21.1.8.
Shared Linux i9-14900KF with overlapping gate and regression work.
No hardware acceptance. Use independent disposable trees. PROOF points
to this directory in the updated checkout. Capture stdout and stderr,
exit code and the SHA-256 of _build/qemu_virt_aarch64/agentos.img.

Use the base for old and the revised sources for write. For the denial
boots use the revised sources plus parent_pd.c.patch.gz for the early
marker or delayed.patch.gz for the corrected one. Additionally apply
serial_pd.c.patch.gz for corrupt or broken only.

    gzip -dc "$PROOF/$patch" | patch -p1
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/serial_pd.elf
    llvm-size _build/qemu_virt_aarch64/serial_pd.elf

Denial boots used 150 s QEMU and 420 s outer timeouts. For the first
nine diagnostic boots apply probe.patch.gz on the base. For scaled
and sp25 also apply the corresponding schedule patch from the
[period study](../trace-service-period/README.md). Rotate stock,
scaled, sp25 then sp25, stock, scaled then scaled, sp25, stock. Run
updated three times on the revision here with only probe.patch.gz.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300

On clean revised sources run the following checks.

    make qualification-trace-release-replay
    cargo test --offline --locked -p xtask
    make test-log-ring-host
    make test-log-rings QEMU_TEST_TIMEOUT=300
    make test-integration
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

For gcc and clang-21, from the root of a disposable tree run

    "$compiler" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -iquote kernel/agentos-root-task/include tests/platform/test_serial_stall.c -o "$tmp/tx"
    timeout 30 "$tmp/tx"

Both [GCC](gcc.log.gz) and [Clang](clang-21.log.gz) passed. So did
the [host ring tests](host-log.log.gz), [QEMU ring failure and recovery](rings.log.gz)
and [xtask suite](full.log.gz) with 593 passes and 19 ignored. The
new ignored replay was run separately on all 18 receipts.

[Integration](test-integration.log.gz), [host](test-host.log.gz) and
[OS gate](gate.log.gz) passed. The optional RemoteOS SDL binary was
absent. The gate covered the revised driver with 47 PASS markers.
The offline reader gained the paired checks while the gate ran.
