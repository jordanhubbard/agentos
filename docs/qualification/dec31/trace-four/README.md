# Four STATUS calls per loop iteration

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [UTC launches](order) · [Lab revision](base) ·
[Reporting parent](reader) · [Toolchain and host](versions)

## Change and limits

The [retry analysis](../trace-retry-ranks/) left all nine instrumented
boots outside a longer-scope limit even after subtracting measured retry
intervals from both arms. Test whether reducing loop control work between
the remaining calls helps the actual workload. The [private patch](trial.patch.gz)
adds just one loop directive to the [inline writer](../trace-inline/)
and keeps its grouped collector. The separate [unswitch trial](../../dec28/trace-unswitch/)
specialized the arms. Here both arms execute the same four call sites.
Unrolling can also change code placement, register allocation and QEMU
translation. Elapsed guest ticks do not isolate those effects.

In the [linked Arm requester](requester.asm.gz), the plain path tests
the base index against 60 at 0x4026a0. The traced path compares at
0x402ca0. Both increment by four at 0x4026a8. For each of 16 iterations
the four synchronous calls remain separate and the traced path writes
one validated outcome per call to the private batch line.

| Index within group | SVC | Decision store |
|---:|---:|---:|
| 0 | 0x402700 | 0x402824 |
| 1 | 0x402880 | 0x4029a8 |
| 2 | 0x402a04 | 0x402b2c |
| 3 | 0x402b88 | 0x402ca4 |

The [reader tests](../../../../xtask/src/qualification/trace_release.rs)
swap one denied decision with a neighboring success in each challenge,
preserving all counts and record lengths. Generations 85 through 100
cover all 64 positions once. Both production batch and paired readers
must reject every altered transcript.

## Results

**Keep stock.** All [eleven launches](paired/) completed, including
candidate serial RX pressure and stock restoration. The [protocol
replay](replay.gz) passed. The [cost screen](screen.gz) rejected all
three candidates. Neither control passed all six costs in any boot.
Each boot retains 100 alternating generations, 2 ms per 50 ms and 56
extra refills per role. The guest counter runs at 62.5 MHz. Each cell
shows median rate loss / p99 latency increase in percent. Both must be
strictly below 5 / 10. See [all nine comparisons](costs.jsonl).

| Trial | Direct | Batch | Combined |
|---|---:|---:|---:|
| four-1 | 3.53 / 1785.23 | 1.08 / 30.19 | 1.36 / 30.17 |
| four-2 | 1.66 / 6333.57 | 25.32 / 278.62 | 23.64 / 277.84 |
| four-3 | −1.92 / −88.34 | 5.48 / 36.28 | 5.01 / 66.43 |

Direct plain p99 varied from 37,055 to 2,405,233 ticks. In four-1
generations 1 and 6 exceeded the ceiling by IPC return. In four-2
generations 42, 46, 58 and 95 did so. Removing every measured direct
tick after return would still leave both failures. The combined p99
ceiling was crossed in 6, 7 and 6 generations respectively. In 6, 5
and 6 of these generations the batch alone exceeded that combined
ceiling. This uses the observed timings with each plain arm fixed.
It provides no causal attribution to the loop directive and earns
no 30-boot credit. Further work should address the scheduling of the
synchronous calls and preserve all 64 replies.

The [source check](source.gz) applied both patches in temporary trees,
compared both collectors and required the loop directive to be the only
requester difference. Clang ASan and UBSan exercised all 685440 writer
cases. The grouped collector ELF matched in every experimental launch.
The reader reserves the private image identities outside stock acceptance.
Four altered copies failed replay with Make exit 2. They reused the
[prior inline control](recycled.gz), moved the last denial of
[generation 100](shift.gz), changed the [collector hash](collector.gz)
or substituted the [inline transcript](substituted.gz).
[Prior replays](final-regress.gz) passed for inline, prefix, group and
retry ranks. [Host tests](host.gz) passed with 711 focused tests, 192
ignored. Host work on separate affinities overlapped parts of this
shared-host run. No target source was promoted. No OS gate or physical
test was run.

## Reproduce

Follow the [private lab setup](../trace-asymmetric/#reproduction) with
a clean isolated checkout at the lab revision. Run Make from the
reporting checkout. Use exclusive lab access and a fresh output path.
The live recipe holds a lock and reverses each private patch. Check
the lab before reuse after an interruption. Keep the release MCS SDK,
Arm virt with one TCG vCPU and the recorded host affinity.

```sh
unset SCHED_WORK FOUR_SCREEN
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
make GUEST_OS=none test-trace-four CC=clang PEER_CHECK_FLAGS="-fsanitize=address,undefined -fno-sanitize-recover=all"
make GUEST_OS=none qualification-trace-four-replay
out="$(mktemp -d)/live"
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-four-live \
    TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-four-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-four-screen SCHED_WORK="$out"
```

The screen returns nonzero on any candidate miss. Run regressions separately.

```sh
make GUEST_OS=none qualification-trace-inline-replay qualification-trace-prefix-replay \
    qualification-trace-group-replay qualification-trace-retry-ranks-replay
taskset -c 16-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
