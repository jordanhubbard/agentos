# Timing STATUS calls inside paired batches

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Order](order.txt) · [Guest logs](paired/) · [Recomputed values](measurements.jsonl)

## Measurement boundary

The [earlier diagnostic](../trace-wake-bounds/) separated append,
Signal through resumption, and waiting for consumption. The v3
[requester](../../../../tests/child-spawn/parent_pd.c) additionally
brackets each batch STATUS wrapper with the 62.5 MHz guest counter.
Each arm contains 60 allowed and four denied calls in four groups of
16. The wrapper includes request encoding, seL4 IPC, reply envelope
validation and decoding. The remainder through decision 64 includes
caller checks, loop work, any decision stores and instrumentation. All
intervals can include descheduling. These figures cannot identify the
CPU time used by either party.

Each generation stores both outcomes for both arms in the requester's
private memory. The [contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
adds two call-slices rows after signal-slices, emitted after all 100
generations. Each class reports sum, maximum and count at least
1,562,500 ticks. The [reader](../../../../xtask/src/trace_slices.rs)
checks order, canonical encoding, positive duration bounds, threshold
counts and consistency with the four group times. It counts long
remainders per batch, separately from long calls. The original paired
qualification excludes these records. Existing v1 and v2 evidence
continues to use historical readers.

## Results

One QEMU Arm virt Cortex-A57 TCG vCPU, active requester, serial service
and collector, each with 2 ms per 50 ms. The host was shared. Host
test compilation overlapped parts of this run. All three diagnostic
images had identical SHA-256. The last launch used the ordinary paired
image. Each completed all 100 generations with the ordered decisions,
authority, recovery and one-second deadline checks intact. The longest
direct-through-drain interval was 35,163,514 ticks or 562.62 ms.

Values are median rate loss / p99 increase in percent against the
same boot's plain arm. Negative values favor tracing. The limits are
strictly below 5 / 10 for each scope.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| Diagnostic 1 | 0.20 / −5.76 | −76.76 / 1.55 | −71.22 / 1.88 |
| Diagnostic 2 | 21.68 / 5.21 | −2.59 / 22.89 | −2.81 / 22.36 |
| Diagnostic 3 | 2.70 / −9.12 | −0.70 / −0.21 | 0.70 / −0.45 |
| Ordinary paired | 2.17 / 1429.74 | −5.47 / 7.79 | −1.70 / 7.64 |

The ordinary traced direct p99 was 2,883,720 ticks against 188,511.
Generation 54 had already reached 2,883,621 ticks at STATUS return.
The first diagnostic's unusually large negative batch rate loss reflects
a median of 3,381,765.5 ticks traced versus 5,977,641.5 plain. Keep the
original verdict. The extra 128 clock reads per batch make the diagnostic
unsuitable for the 30-boot qualification.

| Intervals at least 25 ms | Plain | Traced |
| --- | ---: | ---: |
| Allowed calls out of 18,000 | 410 | 384 |
| Denied calls out of 1,200 | 31 | 32 |
| Remainders out of 300 batches | 13 | 19 |
| Append / Signal / wait out of 300 each | n/a | 0 / 14 / 30 |

The [replay](../../../../xtask/src/qualification/trace_release.rs)
subtracts measured phases within a generation and recomputes ranks.
On diagnostic 2, excluding just the Signal interval reduced batch p99
increase to 0.53%. Removing the whole post-decision tail still left
combined p99 up 19.83%. The two largest remaining traced sums were

| Generation | Direct | Allowed | Denied | Other through decision 64 | Combined |
| --- | ---: | ---: | ---: | ---: | ---: |
| 40 | 1,584 | 12,763,565 | 284,360 | 2,756,037 | 15,805,546 |
| 30 | 2,981,766 | 12,145,328 | 45,950 | 35,360 | 15,208,404 |

Removing even the remainder, retaining just direct time and the
64 traced wrappers, put combined p99 up 2.82%. This optimistic bound
keeps all plain samples fixed. A live change could alter scheduling
across the entire run. The results warrant investigating preemption
between calls alongside the direct STATUS wait. They establish no
aggregate improvement or physical performance.

## Reproduction

Use the [lab setup](../../runbook.md). Preserve the exit code and
image hash immediately after each launch.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
work=$(mktemp -d)
mkdir "$work/paired"
for tag in slices-1 slices-2 slices-3 stock
do
    target=test-trace-slices
    if test "$tag" = stock; then target=test-trace-paired; fi
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$work/$tag.log" 2>&1 || rc=$?
    echo "$rc" > "$work/paired/$tag.rc"
    gzip -nc "$work/$tag.log" > "$work/paired/$tag.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img > "$work/paired/$tag.sha256"
    test "$rc" = 0
done
make GUEST_OS=none qualification-trace-call-spans-replay SCHED_WORK="$work"
make -j1 GUEST_OS=none qualification-trace-call-spans-replay qualification-trace-wake-bounds-replay qualification-trace-call-series-replay qualification-trace-twin-replay
cargo test --locked --offline -p xtask --lib trace_slices
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 16-25 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 16-25 cargo test --locked --offline -p xtask
```

The [first replay](first-replay.gz) preceded adding all eight tail
combinations to the [final replay](replay.gz). The stricter group
checks were added during capture and applied to all three logs on
replay. The old shared-call campaign retains its cost failure.
In separate copies of diagnostic 2, generation 30, traced arm, replay
rejected a [missing row](missing.gz), a [zero allowed maximum](peak.gz)
and a [one-tick reduction](mismatch.gz) in the allowed sum without
updating the launcher summary. The corresponding nonzero exits are
expected. This is a diagnostic change only. No general OS gate or new
30-boot campaign is claimed.

[Host checks](host.gz) passed, including 692 Rust tests with 89 ignored.
The [focused tests](tests.gz) cover arithmetic limits and malformed inputs.
