# Inline direct trace publication on Arm

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launches](order) · [Lab revision](base) ·
[Reporting parent](reader) · [Toolchain and topology](versions)

## Which bytes changed

The [prefix control](../trace-prefix/) selected an aligned destination
for a 16-byte copy inside a 19-byte record. The actual contiguous
records start on odd offsets. The source adjustment of one or three
bytes left two calls to the memcpy library routine. This
[private patch](trial.patch.gz) uses the compiler's constant-size
inline copy builtin for that span when available. The fallback,
partial retention, wrap, release store and loss accounting remain.
The caller still supplies arbitrary disjoint bytes. The collector
is the existing [two-record build](../trace-group/). Both experimental
writers use its exact ELF. Stock uses the ordinary collector.

The [timed requester](requester.asm.gz) selects the prefix at
0x402340. The branch at 0x402354 enters the one-byte path at 0x402448.
The branch at 0x4023c4 enters the three-byte path at 0x4024e4.
Across the two straight-line paths there are 38 LDRB and 38 STURB
instructions. Each copies 19 bytes with no call. Both paths reach
the release at 0x402588. This removes call overhead but retains
byte copies. The rest of run_generation still calls memcpy.

The [C test](../../../../tests/platform/test_peer_append.c) compares
the complete ring with the ordinary writer over 685440 combinations
plus malformed inputs. It also checks the exact 100-generation byte
sequence starting at the readiness record. Both the candidate and
control passed optimized ASan and UBSan runs using [Clang 21](_usr_bin_clang.gz),
[Clang 23](_usr_local_bin_clang.gz) and [GCC](gcc.gz). GCC exercises
the portable fallback when it lacks the builtin. An initial Make
extraction stopped at the end of a macro and failed cmp before
compilation. It now checks the whole inserted block up to the
first patch context line against [the header](peer_append.h).

## Timing

Arm virt, one TCG vCPU, seL4 release MCS. Keep 2 ms per 50 ms
for the requester, serial and collector, 56 extra refills each and
the prior priorities. At each of 100 generations both arms run
one direct STATUS and 64 further STATUS decisions including four
denials. Alternate the order, issue a single notification and keep
the one-second drain limit. Guest elapsed time includes scheduling
and host delays. Shared CPU affinity does not reserve host cores.

Each cost cell gives median rate loss / p99 latency increase in
percent. Require strictly below 5 / 10 separately for each scope
before rounding. Negative values favor tracing. Drain is maximum
direct start through drain in ms. Post is median traced direct
elapsed ticks after return at 62.5 MHz.

| Boot | Direct | Batch | Combined | Drain | Post |
| --- | ---: | ---: | ---: | ---: | ---: |
| inline-1 | 5.42 / 2.16 | 2.97 / 64.67 | 1.47 / 64.85 | 449.02 | 92.5 |
| prefix-1 | 2.01 / 843.9 | -3.59 / -21.91 | -1.67 / -2.27 | 395.41 | 122.0 |
| stock-1 | 1.66 / 1.27 | 1.6 / -0.29 | -0.13 / -0.78 | 349.4 | 103.0 |
| prefix-2 | 3.66 / 2.68 | -164.84 / 65.53 | -62.21 / 65.58 | 300.57 | 131.0 |
| stock-2 | 7.47 / -4.29 | 1.23 / 64.13 | 1.48 / 64.07 | 350.18 | 99.0 |
| inline-2 | 1.58 / -59.36 | -3.47 / 2.18 | -1.87 / -39.17 | 99.48 | 92.5 |
| stock-3 | 1.38 / -94.85 | -5.31 / 25.36 | -4.89 / 25.32 | 599.52 | 101.5 |
| inline-3 | 3.64 / -98.32 | 0.49 / 66.24 | 0.8 / 66.18 | 302.94 | 94.5 |
| prefix-3 | 6.56 / 2.23 | 0.64 / 65.59 | 2.27 / 28.69 | 298.7 | 131.5 |

Inline-2 passed all six costs. Inline-1 missed direct median and
both longer-scope p99s. Inline-3 missed both longer-scope p99s.
Stock passed once and the prefix control never passed all six.
All nine boots met the drain bound. The inline post medians were
lower than all three prefix medians. The experiment does not isolate
the effect of translation, register allocation or host scheduling.
Keep stock and the original 30-boot gate.

## What can direct publication alone change?

