# Serial call boundaries and fast returns on Arm

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay tests](../../../../xtask/src/qualification/trace_calls.rs)

**No candidate passed every pilot.** Retain the original scheduler,
transport, QEMU launcher and cost limits. All 15 boots passed protocol
checks. Six had additional instrumentation. The other nine compared
QEMU and endpoint configurations. No new release series follows.

## Where the long calls spent time

The [earlier individual durations](../trace-calls/README.md) span an
entire synchronous call. The [diagnostic patch](brackets.patch) adds
two readings of the same guest counter in the real serial service.
The requester records three differences in order.

1. Before sel4_call through the first service clock read after receipt.
2. From receipt through dispatch, reply encoding and the second service read.
3. From that reading through timestamp insertion, ReplyRecv and the
   caller's first counter read after sel4_call returns.

Each phase can include descheduling. The first and third also include
client work. These are elapsed times in a single-vCPU QEMU VM, without
any inference about kernel CPU time or physical latency. The extra
reads, additional private storage (153,600 bytes), frame padding and
later reporting change execution.

|Boot|Long calls|First interval largest|Middle largest|Last largest|
|---|---:|---:|---:|---:|
|[1](stamp-1.log.gz)|276|163|9|104|
|[2](stamp-2.log.gz)|285|173|1|111|
|[3](stamp-3.log.gz)|296|193|3|100|
|Total|857|529|13|315|

Long means at least 1,562,500 ticks at 62.5 MHz. Ties favor earlier
intervals. The middle interval took 36,591,486 of 2,463,584,444
ticks in long calls (1.49%). The [replay output](results.json) has
plain then traced statistics per boot. Each lab-calls group holds eight
calls with three hexadecimal 32-bit deltas each. The requester checks
ordering. Replay checks 38,400 triples against enclosing batch totals,
the exact groups, decisions and [timing reports](data.jsonl).

Only the private image tags status requests with 0x51494d45 in the
unused tail. The service writes its own receipt and response times
to MR6 and MR7 of that reply after ordinary encoding, including for
bad slots. The logical status length, badge checks, slot rejection,
message count and grants stay unchanged. The tag is forgeable and
exposes service timing even on denials. Never deploy this diagnostic
or run it with tenants. No production IPC consumer depends on it.

## Kernel paths within batches

The [older direct probe](../trace-donate/README.md) covered individual
calls. For batch calls the new [plugin](path.c) observes only markers
and four [instruction addresses](sites.txt) in the pinned SDK kernel.
It reads no guest registers or payloads. It counts entry to the
branch to slowpath or to the fast ERET in each Call and ReplyRecv
handler. These are instruction entries, without proof of successful
return from an instruction. The plugin and host have full VM authority.

|Private image|One fallback each way|One fast return each way|Extra events|
|---|---:|---:|---:|
|[Eight words, active](legacy.csv.gz)|12073|0|727|
|[Compact, active](compact.csv.gz)|12222|0|578|
|[Compact, caller funded](passive.csv.gz)|0|12731|69|

The CSV columns are ordinal, Call fallback, Call fast, ReplyRecv
fallback and ReplyRecv fast. Each boot supplied 12,800 brackets.
Other threads can execute IPC within a bracket. Exclude all windows
with extra events from path attribution. The three plugin image hash
files transcribe the launch receipts. They are not independent reads.

The [compact protocol](../trace-register/README.md) sends one slot
word and returns three words. The [caller-funded variant](passive.patch)
also binds serial's scheduling context to its IRQ notification.
Budget attribution changes and requires separate exhaustion, input
and fault testing. No production isolation claim follows.

## Pilots without counter or instruction probes

The [launcher](accelerator.patch) alternated explicit single and multi
TCG settings on one identical loader and board image, on CPUs 20–23,
in order single, multi, multi, single, single, multi. The [host
observations](topology.txt) record arguments, process IDs and affinity
from procfs. Both used one guest CPU, the same wall-based guest counter
and no instruction-count option. Host load varied. Some diagnostics
ran concurrently on CPUs 28–31. These short trials do not establish
causality. The series reader excludes the lab launcher marker.

