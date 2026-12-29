# Paired tracing with the bounded child wait

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Guest code](../../../../tests/child-spawn/parent_pd.c) ·
[Campaign](campaign.gz) · [Events](events.gz) · [Result](series/result.json)

## Cost gate failed

One Cortex-A57 TCG vCPU on QEMU Arm virt ran the seL4 MCS release
kernel with [bounded completion](../serial-child/). A separate
[smoke boot](paired.gz) met all cost limits. The subsequent 30 boots
used the same loader and image. All 30 passed the protocol,
[scheduling](series/images.json), [authority and pressure](series/authority.json)
and [launcher summary](series/summaries.json) checks. Each boot
measured 100 generations with interleaved order, a direct STATUS
call and 64 batch calls including four slot denials in each arm.
One wake covers both traced records. The maximum interval from direct
start through drain was 34,469,124 ticks at 62.5 MHz, or 551.51 ms,
in boot 27. The limit is one second.

| Interval | Passed both | Rate misses | p99 misses | Median rate loss | Median p99 growth |
| --- | ---: | ---: | ---: | ---: | ---: |
| Direct | 17 | 4 | 10 | 2.17% | 0.22% |
| Batch | 12 | 10 | 11 | 1.81% | 2.57% |
| Combined | 11 | 10 | 13 | 2.06% | 2.58% |

The last two columns summarize the 30 per-boot percentages.
Misses can overlap. The gate requires rate loss below 5% and p99
growth below 10% for each interval on every boot. Only boots
3, 6, 8, 11, 27, 28 and 29 met all six limits. See
[per-boot measurements](series/timings.json) and [misses](series/costs.json).

Holding observed IPC and batch timings fixed, the [post-return
calculation](../../../../xtask/src/qualification/trace_post.rs)
found that even eliminating all time after traced direct IPC
could not recover 12 of 13 direct misses. The [remaining case](series/post-return.json)
was boot 7, which also failed batch. Optimizing the direct writer alone
would recover zero additional complete boots under those assumptions.
Changing code can change scheduling. The host was shared with builds
and other QEMU labs. These data cannot isolate the impact of the
child wait or predict physical performance.

## Evidence and regression

An altered copy of the [older call series](../../dec28/trace-call-series/)
changed the first serial endowment total from 2 to 3. The [old command](old.gz)
reported the cost failure despite [detecting invalid authority](old-authority.json).
The [updated command](after.gz) reports invalid authority first with an
identical authority report. Both exited unsuccessfully. The reader
still writes all timings before returning. There is no target code change.

The [replay](replay.gz) matched the three archived campaigns, including
their cost failures. It also rejected the changed count on a disposable
copy of the new series. [Host tests](host.gz) passed including 657 xtask
tests and 135 ignored. A green replay requires reproducing the failure.

## Reproduction

Use a Git checkout. For fresh boots use the base above and the same
Microkit SDK as the [serial test](../serial-child/). Retain the printed
evidence directory. For offline replay use this revision.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_REPLAY AOS_TRACE_ICOUNT AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH AOS_TRACE_PAIRED
timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 10 4800 taskset -c 8,10,12,14 make qualification-trace-paired
```

```sh
make GUEST_OS=none qualification-trace-bounded-replay qualification-trace-call-series-replay qualification-trace-span-call-series-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