The [replay](../../../../xtask/src/qualification/trace_cursor.rs)
reconstructs positions from the exact ordered serial records for
each boot, assuming the fresh ring starts at zero. The readiness
line advances 25 bytes. Each peer and batch advance another 94.
There are 49 one-byte and 50 three-byte prefixes. Direct record
44 wraps, as does the batch of generation 87. Positions are
inferred from these bytes, not sampled from the live cursor.

For each contiguous direct record give tracing the full elapsed
interval after IPC for free, even validation and any delay there.
Keep generation 44, all IPC, all plain intervals and all batches
unchanged. Add direct to batch by generation before reranking.
This gives an optimistic limit at fixed measurements. The real
verdict still uses every original tick. Changing real execution
may also change scheduling and other intervals.

The [replay](replay.gz) reports WRITER_BOUND for all nine boots.
One-byte and three-byte conditional post medians (ticks) were
91/93.5, 91/93.5 and 93/95.5 on the three inline boots. Prefix
length coincides with arm order in this experiment, so those two
effects cannot be separated. All three direct comparisons pass
under the optimistic model. Combined p99 still increases 64.84%
and 66.18% on inline-1 and inline-3. Both had seven traced batches
over the respective strict p99 ceiling where at most one is allowed.
Further savings confined to direct publication cannot resolve those
batch misses at the recorded timings. Prioritize the batch tail.

## Compiler check

The initial [requester-only build](pre.log.gz) ran in the prepared
lab before the series with Clang and LLD from /usr/local/bin. Its
[linked code](pre.asm.gz) removed the calls in the two relevant
branches, but its [ELF hash](pre.sha256) differed from the timed
build. The Linux top-level Make recipe prepends /usr/bin when
building the root task. After the series the same requester-only
build with that PATH [reproduced](matched.log.gz) the [exact
hash](matched.sha256) in [the timed capture](paired/inline-1.elf).
Only the timed build contributes observations. Reversing the
patch and rebuilding the requester restored the original stock
ELF. Both stock PD hashes and the image matched the last boot.

To repeat this check in an already provisioned lab after the live
run, with no other builds active, set lab and out as below. In the
lab apply the archived trial patch, invoke the following subtarget
and compare the first line of the receipt. Reverse the patch before
rebuilding the stock requester with the same subtarget.

```sh
cd "$lab"
b="$PWD/_build/qemu_virt_aarch64"
PATH="/usr/bin:$PATH" make -C kernel/agentos-root-task BUILD_DIR="$b" \
    AGENTOS_BOARD=qemu_virt_aarch64 AGENTOS_ARCH=aarch64 CHILD_SPAWN_TEST=4 \
    "$b/child_spawn_parent.elf"
head -1 "$out/paired/inline-1.elf" | sha256sum -c -
```

## Validation

All nine timing boots, [pressure RX](paired/rx.log.gz) and [stock
restoration](paired/restored.log.gz) completed. The [cost screen](screen.gz)
correctly exited 2 for one of three. Four altered archives failed
on [launch order](order-change.gz), [collector hash](changed-collector.gz),
[prior prefix timing reuse](old-control.gz) and [an image substitution](swapped.gz).
The [earlier readers](regress.gz) passed for cursor, prefix, joined
and group. [Host tests](host.gz) passed with 706 focused tests and
190 ignored. This is an isolated experiment. No production image
change, OS release gate or physical measurement is claimed.
## Reproduction

Use the [private lab instructions](../trace-asymmetric/#reproduction)
with a clean dedicated checkout at [base](base), the pinned SDK
and the reporting checkout for the new Make recipes. Keep the lab
lock exclusive. The live target refuses an existing output path,
reverses each patch on exit and checks the working tree after each
boot. Inspect the lab before reuse after an abrupt termination.
Per-launch timeouts are 580 s outside and 300 s inside the harness.

```sh
unset SCHED_WORK INLINE_SCREEN
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
for cc in /usr/bin/clang gcc /usr/local/bin/clang; do
    make GUEST_OS=none test-trace-prefix test-trace-inline CC="$cc" \
        PEER_CHECK_FLAGS="-fsanitize=address,undefined -fno-sanitize-recover=all"
done
make GUEST_OS=none qualification-trace-inline-replay
make GUEST_OS=none qualification-trace-cursor-replay qualification-trace-prefix-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
out="$(mktemp -d)/live"
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-inline-live \
    TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-inline-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-inline-screen  # archived costs fail
```