|Configuration|Direct passes|Batch passes|Combined passes|All limits|
|---|---:|---:|---:|---:|
|Single|3/3|2/3|2/3|2/3|
|Multi|1/3|0/3|0/3|0/3|
|Single with compact caller-funded IPC|1/3|3/3|3/3|1/3|

[Single boot 3](single-3.log.gz) missed batch p99 by reporting
33.06% increase against a strict 10% limit. In the [additional
trial](combined.patch), direct rate loss and p99 increase reached
7.55% and 60.83% on boot 2. Boot 3 improved median throughput but
missed direct p99 at 10.82%. Faster kernel paths in one instrumented
build cannot certify costs in another. See the [launcher comparison](crossover.jsonl)
and [combined metrics](combined.jsonl) for every timing object.

## Reproduction

Use the [paired lab](../trace-paired/README.md#procedures), the
[pinned lockfile](../trace-capacity/qualification.lock) as Cargo.lock
and fresh private trees at 8094b3ac1c. PROOF is the absolute path of
this evidence directory from the newer revision. All patches target
the older source. The [initial manifest](source.gz) records blob IDs.
The [crossover manifest](crossover.gz) differs only in an intermediate
[test-only edit](crossover-tests.patch), excluded from the launcher
build. Never use these modified trees for a release or credentials.

In a fresh tree for each configuration set PROFILE to brackets,
accelerator or combined. Run brackets three times on CPUs 28–31.
For accelerator apply crossover-tests.patch and accelerator.patch,
then run the six modes shown in the table order described above on
CPUs 20–23. For combined apply the same two patches and combined.patch,
then run single three times. Keep separate logs and return codes.

```sh
set -eu
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_OUT AOS_SCHED_PROBE
case "$PROFILE" in
    brackets) git apply "$PROOF/brackets.patch"; cpus=28-31; modes="stamp stamp stamp" ;;
    accelerator|combined)
        git apply "$PROOF/crossover-tests.patch" "$PROOF/accelerator.patch"
        cpus=20-23
        modes="single multi multi single single multi"
        if test "$PROFILE" = combined
        then
            git apply "$PROOF/combined.patch"
            modes="single single single"
        fi ;;
    *) exit 2 ;;
esac
n=0
for mode in $modes
do
    n=$((n+1))
    export AOS_LAB_TCG="$mode"
    rc=0
    timeout -k 20 540 taskset -c "$cpus" make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$PROFILE-$n.log" 2>&1 || rc=$?
    echo "$rc" >"$PROFILE-$n.rc"
done
```

Build the separate instruction observer on the newer checkout. Use
a private SCHED_WORK containing the [pinned QEMU plugin header](../trace-scheduler/header.sha256)
and the same v0.8.0 SEL4_SDK. The [build](build.log) checks both
digests. Back in a fresh older tree per image set KIND to legacy,
compact or passive. Each observer CSV must be a fresh path.

```sh
export SEL4_SDK SCHED_WORK
make -f mk/qualification.mk qualification-trace-path-probe
cd "$PRIVATE_OLD_TREE"
git apply "$PROOF/$KIND.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" AOS_SCHED_OUT="$SCHED_WORK/$KIND.csv"
timeout -k 20 540 taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300
```

Replay on the current checkout with the locked dependencies.

```sh
cargo test --locked --offline -p xtask --lib trace_series::calls::
make test-host
cargo test --locked --offline -p xtask
```

The [initial host](early-host.log.gz) and [initial Cargo](early-xtask.log.gz)
runs failed because a test refactor omitted the topology file read.
Restoring it allowed the [host suite](host.log.gz) and [locked Rust
suite](xtask.log.gz) to pass. Rust reported 496 passes, zero failures,
ten ignored. All six trace call tests ran. The [existing FPU build](prior-build.log)
produced a byte-identical plugin with the old and new Make rules when
using the same source. The earlier private capacity variant used a
different patched source. No full OS gate or hardware assessment was
run for this host tooling increment.
