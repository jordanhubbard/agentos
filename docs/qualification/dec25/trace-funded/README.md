# STATUS caller work under pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Base 646b8501, [PL011 driver](../trace-reply/README.md).
QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU, release Microkit
2.3.1-agentos-e60776ac-cr2, shared Linux i9-14900KF host. Tests use
the real pressure requester and serial driver. No physical execution.

## Funding comparison before changing the requester

[Criteria and order](criteria.txt). Use the active service at the
base revision or apply [1250](../trace-fraction/1250.patch.gz)
or [2000](../trace-fraction/2000.patch.gz) separately as described
in the [funding experiment](../trace-fraction/README.md). All three
use the current driver and 4% nominal CPU per role. The caller-funded
images change accounting for synchronous work. No other test suite
was started during these nine launches. Host activity was uncontrolled.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

[All nine](data.jsonl) completed, images stable within each profile.
Median rate loss / p99 increase in percent. Negative means faster
recorded traced work. Limits strictly below 5 / 10 per scope.

|Profile|Direct|Batch|Combined|
|---|---:|---:|---:|
|[active-1](active-1.log.gz)|9.92 / 313.74|0.47 / -2.93|0.11 / -2.92|
|[active-2](active-2.log.gz)|1.76 / 46.52|1.87 / 8.46|2.06 / 0.85|
|[active-3](active-3.log.gz)|15.84 / 1410.58|3.88 / 4.73|2.51 / 6.95|
|[1250-1](1250-1.log.gz)|3.76 / 1231.5|1.5 / -27.25|2.17 / -26.97|
|[1250-2](1250-2.log.gz)|4.34 / 54.98|-5.94 / -9.8|-13.1 / -26.28|
|[1250-3](1250-3.log.gz)|-12.2 / 0.25|0.83 / 33.88|0.89 / 33.91|
|[2000-1](2000-1.log.gz)|2.9 / 34.12|3.51 / -35.66|3.37 / -12.46|
|[2000-2](2000-2.log.gz)|5.89 / 6.63|1.68 / -30.22|1.53 / -17.46|
|[2000-3](2000-3.log.gz)|4.92 / -0.51|0.94 / -0.08|0.97 / -0.22|

Only 2000-3 passed all costs. Keep the active service for the rest
of this work. No caller-funded result counts toward qualification.

## Requester code generation

[Selection criteria](requester.txt). The [parent](../../../../tests/child-spawn/parent_pd.c)
now inlines STATUS and keeps the serial failure reporter out of line.
The old helper stored a full decoded message including validated
padding. Inlining lets each caller discard unused data and keeps the
frame checks in the measurement. Timing boundaries, grants, scheduler,
message format and driver are unchanged. This changes the test
requester only. No speedup of general agent IPC is implied.

Build the paired image, then repeat its parent_pd.c compile command
from kernel/agentos-root-task with -fstack-usage and separate outputs.
Use the original source, only cold/noinline on fail, only always_inline
on status_call and both attributes. Measure with llvm-size and inspect
llvm-objdump -dr. The first shell compile picked up [Clang 23](clang23/size.txt).
Its STATUS offset failed a pre-launch SVC check. Repeating with
[Clang 21](size.txt) as used by Make and reading sites directly from
the linked ELF resolved that mismatch. With both changes object text
including constants fell from 29,335 to 26,073 bytes. Static
run_generation frame size fell from [1,296](original.su) to
[1,280](both.su) bytes. These figures exclude nested call depth.

## Executed intervals

Use the [driver observer setup](../trace-direct/README.md) in an
isolated disposable tree. Apply [count.patch.gz](count.patch.gz) to
that directory's count.c, keeping its launcher.patch and build
procedure. The [build](build.log) checks the kernel and header hashes.
Use child_spawn_parent.elf for text extraction, not the driver ELF.
Set AOS_SITE to the [linked STATUS Call site](sites.txt) for the
matching [text digest](text.sha256). Recheck the addresses in the
[base](original.dis.gz) and [candidate](both.dis.gz) disassemblies
for other builds. For each source run the paired command above
once without observer and once with it. Verify identical .text before
and after. The [clean](proof.sha256) revised paired launch also matched.

