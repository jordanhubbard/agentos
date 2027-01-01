# Mixed Linux scheduling around x86 startup

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Repeat](repeat-criteria.txt) · [Exploratory dial comparison](dial-criteria.txt)
· [Versions](versions) · [Base](base)

The [previous slot 5 console](../cm5-connect/cpu/mixed/5.log.gz) ended
after the kernel's W+X check. Guest output cannot distinguish a host
thread waiting to run from one asleep or actively executing. The
opt-in [observer](../../../../tools/cm5-pool/boot_watch.c) takes
host samples independently of guest output. This applies only to the
direct mixed Linux test with stock TCG and a private operator directory.
It makes no native seL4, physical hardware or GPU isolation claim.

## Observations and limits

A single-threaded parent launches each x86 QEMU child and samples its
Linux task directory until the child exits. It retains the existing
CPU affinity and outer timeout. It does not read guest memory or open a
monitor. A pidfd reports child exit. The parent owns the wait status
and keeps the PID unreaped while sampling. Cancellation kills and reaps
that child. Parent death also requests SIGKILL in the child. No other
process group or machine is targeted. Reusing a sample file is refused.
The lab trusts the host, labels, procfs and output directory. Task IDs
and timings are privileged diagnostics, unsuitable for tenant access.
Instrumentation changes scheduling and carries no performance credit.

Each row records slot, sequence, CLOCK_MONOTONIC start and end in ns,
serial file length before and after, then five groups in order, main
thread followed by vCPU 0 through 3. Each group holds Linux TID, CPU
runtime ns, runnable wait ns and run count from schedstat. Missing
or incomplete thread sets are skipped. Gaps can include observer
descheduling. Fewer than two full rows cannot pass an observed boot.
The sampling interval is nominally 100 ms. Console lengths bracket
writes on the host. They cannot date the underlying guest instructions.

The [reader](../../../../tools/cm5-pool/boot_span.rs) consumes regular
files and checks the slot, sample sequence, stable distinct thread IDs,
monotonic counters and clock brackets, and serial offsets. It assumes
the operator paired each capture with the right VM. Overlapping clocks
alone do not prove identity. It selects rows entirely after the W+X
line and before the start of the init line, or through the last observed
output if init is missing. An inside count below two is unresolved.
lower_ns and upper_ns bracket time **between the retained observations**
only. The role triples are runtime ns / runnable wait ns / runs.
These counters do not partition elapsed time. For workers, dial uses the
first DIAL through CONNECTED or FAILED boundaries. The coordinator
comparison includes only samples strictly inside that worker interval.
The existing startup reader and workload tests still decide acceptance.

The [unnamed pilot](cpu/) failed with observer status 125. All four
x86 sample files were empty. The default QEMU process labels were
indistinguishable. QEMU's -name debug-threads=on supplies CPU N/TCG
names for the watched launcher only. Those names are version dependent.
The [paused QEMU control](guard.gz) launched four emulated CPUs with
-S and checked timeout, cleanup, stale-file refusal, short capture
refusal and preservation of a nonzero child exit. This is a harness
test only.

## Results

[CPU](named/) and [software Vulkan](vulkan/) passed both ordinary and
worker loss cases. The [first](r1/), [second](r2/), [third](r3/) and
[fifth](r5/) additional CPU deployments passed.

[Fourth run](r4/mixed/spans) reached init on all four x86 processes.
Worker 5 logged 21 TCP timeouts followed by a pending 22nd attempt
when its alarm fired. The coordinator accepted the other five workers
and released none. Worker 5 had three observations inside its boot
window. Its kernel timestamp difference there was 293.021 ms. During
the subsequent connection loop, 899 complete samples span at least
89.988 s. Every vCPU accrued runtime. The main thread accrued 1.872 s
runtime and 1.212 s runnable wait. The coordinator had 862 inner
samples over at least 86.290 s. All four of its vCPUs also accrued
runtime. This excludes total CPU starvation throughout these windows.
It does not show whether any packet arrived at the peer. A [live
snapshot](live) shows waiting threads at a single instant only.

[Sixth run](r6/mixed/5.log.gz) captured a delay before init on slot 5.
Linux printed W+X at 2.315502 s, reported an RCU stall at 61.331960 s,
reported a missed timer wakeup for 60,014 jiffies on the following
lines and entered init at 61.951065 s. The [host window](r6/mixed/spans)
contains 595 full observations covering at least 59.509 s. The CPU 1
thread accrued 0.223 s runtime, 0.330 s runnable wait and 70,756 runs.
Each of the other three accrued over 1.5 s runtime. The main thread
also accrued over 1.5 s runtime. These samples exclude continuous
host runnable wait on CPU 1 across the interval. They do not locate
a lost interrupt, measure idle time or identify a faulty component.
The [instantaneous snapshot](live6) cannot fill those gaps. The
previous silent console remains a separate uninstrumented failure.

The two unwatched controls on CPUs 16–31 both failed. Kernel output
interrupts slot 3's [CONNECTED](plain/mixed/3.log.gz) and
[RESULT](plain-repeat/mixed/3.log.gz) records respectively. The
startup reader rejected both despite successful computation.
A [third control](stock/) passed on CPUs 0–15. The raw lines remain intact. Separating the record transport from
kernel output needs independent testing. No joined line was accepted.

In run six slot 5 eventually connected and received the release byte.
The startup check still rejected its RCU stall. Only five workers
joined the [coordinator](r6/mixed/6.log.gz), which denied admission
before any map. [Make](r6.gz) reported timeout 124. Counting the
four watched ordinary and loss boots and six repeats gives eight
successful deployments and two failures. The initial unnamed pilot
and unwatched controls are separate. No comparison here estimates
a failure rate or proves that instrumentation corrected a fault.

## Reproduction

Use the [pinned Linux inputs](../cm5-early/#reproduce), QEMU 10.2.1,
stock x86 TCG and Linux ticks. The private launch path adds one
observer parent for each of slots 1, 3, 5 and 6 and enables QEMU
thread names. Use fresh labs on a trusted filesystem. No credentials
or guest memory are included in the numerical schedule files.

    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed CM5_BOOT_WATCH=1 CM5_LAB="$(mktemp -d)" "${args[@]}"
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_BOOT_WATCH=1 CM5_LAB="$(mktemp -d)" "${args[@]}"
    export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none qualification-cm5-mixed-vulkan CM5_BOOT_WATCH=1 CM5_LAB="$(mktemp -d)" "${args[@]}"

Repeat the middle command six times total for r1–r6. Omit
CM5_BOOT_WATCH for the controls and use the corresponding host CPU
mask. The two groups overlapped on a shared host. To replay the
pilot remove only the debug-threads argument from the watched command
in a private copy. The [refusals](refusals) cover incompatible settings.

    make GUEST_OS=none test-cm5-boot-watch test-cm5-boot-span
    make GUEST_OS=none test-cm5-boot-watch CC="gcc -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For a fresh worker capture run in the directory containing the logs,
using a reader built with rustc --edition 2021 from boot_span.rs.

    ./span 5 5.log 5.sched 6.log 6.sched
    ./span 6 6.log 6.sched

[Replay](replay.gz) passed on the 40 x86 captures. Negative checks
include a coordinator from another time window, changed slot, missing
row, reversed clock, changed thread, decreased counter, truncation,
FIFO, symlink and duplicate init line. The [sanitized guard](san.gz)
and [host suite](host.gz) passed. The focused Rust tests reported 675
passed and 162 ignored.
