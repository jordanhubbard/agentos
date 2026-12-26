# Direct formatting in the collector TX slot

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight criteria](criteria.txt) · [Environment](../../runbook.md)

## Change and limits

The [collector](../../../../services/log-drain/log_drain.c) used to build
a NUL-terminated tagged line in a private buffer, determine its length
again and copy it to the serial transfer page. The ready path now builds
the line in its assigned slot and sends the exact byte count. It writes
no terminator there. Untagged messages still support chunking and now
copy and count in one pass.

The cold path retains a private line during OPEN and when a pending
loss notice must use the slot first. Both paths use the same synchronous
WRITE and receipt checks. An unconfirmed transfer counts once, including
when the UART received the bytes. There is no automatic resend. The
producer still cannot choose the slot or override its attribution. The
ring ABI, scheduling, service limits and capability distribution are
unchanged. The driver and collector remain trusted for delivery.
See the [trust boundary](../../../TCB.md).

The [serial dispatcher test](../../../../tests/platform/test_log_serial.c)
writes exactly 319 bytes through slot 1 with guards on both sides. It
truncates a receipt after output, truncates the next loss notice's
receipt, restores acknowledgements and checks the complete byte stream
and six WRITE requests. This includes the initial maximum-length line,
two loss notices, a withheld line which must never reach UART, and two
successful lines after recovery. The earlier concurrent, wrap, corruption
and 65,025 length-pair checks remain active.

## Host checks

Use a base tree at c89a08e8 and a tree with this change. For the
sanitizer controls use the updated test source in both trees, leaving
the respective collectors in place. Run the following for gcc and
clang in each root.

    tmp=$(mktemp -d)
    "$compiler" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
        -I platform/include -pthread -fno-strict-aliasing \
        tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$tmp/test"
    timeout 30 "$tmp/test"

All four passed. [Old GCC](old-gcc.log.gz) · [New GCC](new-gcc.log.gz)
· [Old Clang](old-clang.log.gz) · [New Clang](new-clang.log.gz).

## Host dispatcher timing

Use the [standalone C measurement](dispatch.c) in each unmodified
source tree. Set proof to the absolute path of this evidence directory.
Use the [same compiler versions](compilers.txt) and CPU for each pair.

    "$compiler" -std=c11 -O2 -DAGENTOS_TEST_HOST -iquote . \
        -iquote kernel/agentos-root-task/include -I platform/include \
        -pthread -fno-strict-aliasing "$proof/dispatch.c" \
        tests/platform/log_serial_driver.c -o "$tmp/dispatch"
    timeout 20 taskset -c 24 "$tmp/dispatch"

Each process warms up with 1,000 pairs and measures 250,000 more.
Each pair uses the generation-one peer and batch strings. Timing
includes the dispatcher, capture and byte comparison, with one
request per line. For each compiler run ten pairs, original first in
odd rounds and updated first in even rounds. [Elapsed ns](dispatch.csv)
came from a shared Linux i9-14900KF. The host denied perf hardware
counters, so these are wall-clock measurements only.

|Compiler|Median old ms|Median new ms|Decrease|New faster|
|---|---:|---:|---:|---:|
|GCC|105.839|72.657|31.35%|10/10|
|Clang|91.161|70.020|23.19%|9/10|

This measures a local component with host transport and a captured UART.
It excludes kernel IPC, scheduling and hardware delays. No end-to-end
performance or isolation claim follows from it.

## Arm paired measurements

Use the separate trees above on QEMU 10.2.1, single Cortex-A57 TCG
vCPU, Arm virt, 2 GiB, no guest OS, SDK 2.3.1-agentos-e60776ac-cr2
release. Run old-1, new-1, new-2, old-2, old-3, new-3 in order. The
host was shared, with concurrent compilation and test activity.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d --disassemble-symbols=uart_tagged_line,uart_emit,uart_send_slot,uart_puts _build/qemu_virt_aarch64/log_drain.elf

In the [old ELF](old-2.asm.gz), uart_tagged_line calls uart_puts,
which calls uart_emit. In the [new ELF](new-1.asm.gz) it calls
uart_send_slot directly on the ready path and uart_puts on fallback.
Each tree used one loader and image hash pair in all three pressure
runs. The two [loader ELF hashes](loaders.txt) differed. The program
header LOAD entries and SHA256 of each file-backed LOAD segment
matched. Both llvm-objcopy -O binary outputs also matched. These
are separate images and none of the launches is pooled.

All six passed the protocol. Only new-2 passed the six strict limits.
No end-to-end performance improvement is established. Retain the
simpler data path on the evidence of reduced copying and local cost.
Do not promote these pilots into the ordinary qualification series.
The gate remains open.

The [machine-readable metrics](data.jsonl) preserve all unrounded
timings. Each cell gives median rate loss % / p99 latency increase %.
Targets are strictly below 5% / 10%.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[old-1](old-1.log.gz)|-40.5 / 50.1|3.64 / -3.67|1.73 / -2.59|
|[old-2](old-2.log.gz)|6.92 / -7.29|3.09 / 1.6|3.91 / 1.6|
|[old-3](old-3.log.gz)|-5.23 / 76.37|-19.46 / 2.35|-6.67 / 2.34|
|[new-1](new-1.log.gz)|5.43 / -2.74|0.56 / 26.19|0.56 / 26.29|
|[new-2](new-2.log.gz)|2.09 / 7.9|1.13 / 0.17|0.83 / 0.05|
|[new-3](new-3.log.gz)|7.05 / 78.17|90.94 / 4.93|89.97 / 85.06|

The 90.94% rate loss in new-3 came from a 260,683 tick plain median
and a 2,876,173 tick traced median. At 62.5 MHz these are 4.17 ms and
46.02 ms. Of 100 generations, 46 plain and 55 traced batches reached
25 ms, with both reaching it in 13 generations. The 25 ms threshold
is descriptive. The traced median was lower than in either other
updated run. The plain median was less than a tenth of either other
plain median. These elapsed times include descheduling. This pattern
does not identify which thread executed during a long sample.

[Ring fault handling](rings.log.gz), [fairness](fair.log.gz) and
[RX pressure](rx.log.gz) passed on the updated tree.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-rings QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-fairness QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

The [host suite](host.log.gz) passed including the maximum tagged
transfer test. All three [Arm isolation probes](isolation.log.gz)
reported the expected client data faults. The separate [collector
fault](collector-fault.log.gz) test retained a full ring across
32 drops and obtained root boot observations. It does not demonstrate
collector restart or retained delivery through a reboot.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-host QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-isolation QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-collector-fault QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

The [full gate](gate.log.gz) returned zero with 47 board checks,
27 Arm virt, 10 RISC-V virt and 10 x86_64_generic. The two-guest
routing and durable reconciliation proof completed. All board results
here are emulator evidence. The gate does not establish the paired
performance target.
