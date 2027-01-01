# Five millisecond scheduling with full STATUS frames and grouped output

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](criteria.txt) · [Lab patch](trial.patch.gz) · [Reader](../../../../xtask/src/qualification/trace_frame_five.rs) · [Order](order) · [Toolchain](versions)

## Why change both endpoints?

Earlier [instrumented boots](../../dec31/trace-frame-phases/) left five of
six over a limit even with measured batch time outside STATUS removed.
The [queue probe](../../dec31/trace-queue-edges/) observed delays on
both sides of the IPC boundary in a different schedule. The [earlier
5 ms trial](../../dec24/trace-five-ms/) missed batch costs on the older
transport. This experiment keeps the eight-word [register STATUS and
grouped collector](../../dec31/trace-frame-group/) implementation fixed.
It changes replenishment period and proportional burst at both endpoints.
It cannot isolate either endpoint's individual contribution.

| QEMU Arm virt profile | Requester budget / period (µs) | Serial | Collector |
|---|---:|---:|---:|
| framegroup | 2000 / 50000 | 2000 / 50000 | 2000 / 50000 |
| five | 200 / 5000 | 200 / 5000 | 2000 / 50000 |

Each role retains its active 4% CPU reservation, 56 extra refills,
zero flags and original priority. The private root checks the settings
before printing the binding receipt. Each timed boot alternates which
arm goes first for 100 generations. Each arm runs one direct STATUS
and 64 batch decisions with four denials per batch while the private
pool is exhausted. A shared notification and the time to drain both
records are charged to the traced batch. The one-second limit covers
the full publication interval. No added service, mapping or grant.

## Repeat

Use a separate clean lab clone at [base](base) with the vendor checkouts,
Cargo.lock and four-board SDK in [versions](versions). Run the following
from the reporting checkout on a trusted Linux host. Supply the absolute
lab and MICROKIT_SDK paths. The live target locks the lab and reverses
each patch between boots. Check lab status after interruptions.

    export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    unset FRAME_FIVE_SCREEN SCHED_WORK
    make GUEST_OS=none qualification-trace-frame-five-replay
    make GUEST_OS=none qualification-trace-frame-five-screen

For a fresh trial use an empty private scratch directory.

    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-five-live \
        TRACE_FRAME_LAB="$lab" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-frame-five-replay SCHED_WORK="$work/live"

The [launch order](order) covers the six timed boots, RX pressure on
the short period and an unpatched stock boot. The separate screen target
enforces all six thresholds per candidate. The reader requires exact
launch order and pinned binaries, rejects repeated timing captures and
checks the ordinary protocol on restoration. Keep new identities
separate if build paths or tooling change. Elapsed guest ticks at
62.5 MHz include scheduling and host delay. This host was shared,
including some overlapping host compilation on separate logical CPUs.

## Measurements

[Launcher rows](costs.jsonl) and [paired captures](paired/). The first
three columns are median throughput loss / p99 latency growth, in percent.
Negative favors tracing. The last column is the maximum elapsed time
from the traced direct probe through batch drain, in ms. Each boot uses
its own unmodified plain intervals. The gate uses unrounded ranks.

| Boot | Direct | Batch | Combined | Max ms |
|---|---:|---:|---:|---:|
| five-1 | 6.69 / −0.38 | 12.47 / 30.25 | 13.38 / 28.58 | 639.07 |
| framegroup-1 | −0.62 / −1.31 | 0.84 / 5.49 | 0.97 / 28.37 | 350.54 |
| framegroup-2 | −1.00 / 17.21 | −0.80 / 33.99 | −0.43 / 41.18 | 347.24 |
| five-2 | −2.62 / −26.69 | 12.93 / −40.83 | 12.86 / −40.81 | 296.20 |
| five-3 | −0.75 / 0.93 | 24.52 / 48.23 | 24.51 / 38.17 | 126.49 |
| framegroup-3 | 6.86 / −98.24 | 19.01 / 32.80 | 1.39 / 32.74 | 349.86 |

Zero of three boots in either group passed all six limits. The 5 ms
schedule passed direct p99 three times but failed batch and combined
median rate three times. All controls missed combined p99. Keep the
deployed schedule and [failed thirty-boot result](../../dec29/trace-bounded/).

The reader counts direct STATUS elapsed time through reply only.
Both thresholds are absolute, inclusive and measured at 62.5 MHz.
The 25 ms column is a subset of the 2.5 ms column.

| Profile | Arm | Samples | ≥2.5 ms | ≥25 ms |
|---|---|---:|---:|---:|
| five | plain | 300 | 40 | 0 |
| five | traced | 300 | 61 | 0 |
| framegroup | plain | 300 | 15 | 10 |
| framegroup | traced | 300 | 6 | 6 |

More direct calls crossed the lower threshold under the short period
even though none reached the higher one. These durations cannot count
kernel replenishments or explain all 64 STATUS calls in each batch.

## Verification and limitations

[All eight launches](live.gz) passed the functional checks, including
receive pressure and stock restoration. [Replay](replay.gz) recovered
all delay counts. The [screen](screen.gz) failed as required with Make
status 2. [Duplicate](duplicate.gz) substituted five-1.log.gz for
five-2.log.gz in a scratch copy. [Swap](swap.gz) substituted restored.elf
for five-1.elf. Each returned 2 with the expected reason. The four
[guard tests](guards.gz) checked endpoint and refill changes, exact
thresholds and exclusion of private images from the production reader.
[Prior replays](prior.gz) passed frame-period, frame-flip and fold.
The [host suite](host.gz) passed 727 library tests with 202 ignored.
No production scheduler change or new OS gate claim.

    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-frame-{period,flip}-replay qualification-trace-fold-replay

The [new clone and earlier lab](paths) have different paths in DWARF
and their packed images. The compiler recorded in the board ELFs is
Ubuntu Clang 21.1.8. The shell clang in versions is a different binary.
Comparing both unpatched builds using llvm-objcopy -O binary gave
matching loader, serial, requester and collector bytes. The root task
binary and full disk-independent boot image differed. The root task
also contains absolute paths. No whole-image equivalence across labs
is assumed. Keep the earlier pins intact.

All six timed boots in this clone had identical requester, serial and
collector ELF hashes. The two schedules produced distinct OS images.
A [fresh stock boot](fresh.gz) after moving just the disposable lab's
_build/qemu_virt_aarch64 output aside passed protocol and reproduced
the [stock hashes](rebuilt) and loader bytes at this path. This extra
check is excluded from the timed comparison.

[Export check](exported.gz) replayed the evidence directory from a Git archive using the reporting checkout. All eight ELF digest files were included.
