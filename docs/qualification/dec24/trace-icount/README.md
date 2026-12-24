# Serial trace copy cost and the guest clock

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#paired-trace-instruction-clock-diagnostic-492) ·
[Previous experiment](../serial-reply/README.md)

## What changed

The [private producer patch](short.patch) uses Clang inline copies of
exact power-of-two spans for contiguous constant lengths below 128
bytes. It preserves the byte loop for wrapping, loss count, cursor
ordering, message text, caller authority and the original consumer.
The paired workload publishes a 19-byte individual record and a 75-byte
batch. The linked requester has nine calls to memcpy in the
[original](original.asm.txt) and seven in the [candidate](short.asm.txt).
[Host boundary checks](bounds.c) checked exact-sized allocations and
the entire destination page at all 4080 offsets for 17 lengths and five
capacity cases. [Clang](clang.txt) and [GCC](gcc.txt) each passed
346800 comparisons with address and undefined behavior sanitizers.
[Ring tests](ring.log.gz) also passed.

## Diagnostic boots

The [private launcher](clock.patch) switches single-threaded TCG to
[QEMU instruction counting](https://www.qemu.org/docs/master/devel/tcg-icount.html).
Each shift sets virtual time per instruction. Timers, replenishments
and waiting remain observable. This model cannot estimate real CPU
cycles or physical latency. A shift can change which requests cross
a scheduling boundary. The [normal reader](../../../../xtask/src/qualification/trace_series.rs)
now refuses the diagnostic marker even with otherwise valid results.
This protects against accidentally importing a marked log. It cannot
detect a dishonest launcher hiding its clock configuration.

All 18 boots passed the functional protocol. Only seven distinct
pairs of direct and batch timing sequences appeared. Within every
three-boot group except short shift 4, the numeric sequences repeated
exactly. They cannot count as independent samples. The [regression](../../../../xtask/src/qualification/trace_icount.rs)
checks those counts, one image hash per variant, pressure, scheduling,
authority, decision order and all [reported timings](data.jsonl).
An [early replay](incomplete.txt) while files were still being
collected failed on missing evidence.

|Variant|Virtual ns per instruction|Direct median rate loss|Direct p99 change|Other misses|
|---|---:|---:|---:|---|
|Original|8|3.32%|+174.61%|None|
|Short|8|1.87%|−6.87%|None|
|Original|16|4.29%|−86.11%|None|
|Short, first two|16|2.27%|+635.87%|None|
|Short, third|16|2.65%|+747.31%|Combined p99|
|Original|32|−3.03%|−95.67%|Batch p99|
|Short|32|12.44%|−6.93%|None|

In [short shift 4 boot 1](short-4-1.log.gz), 350076 of 353821 ticks
at the traced p99 elapsed after the IPC return. This interval includes
validation, append and descheduling. It cannot be treated as a count
of copy instructions. In [original shift 4 boot 1](original-4-1.log.gz),
only 155 ticks elapsed after return at that mode's p99.

## Ordinary pilots

The same two QEMU 10.2.1 Arm virt images ran at the ordinary clock
with the diagnostic option unset. Each successful boot had 100
paired generations with 64 decisions per batch. Percentages are
median rate loss and p99 increase relative to plain service calls.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[Short 1](short-wall-1.log.gz)|1.67%, −90.92%|1.28%, 2.45%|1.64%, 2.01%|
|[Short 2](short-wall-2.log.gz)|2.41%, −98.08%|1.11%, −1.27%|0.87%, −1.07%|
|[Short 3](short-wall-3.log.gz)|4.67%, 4.84%|2.37%, −9.42%|1.82%, −0.78%|
|[Original 1](original-wall-1.log.gz)|Drain deadline after 86 visible peer records|—|—|
|[Original 2](original-wall-2.log.gz)|4.82%, −47.54%|0.90%, −0.28%|0.89%, −0.30%|
|[Original 3](original-wall-3.log.gz)|Drain deadline after 92 visible peer records|—|—|

Both failures exited 2 and their serial failure markers match the
host verdicts. Collector output can lag the failing generation.
No timings were inferred for either. These were sequential groups
on the same CPU set, with the candidate first. Three passes justify
a longer test. They cannot establish a causal improvement.

## Ordinary 30-boot campaign

**Rejected.** The [new series](series/timings.json) passed all cost
limits in 7 of 30 boots. The [image](live.image) matched the short
pilots. The launcher patch was absent. The [unmodified driver and
writer](../serial-quota/README.md#standard-pressure-on-the-combined-driver)
had 9 complete cost passes and 30 functional passes in the earlier
campaign. Keep the default writer. Host load and timing differed
between runs, so these counts cannot by themselves attribute the
regression to the writer.

[Boot 14](series/14.log.gz), [16](series/16.log.gz) and [21](series/21.log.gz)
failed the one-second drain deadline with 50, 72 and 82 visible peer
records respectively. Retain them as failed boots. The other 27
passed function, schedule and [authority](series/authority.json).
The longest recorded successful drain was 59736845 ticks (955.79 ms).
For those 27, counts of missed limits overlap. The percentages are
medians of per-boot comparisons.

|Segment|Median rate loss|Median p99 change|Rate misses|p99 misses|Both limits met|
|---|---:|---:|---:|---:|---:|
|Individual|2.19%|−1.48%|5|6|18|
|Batch|1.27%|22.17%|4|17|10|
|Combined|1.21%|26.03%|4|17|9|

Both [live](live.log) and [replay](offline.log) exited 2. The offline
[receipt](series/offline.json) matched live after normalizing only the
replay flag. The authority reports matched byte for byte. The default
gate ran concurrently on a separate CPU set. The next investigation
should capture the stage that expires on a missed deadline. There are
no complete tick reports for those boots.

## Reproduction

Use the [Linux setup](../../runbook.md), SDK 0.8.0, Arm virt TCG,
one Cortex-A57 vCPU, QEMU 10.2.1 and a disposable checkout. The
[original inputs](base.gz) precede the diagnostic patch. The new
[series inputs](campaign.gz) precede the producer patch and include
the diagnostic rejection check. These lists cover selected build
inputs. They exclude the SDK, tools and external artifacts.

```sh
set -eu
p=docs/qualification/dec24/trace-icount
out=$(mktemp -d)
unset AOS_TRACE_REPLAY AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_SCHED_PROBE AOS_SCHED_OUT
cargo test --offline --locked -p xtask --lib instruction_clock_replay
for i in $(seq 1 30)
do
    gzip -dc "$p/series/$i.log.gz" >"$out/$i.log"
    cp "$p/series/$i.rc" "$out/"
done
rc=0
AOS_TRACE_REPLAY="$out" make qualification-trace-paired >"$out/replay" 2>&1 || rc=$?
test "$rc" = 2
run=$(sed -n 's/^Qualification evidence: //p' "$out/replay")
cmp "$run/timings.json" "$p/series/offline.json"
cmp "$run/authority.json" "$p/series/authority.json"

git apply "$p/clock.patch"
for v in original short
do
    if test "$v" = short
    then
        git apply "$p/short.patch"
        make test-log-ring-host CC=clang
        for cc in clang gcc
        do
            "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
                -fno-sanitize-recover=all -Iplatform/include "$p/bounds.c" -o "$out/bounds"
            "$out/bounds"
        done
    fi
    for shift in 4 3 5
    do
        for i in 1 2 3
        do
            AOS_TRACE_ICOUNT="$shift" timeout -k 15 510 taskset -c 28-31 make test-trace-paired \
                QEMU_TEST_TIMEOUT=300 >"$out/$v-$shift-$i.log" 2>&1
            sha256sum _build/qemu_virt_aarch64/agentos.img
        done
    done
done
for v in short original
do
    if test "$v" = original
    then git apply -R "$p/short.patch"
    fi
    for i in 1 2 3
    do
        rc=0
        timeout -k 15 510 taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300 \
            >"$out/$v-wall-$i.log" 2>&1 || rc=$?
        echo "$rc" >"$out/$v-wall-$i.rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img
    done
done
git apply -R "$p/clock.patch"
git apply "$p/short.patch"
timeout -k 30 14460 taskset -c 28-31 make qualification-trace-paired
```

[Host](host.log.gz), [Rust](xtask.log.gz) and [gate](gate.log.gz)
checks on the unchanged producer passed with 480 Rust passes, 10
ignored tests and 47 QEMU board passes. RemoteOS SDL was unavailable.
The [host](checks.gz) and [gate](gate.gz) manifests matched the
pre-patch series inputs. These checks do not qualify the candidate.
