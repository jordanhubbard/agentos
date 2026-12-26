# Local Arm management via the second PL011

[Issue 444](https://github.com/jordanhubbard/agentos/issues/444) ·
[Acceptance](../../acceptance.md#private-arm-management-uart) ·
[Runbook](../../runbook.md#private-arm-management-uart) ·
[Authority](../../../TCB.md#qemu-arm-admission-port)

## Path and boundary

    trusted host operator → private Unix socket → QEMU PL011
    serial_pd ⇄ back page ⇄ serial_virt ⇄ front page ⇄ controller
    controller → manager protected call → worker and passive service TCBs

One Cortex-A57 under TCG, 2 GiB, virt, virtualization on, secure and
highmem off. Microkit SDK 2.3.1 debug. The [additional PDs](../../../../boards/rpi5/port.xml)
poll at 500 µs each per 10 ms, controller at 1000 µs per 10 ms.
The [base image](../arm-flood/README.md) supplies all other PDs.
Only serial_pd has the uncached second UART. The debug console stays
separate. Each page carries two 256-byte single-producer single-consumer
queues. Both ends trust each other's indexes. A full queue stalls the
upstream producer. There is no interrupt, DMA or worker mapping.
The harness checks the [CNodes](../../../../boards/rpi5/port.caps)
and frame location from the SDK report. No proof covers these additions.

The [wire format](../../../../kernel/agentos-root-task/include/contracts/arm_port.h)
uses one outstanding request. XOR catches some transmission errors.
It provides no authentication. The [controller](../../../../boards/rpi5/port.c)
rejects out-of-order requests. An initial version could exhaust the
sequence while busy. In the final version 255 is reserved for STATUS
and STOP until successful and idle. Only then is it consumed.
Disconnection cannot stop a running worker. A lost byte can desynchronize
the stream. Reboot resets sequence and epoch. Keep this port local to a
single trusted operator and terminate QEMU on ambiguity.

## Captured results

Two independent builds on madmax matched [all seven hashes](SHA256SUMS).
All four earlier admission artifacts remained identical. Private package
`_build/evidence/arm-port-wqiJHU` includes the three new artifacts,
inputs, notices and source extracts. Verify [media.sha256](media.sha256)
from that directory. The compressed disk was decoded and compared with
the original. The UART disk and loader are for QEMU virt only.

The [operator](../../../../xtask/src/qualification/arm/port.rs) records
each exchange. [Selected frames](frames.jsonl) include startup, faults,
last sequence and QMP exit. The table uses successful STATUS round trips
in microseconds, sorted at zero-based floor(p × count). It includes host
scheduling and TCG. The final column is worker one's counter at STOP.

| Run | Boot | Samples | p50 | p99 | Publications |
|---|---|---:|---:|---:|---:|
| NOZKPj | direct | 246 | 33577 | 72187 | 5121 |
| NOZKPj | direct, late stop | 250 | 27454 | 57600 | 171254 |
| NOZKPj | FAT | 246 | 34038 | 83481 | 5576 |
| hBIqMy | direct | 246 | 33805 | 54457 | 4573 |
| hBIqMy | direct, late stop | 250 | 30984 | 54653 | 164549 |
| hBIqMy | FAT | 246 | 33505 | 94457 | 5333 |

Both runs passed. The ordinary Arm suite arm-ezXDkO passed separately.
The default xtask run passed 350 tests and skipped the SATA integration
case, which passed separately via make qualification-desktop-write.
Host tests and policy checks passed. The first and fixed manifests
identify the source overlays before these narrative updates.
[Vendored headers](headers.sha256) matched both local trees.
This experiment establishes local execution control only. Network
authorization, persistence, migration and physical boot remain separate.

[Five admission runs](builds.jsonl) matched all seven artifact hashes.
They include 15 port boots. The standard repository gate uses its own
images. It ran against the first overlay and does not exercise the port.
The [gate](gate.txt) exited zero with 45 board PASS records.
