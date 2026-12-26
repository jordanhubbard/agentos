# PL011 partial writes on the trace path

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](../../acceptance.md#pl011-stalls-on-the-trace-path-492)

Inspection after the [cursor pilot](../trace-cursor/README.md) found
that completion depended on a PL011 driver with unbounded TX-full
and busy loops. The old handler also reported success and incremented
the transmitted count when hardware or transfer memory was absent.
A collector blocked on the synchronous write could stop draining all
producers. No stuck FIFO was established as the cause of earlier
timing misses.

## Behavior and boundaries

The [driver](../../../../services/serial-mux/serial_pd.c) consumes the
[shared IPC definition](../../../../kernel/agentos-root-task/include/contracts/serial_contract.h).
One write permits 65,536 blocked flag observations across the banner
and payload combined. This finite work limit permits transient FIFO
pressure. A slow device may exceed it. A flag read that never returns,
continuous RX input, scheduling delays or an unavailable IPC server
can still prevent progress. There is no wall-clock or baud-rate
guarantee. The MMIO, IRQ, client and scheduling authorities are unchanged.

After the usual length and owner checks, unavailable output returns
SEL4_ERR_BUSY with SERIAL_ERR_UNAVAILABLE and the accepted payload prefix
length. Only FIFO-accepted payload bytes count toward tx_count. The sticky
SERIAL_ERR_TX_STALLED flag clears on slot reuse. Failure to clear busy
during initialization or configuration restores the previous control
register and leaves the divisors and client configuration unchanged.
An initialization failure leaves this instance unavailable until restart.
A successful FIFO enqueue cannot prove wire delivery.

The [collector](../../../../services/log-drain/log_drain.c) treats a
partial write as unconfirmed and sends a loss notice on recovery.
It does not repeat the accepted prefix. Legacy best-effort clients
such as [serial_log_flush](../../../../kernel/agentos-root-task/include/serial_log.h)
discard the reply. They cannot establish delivery. The shared transfer
page and broadcast RX still require trusted diagnostic clients.

## Checks

The [driver test](../../../../tests/platform/test_serial_stall.c) uses a
host register page with the actual dispatcher. Both compilers
used the system C headers.
GCC and Clang also ran the test under address and
undefined-behavior sanitizers. The linked collector and ownership
test ran in the host suite.

In the log-ring test image only, the PL011 service forces the full
flag after the first two payload bytes of a three-byte test record.
The actual collector must see the busy IPC reply and a two-byte
receipt before it can emit the recovery marker. A separate invalid
slot probe must also recover. The normal image has no fault trigger.
This exercises real seL4 IPC with an injected driver flag on QEMU,
without inducing a hardware FIFO failure.

Each of the [ring](rings.txt) and [first](isolation-1.txt),
[second](isolation-2.txt) and [third](isolation-3.txt) isolation boots contains one
standalone TX prefix, two one-message loss notices and one recovery
marker. Neither the failed suffix nor the rejected slot message was
printed. See [ring hash](rings.sha256) and [isolation hashes](isolation.sha256).
The [separate collector write fault](fault.txt) preserved the ring
through 32 drops and [passed the management checks](fault-result.txt).
See its [image hash](fault.sha256).

Use the [lab toolchain](../../runbook.md) with the December 23 lock,
four-board SDK and QEMU 10.2.1. The Arm emulator uses one Cortex-A57
vCPU, TCG, virt, 2 GiB and seL4 MCS. The gate and diagnostic builds ran
in separate local trees while the endurance job was active. Use free
test ports. The commands below use the CPU sets on the lab host.

```sh
set -eu
make test-log-ring-host
for compiler in gcc clang; do
  "$compiler" -std=c11 -Wall -Wextra -Werror -Wno-unused-function \
    -iquote kernel/agentos-root-task/include -O2 -g -fsanitize=address,undefined \
    -fno-sanitize-recover=all tests/platform/test_serial_stall.c -o "_build/$compiler-stall"
  timeout 10 "_build/$compiler-stall"
done
timeout -k 20 440 taskset -c 24-27 make test-log-rings QEMU_TEST_TIMEOUT=120
for target in test-log-isolation test-log-collector-fault test-trace-paired; do
  timeout -k 20 780 taskset -c 24-27 make "$target" QEMU_TEST_TIMEOUT=180 QEMU_TEST_SSH_PORT=12943
done
timeout -k 30 3600 taskset -c 16-23 make gate QEMU_TEST_SSH_PORT=12941 QEMU_TEST_TIMEOUT=300
```

The [paired pressure boot](test-trace-paired.log) used the [ordinary
paired image](test-trace-paired.sha256) without the log-ring injection.
All 100 pairs passed functional checks. Direct and batch comparisons
each passed both cost checks. Combined p99 rose 43.69% from 6,232,179
to 8,954,899 ticks. Combined median rate loss was 0.73%. The p99 of
a sum is determined by the ranking of the sums. Adding the two
component p99 values would give a different, invalid comparison.

## Default deadline failure

The [first gate](first-passes.txt) passed 22 board checks before the
[child test failed](failed-gate.txt). The plain request in generation
2 lasted 63,292,344 ticks (1012.678 ms), 63,292,251 through IPC and
93 in validation. Notification took zero ticks. The request did not
publish a trace. This failure is consistent with the [previous
deadline investigation](../serial/README.md). It gives no proof of
driver execution time or a unique cause. Keep the one-second deadline.

The independent [standalone rebuild](standalone.txt) at the same
settings completed all 100 pairs. Its maximum plain and traced times
were 13,996 and 47,885 ticks. Rate loss of 75.98% and p99 increase
of 174.48% missed the direct cost target. The [standalone
hash](standalone.sha256) differs from the [failed image](failed-image.sha256).
That pass cannot establish repeatability of the failed image.

```sh
timeout -k 20 1280 taskset -c 24-27 make test-child-spawn QEMU_TEST_TIMEOUT=300
timeout -k 20 1280 taskset -c 24-27 make test-peer-pressure QEMU_TEST_TIMEOUT=300
```

The [short-period test](../peer-pressure/README.md) retained one
percent shares for requester and serial, using 5/500 ms for both
instead of 10/1000 ms. The [report](pressure.json) covers three
sequential waves of eight concurrent single-vCPU boards, with stable
image and loader hashes. All [24 serial logs](pressure) passed 100
pairs and the one-second deadline. Peak plain and traced times were
498.93 and 499.20 ms. Direct rate loss ranged from 68.56% to 75.77%.
No pressure boot met both cost limits. This test profile remains
separate from default boot acceptance.

See [build inputs](inputs.sha256), [versions and sanitizers](tools.txt),
[host checks](host.txt) and [xtask tests](xtask.txt). During the first
host compile, -I placed the target stdio shim ahead of the system
header. The checked Make rule uses -iquote.

The [second gate](second-passes.txt) stopped at the same point on the
[same image](second-image.sha256). The [second untraced generation 2
request](second-failure.txt) took 62,824,891 ticks (1005.198 ms).
62,824,742 ticks elapsed through IPC and 149 in validation. Both gate
attempts used CPUs 16–23. The separate standalone run used CPUs 24–27.

## Ordinary Arm service reservation

The [change](period.patch) halves the ordinary Arm serial reservation
to 5 ms every 500 ms, preserving its one-percent share. It shortens the
interval between refills at the cost of halving the available burst.
The child requester and log collector keep 10 ms per second. Explicit
receiver groups and pressure profiles retain their own settings.
No priority or capability changes. The child test now requires the
post-configuration count for both roles exactly once. It emits the
confirmation after the timed samples via the existing serial path.

The [original inputs](inputs.sha256) and the experiments above precede
this change. Reproduce those in a disposable checkout by running
`git apply -R docs/qualification/dec24/trace-uart/period.patch` first.
For the following results use the [updated inputs](period/inputs.sha256)
without reversing the patch.

Three consecutive standalone boots on CPUs 16–23 used the
[same image](period/image.sha256) and completed the original 100 pairs.
Each peak below is in guest ticks at 62.5 MHz.

|Boot|Plain maximum|Traced maximum|Direct rate loss|
|---|---:|---:|---:|
|[1](period/1.log)|14,888|62,017,341|77.58%|
|[2](period/2.log)|61,920,791|61,958,924|77.50%|
|[3](period/3.log)|37,332|61,923,947|74.19%|

The worst elapsed time was 992.277 ms. These measurements leave
little margin and cannot establish a hard deadline. All three
missed cost. A requester with a one-second period can still wait
for its own budget. The one-second limit is unchanged.

```sh
set -eu
sha256sum -c docs/qualification/dec24/trace-uart/period/inputs.sha256
for i in 1 2 3; do
  timeout -k 20 470 taskset -c 16-23 make test-child-spawn QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12941
done
```

### Regression with the updated reservation

The [ring test](period/ring-1.log), [first](period/ring-2.log),
[second](period/ring-3.log) and [third](period/ring-4.log) isolation
tests again saw one TX prefix, two distinct loss notices and successful
recovery. The [collector fault](period/fault.log) retained the full ring
through 32 rejected writes. The [paired workload](period/test-trace-paired.log)
passed functionally. Direct rate loss was 2.00% and direct p99 fell 0.74%.
Batch and combined p99 rose 53.08% and 52.89% respectively.

The [pressure test](period/pressure.json) passed 24/24 on the 5/500 ms
requester and serial profile. Peak plain and traced requests took
495.75 and 498.92 ms. None of these boots met the direct cost target.
All three variants use distinct configurations. No qualifying 30-boot
cost claim follows. [Host checks](period/host.txt) and the
[xtask suite](period/xtask.txt) passed with eight ignored tests in
the latter. The ignored control capture ran separately on the
[diagnostic build](../trace-controls/README.md).

```sh
set -eu
for target in test-log-rings test-log-isolation test-log-collector-fault test-trace-paired; do
  timeout -k 20 780 taskset -c 24-27 make "$target" QEMU_TEST_TIMEOUT=180 QEMU_TEST_SSH_PORT=12943
done
timeout -k 20 1280 taskset -c 24-27 make test-peer-pressure QEMU_TEST_TIMEOUT=300
cargo test --locked --offline -p xtask
make test-host policy-check
timeout -k 30 3600 taskset -c 16-23 make gate QEMU_TEST_SSH_PORT=12941 QEMU_TEST_TIMEOUT=300
```

The [full gate](period/gate.txt) exited zero with 25 AArch64,
10 generic x86 and 10 RISC-V passes after the reservation change.
The [gate child boot](period/gate-child.log) confirmed both settings.
The slowest traced sample used 61,931,533 ticks, of which 61,915,596
were in the notification interval. This includes descheduling.
The gate checks the one-second functional deadline. It does not enforce
the cost target. Direct rate loss was 76.94% and p99 rose 256.79%.
The earlier failures remain evidence of a timing risk.