Start at return from the STATUS Call, checking the label, caps,
word count, opcode and payload length. Count matched requester
translation blocks through the next STATUS trap at the same site.
Reset on a mismatched block, kernel entry or CNTPCT read so only
uninterrupted intervals within a batch contribute. The shared helper
site in the base may serve direct calls too, but direct calls have
intervening counter reads. Verify the outgoing STATUS header before
recording the prior result and instruction count. This observer is
privileged, collects no message payload and is excluded from timing
qualification. Code matching cannot authenticate a PD. Counts omit
interrupted paths and the first and last partial intervals. They
cannot establish wall time or isolation.

|Result|Base instructions (observations)|Revised instructions (observations)|
|---|---|---|
|Allowed|119 (5899), 126 (5894)|72 (5903), 76 (5900)|
|Denied|104 (393), 111 (393)|67 (393), 71 (391)|

[Base CSV](original.csv.gz), [revised CSV](both.csv.gz).
Use gzip -dc on each file and pipe through sort and uniq -c.
Both [base](count-original.log.gz) and [revised](count-both.log.gz)
observer boots passed the functional protocol.

## Delayed failure tests

Apply one of the following patches at a time to the revised tree
and run the paired command on CPUs 20-23. The driver injects after
encoding. Check exit 2 and the specific guest failure.

* [Bad slot 98](denial.patch.gz) sets MR3 to one. The [requester](denial.log.gz)
  rejected a noncanonical reply after twelve complete batch rows.
* [Success 2000](idle.patch.gz) sets an idle counter. The [requester](idle.log.gz)
  rejected unexpected slot activity after sixteen complete rows.
* [Success 2000](length.patch.gz) sets the high length bit at position
  32. The [requester](length.log.gz) rejected the malformed response
  after sixteen complete rows.

Discard every fault, schedule and observer patch before regression.

## Regression and qualification

Use three separate build trees. In the first run

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

[xtask](final-xtask.log.gz) passed 589 tests with 15 ignored.
[Host](final-host.log.gz) passed. In the second tree run

    for t in test-trace-paired test-serial-rx-pressure test-child-spawn test-trace-cpu-pair; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

In the third tree run

    for t in test-trace-equal test-trace-slices test-trace-adjacent test-trace-early test-child-late-write; do
        timeout -k 15 580 taskset -c 24-27 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300

[Equal-work](trace-equal.log.gz), [slices](trace-slices.log.gz) and
[adjacent](trace-adjacent.log.gz) passed their functional checks.
In the equal-work diagnostic the untraced batch p99 values were
9,380,732 versus 6,664,642 ticks. Comparing the former to the latter
misses the strict p99 limit by a wide margin. This variability does
not excuse any measured miss.

[Early notification](trace-early.log.gz), [late write](child-late-write.log.gz),
[paired](trace-paired.log.gz), [RX pressure](serial-rx-pressure.log.gz)
and [ordinary](child-spawn.log.gz) checks passed. The
[CPU comparison](trace-cpu-pair.log.gz) passed protocol and missed
costs. [All 24](parallel.tar.gz) concurrent boards passed across
[three waves](parallel.log.gz). The [gate](gate.log.gz) passed 47
checks including two-guest VNET routing and durable reconciliation.

The [ordinary campaign](series/timings.json) completed 30 of 30
within deadline with scheduling verified. Nine met direct limits,
21 batch and 23 combined. Only boots 9, 22, 26, 28 and 30 passed
all costs. [Live](campaign.log.gz) and [replay](offline.log.gz)
failed the cost gate. All timing samples and auxiliary reports
matched excluding replay and result metadata. Use the
[replay procedure](../trace-pump/README.md) with evidence set here.

Retain the smaller requester and reduced matched instruction paths.
The previous [driver series](../trace-reply/README.md) also passed
all costs in only five boots. Host load, scheduling and both sides of
the measured pair can change between builds. No aggregate tracing
performance improvement or new soak is claimed.
