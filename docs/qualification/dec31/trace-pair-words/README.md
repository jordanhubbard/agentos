# Arm paired loads and stores in full STATUS frames

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Lab revision](base) ·
[Reader parent](reader) · [Tools and topology](versions)

## Intervention

[Shortening the serial period](../trace-serial10/) increased total
serial retry time. Return to stock active reservations, each 2 ms
per 50 ms with 56 extra refills. Try reducing work on every STATUS
exchange. The [scalar control](scalar.patch.gz) reuses the [earlier
source patch](../trace-status-frame/scalar/trial.patch.gz), rebuilt on
the same lab revision as [trial](trial.patch.gz) and stock. The trial
explicitly pairs MR4–7 accesses on AArch64. Both variants use the
first four registers through CallWithMRs and ReplyRecvWithMRs. They
retain one synchronous exchange per decision. The service checks
the current badge and slot, reads live state, clears unused words
and returns unrelated requests and interrupts to ordinary dispatch.
The requester still validates all eight words for both outcomes.

The instructions access only the calling PD's normal IPC buffer,
at word offsets 4 through 7. Each word has eight-byte alignment.
The memory clobbers constrain compiler motion across the transfer.
The first two load outputs use early clobber because the second
instruction still consumes the address. The second pair can reuse
the base register without writeback. Neither store is a publication
primitive. Transfer still relies on the kernel IPC boundary.

### Linked code

* [Scalar requester](scalar-requester.asm.gz) clears four words with
  STR at 0x402074–0x402080. The [trial](requester.asm.gz) uses STP at
  0x402078 and 0x40207c, then LDP at 0x40208c and 0x402090. The batch
  sequence has STP at 0x402404 and 0x402408 and LDP at 0x402438 and
  0x40243c. In the last LDP x12 also holds the base address.
* [Scalar service](scalar-service.asm.gz) already has two STP at
  0x4007ac and 0x4007b0. The [trial service](service.asm.gz) adds
  an address calculation and uses STP at 0x4007b0 and 0x4007b4.
  No service store count reduction occurred here. Code placement,
  load ordering and register allocation also changed.

## Results

Each cell gives median rate loss / p99 latency increase in percent,
traced relative to plain within one boot, rounded after evaluation.
Negative values favor tracing. The unchanged limits are strictly
below 5 / 10 in each column. Guest time at 62.5 MHz includes scheduling
and host delays.

| Boot | Direct | Batch | Combined | Max drain ms |
| --- | ---: | ---: | ---: | ---: |
| trial-1 | 5.49 / 1275.93 | 2.06 / 35.34 | 4.78 / 33.42 | 298.99 |
| stock-1 | 1.41 / -41.07 | 4.34 / 0.28 | 4.19 / -0.8 | 345.60 |
| scalar-1 | -7.9 / 1099.89 | -4.6 / 18.17 | -4.57 / 18.17 | 552.90 |
| stock-2 | 9.22 / -72.29 | -0.11 / -1.49 | 0.4 / -14.02 | 270.96 |
| scalar-2 | 2.66 / -90.35 | -2.1 / 2.39 | -2.12 / 3.89 | 445.43 |
| trial-2 | 1.23 / 2732.48 | -1.73 / -23.09 | -1.11 / -23.15 | 551.89 |
| scalar-3 | -2.73 / 446.56 | -0.07 / 23.68 | -0.09 / 23.54 | 352.65 |
| trial-3 | 3.37 / 43.98 | 23.58 / 64.39 | 15.57 / 50.25 | 351.94 |
| stock-3 | 6.16 / 0.67 | 2.87 / -2.48 | 2.6 / -1.72 | 392.71 |

Stock and scalar each passed all limits once in three boots. The trial
passed zero of three. Direct p99 missed on every trial, even when the
batch and combined results passed in trial-2. All nine ordinary boots
completed 100 generations within the drain bound.

| Trial | Plain p99 ticks | Traced p99 ticks | Traced generation at p99 | IPC ticks in that sample | Validation and publication ticks |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 211919 | 2915847 | 40 | 2915737 | 110 |
| 2 | 105524 | 2988941 | 83 | 2988404 | 537 |
| 3 | 1897547 | 2732137 | 60 | 2732054 | 83 |

The traced direct samples at rank 99 spent over 99.9% of elapsed
time inside the measured IPC window, including scheduling. This
does not measure service CPU or identify the cause. The plain p99
varied by a factor of nearly 18 across trial boots. Do not infer a
stable instruction-level effect from these comparisons. Keep stock
and retain the failed 30-boot campaigns.

## Validation

The [live run](live.gz) had eleven exit-zero boots including RX pressure
and stock restoration. Two expected failures returned Make status 2.
A [wrong baud](fault.patch.gz) was rejected as unexpected idle slot
status. A [dirty MR7](dirty.patch.gz) on a denied slot was rejected as
a noncanonical reply. These faults exercise both reply branches. The
live launch checkout returned to clean stock. No production changes
or physical, OS gate or general service compatibility claims.

[Replay](replay.gz) verifies the launch order, image identities,
schedule, authority, pressure, unique timings, fault identities and
verdicts. The [cost screen](screen.gz) independently returns Make
status 2 for 0/3. Four private copies rejected a [reused stock
capture](stale-stock.gz) from trace-serial10, a [scalar log substituted
for trial](swapped-images.gz), the [wrong denial failure](wrong-fault.gz)
and a [changed rotation](wrong-order.gz). The [private image guard](guard.gz)
keeps all five additional builds outside the ordinary series.
[Earlier replays](regress.gz) cover chain, frame, scalar, repeated
STATUS, serial10 and proportional refills.

The [first host run](host-before-format.gz) failed the formatting
check in trace_series.rs. Ran make format before repeating the suite.
The [final host run](host.gz) passed with 702 focused tests and 188 ignored.

## Reproduction

From the reporting checkout with the repository dependencies installed

```sh
unset SCHED_WORK PAIR_WORDS_SCREEN
make GUEST_OS=none qualification-trace-pair-words-replay
make GUEST_OS=none qualification-trace-pair-words-screen  # expected rejection
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

For new boots provision a dedicated, clean disposable checkout at
[base](base), with the pinned [SDK and tools](versions) and the same
[Arm lab setup](../trace-status-frame/). Set lab to its absolute path.
Use a fresh private output path. The live recipe locks the lab,
refuses source changes at entry, applies one variant at a time, reverts
its patch on exit and verifies the worktree after each boot. Each
invocation has a 580 s outer timeout and a 300 s guest timeout. A
force-kill can leave a patch applied. Preserve the output and inspect
the disposable checkout before reuse.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
out="$(mktemp -d)/live"
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-pair-words-live \
    TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-pair-words-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-pair-words-screen SCHED_WORK="$out"
```

The live recipe captures the trial disassembly. For the optional
scalar comparison, while scalar-1 runs in the lab, use llvm-objdump
with the same symbols as the recipe and compare the image SHA256
before and after with paired/scalar-1.sha256. Neither assembly file
contributes to the timing verdict.
