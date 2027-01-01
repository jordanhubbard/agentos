# Fixed prefixes in the paired serial writer

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launches](order) · [Lab base](base) ·
[Reader parent](reader) · [Versions and affinity topology](versions)

## Change and controls

The [earlier combined build](../trace-joined/) changed the collector
ELF when the writer modified a shared header. Keep [the grouped
collector](../trace-group/) and apply the [new writer](peer_append.h)
only in the pressure requester. For a complete contiguous 19-byte
event, select a constant prefix of zero to three bytes, copy a
16-byte span to a word-aligned destination and copy the suffix.
Use the ordinary writer on wrap, short space or invalid cursors.
The release store still publishes the record before the next batch.
One signal covers both records. The [patch](trial.patch.gz) includes
both the grouped collector and the requester change.

Compare stock, group alone and group plus the new requester (prefix)
in three rotating rounds. Same Arm virt release seL4 MCS kernel under
one TCG vCPU. Each arm executes one direct STATUS and a batch of
64 STATUS calls with four denials, alternating order for 100 generations.
No changes to active schedules, refill depth, IRQs or capabilities.
The observed 62.5 MHz elapsed intervals include host and guest scheduling.

## Which path actually runs

The [host comparison](../../../../tests/platform/test_peer_append.c)
matches every byte, return value, both cursors and loss accounting
against the ordinary writer over 685440 combinations plus invalid inputs.
Both [GCC](gcc.gz) and [Clang](clang.gz) passed at -O2 with ASan and
UBSan. The [first model build](model-before.gz) used target stdio.h
ahead of host headers and failed on puts. The Make recipe now uses
-idirafter for the target contracts.

For a fresh zeroed ring the 25-byte readiness record places the first
event at offset 25. Each generation advances 94 bytes modulo 4080.
The host model checks all 100 pairs against their exact bytes. It finds
49 one-byte prefixes, 50 three-byte prefixes and one wrap. This is a
source-derived cursor model. The guest timing rows do not sample heads.

In the [linked requester](requester.asm.gz) the switch at 0x402334
selects two paired word stores at 0x402360 and 0x40236c for prefix zero.
Neither modeled straight-line case uses those stores. Prefix one calls
memcpy at 0x40243c and prefix three calls it at 0x4024a4. Aligning the
destination did not make the source aligned. A future change intended
to eliminate those calls should check both emitted branches before
investing in another timing series.

## Results

Each timing cell is median rate loss / p99 latency increase in percent.
Require strictly below 5 / 10 separately at all three scopes. Negative
values favor tracing. Post is median traced direct validation and
publication time after IPC, in ticks. Drain is the maximum elapsed
time from the traced direct start through collector progress in ms.

| Boot | Direct | Batch | Combined | Drain | Post |
| --- | ---: | ---: | ---: | ---: | ---: |
| prefix-1 | 6.2 / -96.56 | -4.16 / -1.12 | -4.26 / -1.2 | 252.83 | 123.5 |
| group-1 | 3.92 / 2904.62 | -1006.8 / 1.03 | -2.25 / 0.95 | 301.23 | 95.0 |
| stock-1 | 1.49 / -71.16 | 1.24 / -18.4 | 1 / -17.23 | 451.22 | 95.0 |
| group-2 | 2.26 / 569.66 | 0.6 / 33.95 | -0.01 / 33.96 | 400.01 | 100.5 |
| stock-2 | 0 / 11.31 | 16.25 / 64.02 | 16.8 / 29.55 | 303.9 | 100.0 |
| prefix-2 | -0.03 / 57.03 | 43.82 / 33.42 | 43.26 / 33.47 | 252.79 | 131.0 |
| stock-3 | 5.64 / -95.65 | 1.56 / -7.26 | 1.54 / -7.3 | 201.01 | 170.0 |
| prefix-3 | 7.29 / 25.06 | -3 / 35.39 | -0.85 / 36.87 | 349.22 | 119.0 |
| group-3 | 6.74 / 1992.85 | -6.25 / -23.61 | -4.15 / -23.55 | 301.09 | 95.5 |

No prefix trial met all six limits. The first missed direct median,
the second missed direct p99 and both costs for the other scopes,
and the third missed both direct limits and both longer-scope p99s.
All three traced post-return medians exceeded those of the group
controls. These independent launches cannot isolate a causal effect.
In group-1 the batch medians were 2914792.5 plain and 263353.5 traced.
The large negative rate loss is consistent with 1 minus their ratio.
Combined ranks sort the per-generation sums independently.

The grouped collector ELF matched across prefix and group. The shared
reader checks exact linked identities, private image exclusions, order,
schedule, authority, pressure, loss recovery and recorded timings. Keep
stock. This is a private screen outside the 30-boot qualification gate.

[Replay](replay.gz) passed all nine timing captures, the separate
[RX pressure boot](paired/rx.log.gz) and [stock restore](paired/restored.log.gz).
The [cost screen](screen.gz) exited 2 with zero of three for prefix,
zero of three for group and one of three for stock. Four private copies
rejected [wrong order](order-change.gz), [changed collector hash](changed-collector.gz),
[a reused group-3 from deep-group](old-control.gz) and [a group capture
substituted for prefix](swapped.gz). These consistency checks assume
trusted archive storage.

[Earlier readers](prior.gz) replayed pair-words, joined, group and
deep-group successfully after the final pins. [Host tests](host.gz)
passed with 704 focused tests, 189 ignored. This experiment changes
no production binary. No OS release gate or physical test was run.

## Reproduction

Run the checks from the reporting checkout with the pinned SDK.
The replay checks functional correctness, time and control identities.
The screen also requires the performance limits to pass.

```sh
unset SCHED_WORK PREFIX_SCREEN
for cc in gcc clang; do
    make GUEST_OS=none test-trace-prefix CC="$cc" \
        PEER_CHECK_FLAGS="-fsanitize=address,undefined -fno-sanitize-recover=all"
done
make GUEST_OS=none qualification-trace-prefix-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none qualification-trace-prefix-screen  # expected failure
```

For fresh captures follow the [private Arm lab setup](../trace-asymmetric/#reproduction).
Use a disposable clean lab at the exact base above and a new private
output path. The recorded run used a locked shell loop applying one
patch per variant with a reverse patch on exit, invoking the paired and RX
Make scenarios. The new live wrapper automates these steps. It was
syntax checked and tested against the wrong source revision separately.
Each launch has a 580 s outer timeout. Inspect the disposable lab after
an abrupt interruption before using it again.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
out="$(mktemp -d)/live"
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-prefix-live \
    TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-prefix-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-prefix-screen SCHED_WORK="$out"
```
