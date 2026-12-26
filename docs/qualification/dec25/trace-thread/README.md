# Cortex-A57 threading under serial IPC pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria recorded before launch](criteria.txt) · [Lab setup](../../runbook.md)

## Reproduce

Start with the [CPU comparison](../trace-core/README.md) setup on
Linux x86-64, i9-14900KF, QEMU 10.2.1 and SDK 2.3.1-agentos-e60776ac-cr2.
Use two working directories. Keep the ordinary image in the first.
In a disposable second copy run the following command from its root.

    gzip -dc docs/qualification/dec25/trace-core/irq.patch.gz | patch -p1

This lab image binds the serial IRQ budget and changes the requester
from 2000/50000 to 500/12500 µs. All three roles retain 4% shares and
extra refill slots. It changes two factors relative to the ordinary
image. A comparison within each pair varies only QEMU threading by
design. The host remains shared, including concurrent compilation.

Run normal-1, irq-1, irq-2, normal-2, normal-3, irq-3 in order.
Use multi-first for both second pairs and single-first otherwise.

    timeout -k 15 770 taskset -c 8,10,12,14 make -j4 test-trace-cpu-pair TRACE_CPU_ORDER="$order" QEMU_TEST_TIMEOUT=300

Each invocation stages one loader and image and starts two sequential
Arm virt boots with one Cortex-A57 vCPU and 2 GiB each. The accelerator
argument is explicit. There is no guest OS, instruction clock or
hardware acceleration. The ordinary a57-first and a76-first selectors
still compare CPU models using QEMU's default TCG threading.

The comparison requires the full child protocol, pool pressure,
authority checks, idle slot, collector loss and recovery, ordered
decisions, and a one-second deadline. Make returns failure for protocol
errors. Read costs_pass separately. Require a median rate loss below
5% and p99 increase below 10% in **each** of direct, batch and combined
before counting a cost pass. No diagnostic boot contributes to the
ordinary 30-boot qualification series.

## Original collector at f88f6c07

The new threading selector and its two launch orders ran against the
original collector. All 12 boots completed. Each combination of schedule
and threading passed every cost limit in **one of three** boots.
Within each schedule the image hashes matched across pairs. The saved
process arguments confirm the requested model, vCPU count, memory,
threading and distinct serial destinations. Uncompressed serial SHA256
digests matched all 12 report entries. Each directory includes raw
serial captures and QEMU stderr compressed with gzip.

Percentages show median rate loss / p99 increase. Negative entries
favor the traced mode. Use the unrounded report values for decisions.

|Pair|TCG|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[normal-1](normal-1/report.json)|[single](normal-1.argv)|26.3 / -98.85|-2.47 / 1.18|-2.21 / 1.24|
|[normal-1](normal-1/report.json)|[multi](normal-1.argv)|6.26 / 147.67|2.15 / -2.51|2.4 / -2.5|
|[irq-1](irq-1/report.json)|[single](irq-1.argv)|-32.72 / -29.29|0.35 / -3.46|-8.54 / -5.1|
|[irq-1](irq-1/report.json)|[multi](irq-1.argv)|4.41 / 0.38|0.96 / 22.02|0.79 / 41.22|
|[irq-2](irq-2/report.json)|[multi](irq-2.argv)|-0.3 / -2.17|1.17 / 16.77|2.28 / 17.32|
|[irq-2](irq-2/report.json)|[single](irq-2.argv)|7.15 / -2.2|2.98 / -17.67|1.39 / -21.2|
|[normal-2](normal-2/report.json)|[multi](normal-2.argv)|4.91 / -97|3.12 / 59.73|2.82 / 59.82|
|[normal-2](normal-2/report.json)|[single](normal-2.argv)|1.73 / -2.16|2.62 / -3.52|0.51 / -3.33|
|[normal-3](normal-3/report.json)|[single](normal-3.argv)|3.9 / 772.47|-12.64 / -24.67|-4.99 / -23.05|
|[normal-3](normal-3/report.json)|[multi](normal-3.argv)|-2.34 / -88.62|2.46 / -0.05|1.04 / -0.07|
|[irq-3](irq-3/report.json)|[single](irq-3.argv)|5.41 / 0.21|0.97 / 3.27|0.81 / 8.86|
|[irq-3](irq-3/report.json)|[multi](irq-3.argv)|2.75 / 0.34|0.89 / -5.62|0.93 / -3.55|

