# Suspending completed children during serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Replay](replay.gz) · [Reader](../../../../xtask/src/qualification/trace_rx_space.rs)

## Decision

Keep the [stock parent](../../../../tests/child-spawn/parent_pd.c).
A completed child can run its WFE loop while the higher-priority
requester blocks. Both experiments suspended completed children,
but neither boot met all cost limits. These single observations on
a shared host cannot establish a causal effect or qualify a release.

The first patch polls the existing notification after pool exhaustion.
On the expected badge the parent suspends the child before probing
STATUS. The second patch also polls after both direct calls if needed.
The one-second drain clock continues across that check. Without a badge
the usual bounded wait follows the probes. Both patches keep the pool
allocated and defer mapping withdrawal and validation until after the
probes. The final generation-zero fault oracle is unchanged. Counters
are parent reports, with no independent scheduler observation.

## Measurements

One Arm virt Cortex-A57 TCG vCPU running seL4 MCS. Each boot measured
100 pairs of direct STATUS calls and 100 pairs of 64-call batches.
Costs show median throughput loss / p99 latency growth in percent.
Limits are strictly below 5 / 10. The two counts show suspensions
before the direct calls and before the batches, respectively.

| Boot | Counts | Direct | Batch | Combined | Max drain (ms) |
| --- | --- | --- | --- | --- | ---: |
| [One poll](poll1.gz) | 12 / — | 15.58 / 6.81 | 47.13 / 23.35 | 47.08 / 23.36 | 454.24 |
| [Two polls](two1.gz) | 20 / 13 | −2.70 / 1514.14 | 46.70 / 47.74 | 46.60 / 47.83 | 403.92 |
| [Two polls with RX and stall](silent.gz) | 82 / 2 | 3.76 / 858.51 | 38.25 / −16.54 | 20.32 / −15.07 | 446.06 |
| [Restored control](stock.gz) | — | 3.22 / 812.16 | −2.28 / 22.18 | −2.32 / 22.21 | 303.28 |

The RX test adds live input and a silent generation 50. The parent
reclaimed it in 125,529,730 ticks at 62.5 MHz (2.0085 seconds).
Compare this separate workload only for recovery. The restored image
matches the [30-boot campaign](../trace-bounded/). The ordinary reader
rejects the three diagnostic image hashes and the poll marker separately.
The [host suite](host.gz) passed with 657 xtask tests and 136 ignored.
[Earlier replays](prior.gz) passed, including the expected cost failure.

## Reproduce

Use a clean checkout of the base, the two archived patches and the
[bounded campaign SDK](../trace-bounded/). Run sequentially. Counts
and timings vary. The offline target on this revision pins these four
captures and checks authority, pressure, costs, image identity and
timeout evidence. It requires no board.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
d=docs/qualification/dec29/trace-park-poll
for p in poll two; do
    gzip -dc "$d/$p.patch.gz" | git apply -
    timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    if test "$p" = two; then
        timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-serial-rx-timeout QEMU_TEST_TIMEOUT=300
    fi
    gzip -dc "$d/$p.patch.gz" | git apply -R -
done
timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

```sh
make GUEST_OS=none qualification-trace-park-poll-replay qualification-serial-child-replay qualification-trace-bounded-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
