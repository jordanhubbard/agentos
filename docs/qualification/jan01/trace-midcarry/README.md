# Aligned trace writes with the grouped collector

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) · [Criteria](criteria.txt) · [Repeat decision](repeat.txt) · [Build environment](versions) · [Order](order)

The [previous scheduling change](../trace-serial32/) missed combined
median rate in every trial. Return to [25 ms endpoints](../trace-frame-mid/)
and reduce the requester's work per trace. Test the [scalar writer](../../dec30/trace-carry/)
in combination with the full register STATUS path and grouped collector.
The requester aligns each source and carries unused bytes into the next
aligned 32-bit store for contiguous 19 and 75 byte records. Partial and
wrapped publications take the original fallback. No extra yield, turn
probe, changed authority or new budget. The normal OS sources stay intact.

## Fixed controls

One Arm virt core on QEMU TCG with seL4 MCS. The active requester and
serial service each get 1,000 µs per 25,000 µs. The collector gets
2,000 µs per 50,000 µs. Priorities stay 150/225/235, with 56 extra
refills each and zero flags. Each timed boot alternates arm order
across 100 generations under pool exhaustion. Each arm makes one
direct call and 64 batch calls including four denials. The traced
batch pays for the shared notification and drain. The one-second
deadline includes intervening plain work. Pair generation sums before
ranking combined timings. Evaluate each boot against its own plain
arm with the original strict bounds. No cross-boot substitution.

The [shared-header attempt](shared/) completed six timed launches,
RX and restoration. All three writer boots missed batch p99 growth
(+67.20%, +24.79%, +24.47%). They also failed the fixed ELF criterion.
In sampled builds, llvm-objcopy --strip-debug and -O binary produced
[identical bytes](shared/binaries) for each service across variants.
Full digests still differed. Retain this attempt separately and reject
its timing samples as duplicates if replayed as fresh measurements.

The repeat generates an isolated include only for parent_pd.c. Make
reconstructs both patches from the same scalar and control sources.
The reader checks launch pins, executable digest reports, ordered
records, recovery and timing uniqueness. The two archive sets have
independent private image exclusions. The *.elf files are text hashes.
[Control](mid.asm.gz) and [writer](carry.asm.gz) show the requesters'
disassembly including both inlined append paths.

## Reproduce

Use the [frame lab prerequisites](../trace-frame-five/) with the pinned
[base](base) and submodules. TRACE_FRAME_LAB must be a clean, disposable
clone separate from the reporting checkout. The original absolute
path /var/tmp/aos-five.J9mav3lX/lab enters debug information. Moving the
build may require a separate identity review. Never overwrite an existing
lab to reproduce this. Archived replay needs no running VM.

    export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset SCHED_WORK MIDCARRY_SCREEN
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-midcarry-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-midcarry-replay SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-midcarry-replay
    make GUEST_OS=none qualification-trace-midcarry-screen

Five profiles share a Make selection for order, RX and patch path.
Only serial20 and deep-group require appending the extra STATUS patch.
To check routing without launching guests, the selection portion of the
recipe was run separately through patch expansion, recording target,
step, nested Make test, variant and patch SHA-256. Removing the eight
new rows from [routes](routes.gz) reproduced all 116 [previous rows](routes-before.gz)
byte for byte. This checks selection only. Only the new rotations were
launched here.

## Results

Reject the isolated writer. [Measured percentages](costs.jsonl) show
median rate loss / p99 growth. Each boot needs loss below 5% and growth
below 10% in all three columns. The last column is the median traced
time between STATUS return and the end of the direct interval, in guest
ticks at 62.5 MHz.

| Boot | Direct | Batch | Combined | After IPC |
|---|---:|---:|---:|---:|
| midcarry-1 | 5.55 / 1.32 | 2.03 / -14.88 | 2.14 / -15.35 | 120 |
| mid-1 | -0.55 / 0.30 | 2.37 / -9.32 | 2.40 / -0.35 | 98 |
| mid-2 | 0.89 / -98.56 | 2.50 / -21.53 | 2.72 / -28.84 | 103 |
| midcarry-2 | 5.53 / 155.07 | 18.49 / -2.02 | 30.35 / -1.94 | 113 |
| midcarry-3 | 5.72 / -4.44 | 5.55 / -18.93 | 5.44 / -18.93 | 138.5 |
| mid-3 | 2.18 / -86.21 | 2.26 / 44.25 | 2.20 / 44.23 | 99.5 |

Every candidate missed direct median rate. Its three post-IPC medians
also exceeded all three controls. Those intervals include validation,
publication, accounting and scheduling delays. They cannot attribute the
difference to a single instruction or exclude host interference. The
control passed all six costs twice and missed two p99 limits once.

In midcarry-2 the plain direct p99 was 577,191 ticks. Generations 14,
38 and 57 already exceeded the strict 634,910 tick ceiling at IPC
return. At most one can do so. Even removing every tick after return
cannot repair that boot with the observed calls held fixed. In contrast,
the optimistic writer model in [replay](replay.gz) keeps the wrapped
record intact and removes all post-return time for the other 99
records. Direct would pass in boots 1 and 3, but combined still fails
in boot 3. This model neither measures pure copy time nor predicts a
different schedule. Investigate delays before STATUS returns alongside
batch service before investing in a different copy routine.

## Verification

* The [live run](live.gz) passed all launch checks including RX pressure
  and restored stock. Both [replay](replay.gz) and [exported replay](archive.gz)
  passed. The [cost screen](screen.gz) exited 2 with 0/3.
* An export with midcarry-1 copied over midcarry-2 failed on duplicate
  guest timings. The shared archive failed the image check both during
  reader development and [with final pins](refused-final.gz).
* [Clang](clang.gz) and [Clang with address and undefined behavior
  sanitizers](san.gz) passed test-trace-midcarry including 64,992
  direct and 64,096 batch aligned writes. The [previous replay](prior.gz)
  passed. [Host tests](host.gz) passed including 757 focused xtask
  tests with 216 ignored.

    make GUEST_OS=none test-trace-midcarry CC=clang
    UBSAN_OPTIONS=halt_on_error=1 make GUEST_OS=none test-trace-midcarry \
        CC='clang -fsanitize=address,undefined -fno-omit-frame-pointer'
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

No production change, physical measurement or 30-boot qualification.