## Collector cursor change

[Criteria](wrap.txt) · [Service](../../../../services/log-drain/log_drain.c)
· [Test](../../../../tests/platform/test_log_serial.c)

begin_drain reads the shared offsets once and rejects values outside
the 4080-byte ring. drain_turn receives a private cursor for that
snapshot. Subsequent turns resume the same cursor. Index directly and
wrap at equality after each byte. This preserves the four-record turn,
line filtering, per-client attribution, loss reporting and release
store of the shared tail after the complete snapshot. A writer can
still change the payload. No new mapping or capability is granted.

The host test checks every possible starting offset with five tagged
lines. After four lines the shared tail must still equal its initial
value. The test forges out-of-bounds head and tail before resumption.
The fifth line must reach the captured UART exactly once, with the
correct final tail and byte count. The next snapshot must be rejected.
The existing 16,384 concurrent records and 65,025 line pairs also
passed. Repeat with both gcc and clang before and after the change.

    tmp=$(mktemp -d)
    "$compiler" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
      -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
      -I platform/include -pthread -fno-strict-aliasing \
      tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$tmp/test"
    timeout 30 "$tmp/test"

[Original GCC](old-gcc.log.gz) · [Original Clang](old-clang.log.gz) ·
[Updated GCC](new-gcc.log.gz) · [Updated Clang](new-clang.log.gz)

After building a pressure pair in each tree, inspect the linked AArch64 function.

    llvm-objdump -d --disassemble-symbols=drain_turn _build/qemu_virt_aarch64/log_drain.elf

The [original](before.asm.gz) has 112 instructions, including two
umull/msub sequences in cursor handling. The [replacement](after.asm.gz)
has 101 instructions with a direct byte load and compare against 4080.
Static instruction counts do not establish a latency improvement.

## Process loss and final capture checks

The harness now rechecks live direct costs against the saved serial
capture after QEMU exits. A contradictory late failure marker or
different direct result rejects the boot. The [unit tests](host-unit.log.gz)
include both negative cases using a saved serial log. These checks
were added after the first comparison started. The updated collector
runs below used both checks.

    cargo test --offline --locked -p xtask --lib cmd_test::trace_cpu

For the [interrupted pair](fault/report.json), start the ordinary
comparison with multi-first. Send SIGTERM to the first test QEMU
only after verifying that its command line names the private evidence
directory's cortex-a57-multi.log and tcg,thread=multi. The
[interrupted process](interrupted.pid) exited zero before producing
the required evidence. The harness marked its protocol failed and
retained the independent successful single-threaded run. [Make](fault.log.gz)
returned 2. A clean repeat followed.

[Fairness](fairness.log.gz), [host tests](final-host.log.gz) and
[Rust tests](final-xtask.log.gz) passed. Rust reported 579 passes
including the filtered subprocess and 15 ignored. Run from the ordinary
tree with the updated collector.

    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make test-log-fairness QEMU_TEST_TIMEOUT=300
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

## Updated collector comparisons

Run the same paired command on ordinary (regression, wrap-2, wrap-3)
and experimental (combined-1, combined-2, combined-3) builds. Order
was multi-first, single-first, multi-first in each group. All 12
completed. Only wrap-3 multi and combined-1 multi passed every cost.
All 26 serial digests and argument captures including the earlier
pairs and interrupted test matched their respective reports. The
updated loader and system hashes were stable within each schedule.
These trials overlapped other tests and the mode order differed from
the earlier trials. The measurements cannot establish a speedup or
regression from the collector change alone. Keep ordinary scheduling
and default QEMU threading.

