# A single comparison for idle STATUS success

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools](versions) · [Order](order) ·
[Replay](../../../../xtask/src/qualification/trace_fold.rs)

The [earlier exact probe](../../dec26/trace-exact/) chose a reply
from the requested slot. Here the [requester](trial.patch.gz) checks
the actual returned register words and IPC buffer against one complete
success image. It checks the packed MessageInfo, opcode, byte count,
status, baud and all counter, error and unused bits. Every mismatch
enters the original validator, including all four denials per batch.
The caller still checks the application outcome. No reply cache or
change to the service, capability distribution or kernel.

In the [disassembly](requester.asm.gz) the batch Call at 0x402538
returns to XOR and OR operations, two paired loads of the four tail
words and one conditional branch to fallback at 0x402574. Application
checks follow that branch. The [host test](check.c) extracts the
same expression from all three patches and the constructor from the
SDK. It checks the exact success, all 576 single-bit changes and a
legitimate denial. The first compile included Arm syscall definitions
on x86. The second lacked AGENTOS_TEST_HOST. See [first](component.gz),
[second](component2.gz), [GCC](component3.gz) and [Clang](clang.gz).

The control is the [full frame and grouped output](../../dec31/trace-frame-group/)
build. Each timed boot runs 100 generations, alternating order under
private pool exhaustion with 64 batch calls per arm. Preserve the
2 ms in 50 ms reservations, 56 extra refills, current priorities,
ordered decisions, loss, recovery and one-second delivery checks.
Elapsed ticks at 62.5 MHz include scheduling and shared host delays.
Arm virt uses one TCG vCPU. No physical conclusions follow.

## Paired results

Median rate loss / p99 growth in percent. Each column must be below
5 / 10 before rounding. Combined ranks sum the intervals for each
generation before sorting. The plain arm in the same boot is the
only qualification reference.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| fold-1 | -0.27 / 62.45 | 2.84 / 16.93 | 6.62 / 25.93 |
| framegroup-1 | 2.17 / -96.23 | 3.41 / 1.68 | 3.12 / 0.64 |
| framegroup-2 | 0.37 / 1382.97 | 2.56 / 33.32 | 2.18 / 33.52 |
| fold-2 | -1.65 / -77.51 | 9.38 / 28.24 | 4.48 / 28.21 |
| fold-3 | 0.23 / -7.75 | -1.77 / 2.15 | -1.69 / 23.62 |
| framegroup-3 | 2.97 / 865.61 | 9.88 / 1.14 | 11.13 / 0.94 |

Zero of three candidates and one of three controls met all six limits.
All three candidates missed combined p99. In [replay](replay.gz), see
COMBINED_CROSSINGS. The traced batch by itself exceeded the combined
threshold twice on fold-1 and three times on fold-2. In fold-3, direct
and batch costs each passed. Generation 86 crossed on batch alone.
Generation 44 had 12,592,220 batch ticks plus 2,645,753 direct IPC ticks
and 6,500 after return, against plain combined p99 of 12,332,134.
Even deleting all direct time after return at fixed measured intervals
leaves both crossings. That rules out a direct append-only fix for
these observations. Changed scheduling could move the ranks.

The plain arms also vary. Of six ordered plain-to-plain comparisons
per profile, one framegroup and three fold comparisons passed every
limit. Only one of nine fold plain arms compared against framegroup
plain arms did so. These are directional sensitivity checks on repeated
data. They establish neither a causal explanation nor an adjusted pass.
The [screen](screen.gz) failed with Make exit 2. Keep the original
[30-boot result](../../dec29/trace-bounded/) and the deployed path.

## Reproduction

Use the [lab prerequisites](../../dec31/trace-asymmetric/) and a separate
clean launch clone at [base](base). Set lab to its absolute path.
Set MICROKIT_SDK to the recorded four-board SDK. The [reader parent](reader)
precedes these changes. Use this checkout for reporting.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK TRACE_FOLD_SCREEN
    make GUEST_OS=none test-trace-fold
    make GUEST_OS=none qualification-trace-fold-replay
    make GUEST_OS=none qualification-trace-fold-screen
    out=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fold-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out/live"
    make GUEST_OS=none qualification-trace-fold-replay SCHED_WORK="$out/live"

The [live rotation](live.gz) finished all ten launches. Check the lab
worktree if interrupted. Both receive pressure and stock restoration
passed. The RX profile does not define AGENTOS_TRACE_FIXED_PRESSURE
and exercises ordinary decoding. The [baud](fault.patch.gz) and
[residue](dirty.patch.gz) trials failed with their distinct required
verdicts. Stock image and all three stock component hashes matched.
Host compilation overlapped part of the rotation on separate CPUs.

The [guards](guards.gz) exclude private code from normal qualification
and check ELF substitutions. In disposable copies of paired receipts,
replacing fold-2.log.gz with fold-1.log.gz [failed uniqueness](duplicate.gz)
and replacing fold-2.elf with framegroup-1.elf [failed identity](swap.gz).
Both returned Make exit 2. The frame-group, frame-period and frame-flip
[prior replays](prior.gz) passed. The [host suite](host.gz) ran with
make GUEST_OS=none test-host -j4 and a fresh BUILD_TMP_DIR, 725 xtask
library tests passed and 201 were ignored. No production OS changes.
