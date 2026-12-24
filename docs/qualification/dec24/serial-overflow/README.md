# PL011 receive work and software overflow

[Issue 507](https://github.com/jordanhubbard/agentos/issues/507) ·
[Criteria](../../acceptance.md#bounded-pl011-receive-and-visible-loss-507)

## Failure and contract

On the Arm diagnostic path, an input stream could keep the service
inside the receive loop indefinitely. A reader falling behind could
also mistake a truncated stream for complete input. The driver counted
every arrival while dropping new bytes silently once the ring held 511.
The [old service](before.log) reported 656 arrivals and zero flags on the
overflow probe. The guest rejected this status before attempting a read.

The [driver](../../../../services/serial-mux/serial_pd.c) now reads at
most 64 data registers per IRQ or authorized READ. Assume MMIO accesses
return. Only RX interrupts are enabled. Leave the RX level asserted
with data pending. In [QEMU 10.2.1](https://github.com/qemu/qemu/blob/v10.2.1/hw/char/pl011.c#L248-L269)
data reads drop the interrupt level below the trigger. The [model uses
a one-byte trigger](https://github.com/qemu/qemu/blob/v10.2.1/hw/char/pl011.c#L332-L344).
Clearing interrupt bits after polling could erase an arrival concurrent
with the last read. The IRQ handler still acknowledges the seL4 interrupt.

STATUS retains its existing size. rx_count counts observed arrivals
including software drops modulo 2^32. The new [bit 4](../../../../kernel/agentos-root-task/include/contracts/serial_contract.h)
reports at least one software drop since OPEN. Hardware overrun remains
bit 0. Each subscriber retains its oldest queued bytes. READ advances
that subscriber only. A new OPEN resets counts and flags. The flag
does not report the exact number or positions of missing bytes.
On loss, discard incomplete messages and resynchronize the application
protocol. Ordinary diagnostic writers have no input grant.

## Evidence and reproduction

Use the [lab setup](../../runbook.md), SDK 0.8.0 and QEMU 10.2.1 TCG,
one Cortex-A57 vCPU on Arm virt. Apply only the contract header,
parent and xtask changes to 703e20e3d6 to reproduce the old-driver
test-serial-rx failure. Run these targets separately on the fixed tree.

    make test-log-ring-host
    make test-serial-rx QEMU_TEST_TIMEOUT=300
    make run-tests BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300
    make test-child-spawn test-trace-paired QEMU_TEST_TIMEOUT=300
    make test-log-rings test-log-isolation test-log-collector-fault QEMU_TEST_TIMEOUT=300
    make test-host
    cargo test --locked --offline -p xtask
    make gate QEMU_TEST_TIMEOUT=300

The [host register fixture](test-log-ring-host.log) holds the RX empty
bit clear through two polling calls. It verifies 64 byte reads per pass,
ordered continuation, independent subscriber errors, ring wrap, full
prefix retention and slot reuse. The [real IRQ probe](test-serial-rx.log)
checks STATUS before each READ. At generations 40 and 90 it requires
the first two eight-byte bursts and clean flags. After the second
receipt the launcher sends 640 patterned bytes. At 95 the driver
must have counted 656 bytes with only software loss indicated. The
parent checks the 511-byte prefix, then signals readiness for the next
eight bytes. At 99 it requires 664 arrivals, sticky loss and all eight
new bytes. The launcher requires the four receipts once each, in order.

These are distinct claims. QEMU shows overflow and subsequent interrupt
delivery. The fixed register fixture establishes the bound under
continuous input. Neither establishes physical FIFO behavior, resistance
to IRQ storms or a wall-time guarantee under replenishment waits.

All focused targets exited zero. The [OS gate](gate.log.gz) passed all 47
board checks with the optional RemoteOS SDL binary unavailable. The
offline Rust suite reported 477 passes and 10 ignored. focused.gz and
gate.gz list identical Git object IDs for the 1,885 checked build and
source inputs. The collector experiment below used a separate checkout.

## Paired collector experiment

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains
open. The [lab patch](collector/coalesce.patch) combines at most two
complete lines from one producer snapshot. Each line retains its identity
tag and the collector flushes pending output before publishing the tail.
The [host dispatcher probe](collector/host.log) verifies three lines in two
writes and two unconfirmed messages for a truncated reply. It does not
prove an exact IPC count on the target or all partial-write cases.

Three real boots on [one lab image](collector/images) passed the protocol
and the batch and combined checks. Direct p99 missed twice. Rate loss
and p99 increase are percentages. Negative values mean improvement.
A separate soak, other boards and builds shared the host.

|Boot|Direct|64 decisions|Combined|
|---|---:|---:|---:|
|[1](collector/1.log)|0.79 / 1939.81|0.50 / −1.62|0.49 / −1.67|
|[2](collector/2.log)|−1.16 / −88.74|1.26 / 5.11|1.30 / 5.32|
|[3](collector/3.log)|−1.16 / 997.42|1.37 / −28.37|1.31 / −28.36|

In boot one the traced direct p99 spent 2,690,012 ticks through IPC
return and 297 afterward. In boot three the split was 5,410 and
2,245,844. Refill waits can occur in either interval. Replacing logs
1–3 in a private copy of the previous [standard replay](../serial-header/series)
with the pilot logs [rejected those three](collector/rejected.json)
on the experimental marker. Do not enable this variant in default images.

To reproduce at the #507 commit, use an isolated checkout matching
collector-base.gz. Repeat the last command three times.

    git apply docs/qualification/dec24/serial-overflow/collector/coalesce.patch
    mkdir -p _build
    gcc -DAGENTOS_TEST_HOST -I kernel/agentos-root-task/include tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o _build/test-log-pairs
    timeout 10 _build/test-log-pairs
    timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