|Pair|TCG|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[regression](regression/report.json)|[multi](regression.argv)|4.21 / -98.14|42.61 / 1.57|21.22 / -8|
|[regression](regression/report.json)|[single](regression.argv)|5.77 / 35.09|53.75 / -0.88|45.39 / -12.2|
|[wrap-2](wrap-2/report.json)|[single](wrap-2.argv)|4.98 / -99.05|-65.83 / 90.93|-68.84 / 90.8|
|[wrap-2](wrap-2/report.json)|[multi](wrap-2.argv)|4.34 / 1722.51|7.23 / 60.2|7.21 / 50.28|
|[wrap-3](wrap-3/report.json)|[multi](wrap-3.argv)|2.46 / -99.53|4.96 / -49.26|0.83 / -49.23|
|[wrap-3](wrap-3/report.json)|[single](wrap-3.argv)|-2.58 / 7370.07|9.19 / 47.41|11.01 / 47.28|
|[combined-1](combined-1/report.json)|[multi](combined-1.argv)|1.6 / -1.2|0.78 / -2.2|0.82 / -3.59|
|[combined-1](combined-1/report.json)|[single](combined-1.argv)|67.23 / 8.34|4 / -21.54|1.25 / -21.09|
|[combined-2](combined-2/report.json)|[single](combined-2.argv)|0.13 / -0.94|0.71 / 20.14|0.57 / 1.13|
|[combined-2](combined-2/report.json)|[multi](combined-2.argv)|-3.71 / 0.11|0.53 / 16|0.43 / 12.19|
|[combined-3](combined-3/report.json)|[multi](combined-3.argv)|76.48 / 21.67|-23.19 / 4.38|-21.58 / 5.68|
|[combined-3](combined-3/report.json)|[single](combined-3.argv)|0.3 / -12.83|0.53 / 22.13|0.59 / 23.67|

[RX pressure](combined-rx.log.gz) passed with the experimental
schedule and updated collector.

    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

## Ordinary system regression

[Full gate](gate.log.gz) returned 0 with 47 board passes on the
updated collector and ordinary settings. There were 27 Arm virt,
10 x86_64_generic and 10 RISC-V virt checks including negative probes.
All are emulator evidence.

    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

## Separate ordinary 30-boot campaign

[Criteria](series.txt). Restore the ordinary scheduler, unset
AOS_TRACE_REPLAY and AOS_TRACE_BATCH and run from a configured tree
without experimental patches. The first portion ran concurrently with
the system gate. The CPU masks differed. No exclusive host was available.

    timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired

**Failed.** [Make](campaign.log.gz) exited 2 after all 30 launches.
The [staged hashes](series/images.json) agreed. [Boots 7, 12, 16
and 17](series/timings.json) met every cost. Ten others completed but
missed costs and 16 failed the original one-second deadline.
The [earlier ordinary campaign](../trace-idle/README.md) had six cost
passes and nine deadline failures. The new campaign provides no
evidence of a system-level speedup. Host load was uncontrolled.

* All 15 [paired drain timeouts](series/cutoffs.json) occurred in even
  generations. These interpose the untraced batch of 64 calls between
  the traced direct request and its batch. The first expired boundary
  was before Signal in 11 cases, at Signal return in three and after
  that in one. These intervals include descheduling. The collector
  cannot make up time already lost before it was signaled.
* In [boot 19](series/19.log.gz), both generation 43 records arrived
  before the untraced batch exceeded the limit on its own, taking
  74,784,928 ticks at 62.5 MHz (1.197 s).
* The [post-return model](series/post-return.json) holds measured IPC
  and batch times fixed. Even eliminating all direct post-return time
  leaves nine of the 14 complete runs unable to meet all limits.
  Only one additional boot could pass under that optimistic model.
  Investigate the delays inside and between serial calls before
  spending more effort on the ring copy alone.

[Offline replay](offline.tar.gz) returned 2. The timing results matched
after removing the replay flag and all other JSON reports except the
run metadata matched byte for byte. From this evidence directory
uncompress 1.log.gz through 30.log.gz to a new directory alongside
copies of the corresponding .rc files. Run the following from the
repository root with work set to that directory's absolute path.

    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired
