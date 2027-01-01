# Common serial STATUS call under trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Build and host](versions.txt) · [Order](order.txt)

**Keep the stock requester.** Two of three candidates passed the cost
screen. The third missed both batch and combined throughput. The
30-boot campaign remains open. All 600 paired generations met the
one-second deadline. The longest drain took 28,243,252 ticks at
62.5 MHz (452 ms). The separate [RX boot](paired/rx.log.gz) verified
41,608 bytes, 1,300 rejections and four transmit checkpoints.

## Experiment

The [private patch](call.patch.gz) moves the full STATUS exchange into
one non-inlined function shared by both measured loops. The direct
counter still samples after the exchange and before caller-side checks.
All eight words, logical decisions, authority, loss, collector recovery,
one shared notification and MCS reservations remain unchanged. The
[requester object](sizes) shows run_generation shrinking from 13,716
to 13,316 bytes with a new 364-byte timed_status function.

[Replay](final.log.gz) reports median rate loss / p99 latency increase
in percent. Both must be strictly below 5 / 10 in each column. Negative
values indicate improvements. Passing replay establishes consistency
independently of the cost verdict.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | -21.49 / 329.49 | 39.94 / 48.26 | 45.30 / 48.03 |
| call-1 | 0.55 / -34.38 | -0.25 / -0.76 | -0.54 / -0.55 |
| call-2 | 3.16 / -27.16 | -1.15 / 2.89 | -0.34 / -7.21 |
| stock-2 | 2.41 / -2.12 | 3.02 / -1.06 | 2.93 / -1.25 |
| stock-3 | 16.63 / -1.79 | 3.67 / 22.25 | 3.78 / 0.77 |
| call-3 | -18.76 / -97.20 | 33.94 / 1.55 | 33.79 / 1.91 |

The call-3 batch median rose from 6,168,941 to 9,339,013 ticks. The
difference of 50.72 ms is close to one reservation period. These
counters include descheduling and cannot assign the difference to
one thread. Three of six ordered comparisons of untraced stock arms
passed every limit. Host compilation and reader tests overlapped some
launches. No physical timing or causal conclusion follows.

## Deadline evidence

The [producer](../../../../tests/child-spawn/parent_pd.c) leaves its
wait loop on tail acknowledgement or an expired poll. With expired
set to zero, it saw the acknowledged tail. The [collector](../../../../services/log-drain/log_drain.c)
issues both complete serial writes before advancing tail. For a timed
failure with that evidence, require both ordered lines before cutoff.
Without them the [reader](../../../../xtask/src/qualification/trace_series.rs)
cannot substantiate completed delivery. Keep the failure even if it
cannot be classified.

Removing the last batch from [generation 56](../live-source35/gate-first.log.gz)
[previously retained the diagnosis](before.log.gz). The [regression](after.log.gz)
now rejects missing or late delivery, conflicting overrun records and
noncanonical counters. [Generation 96](../live-source35/serial-repeat.log.gz)
expired during polling. Its diagnosis survives removing the last batch
because the record could still be in flight. Replacing call-1 with
the complete stock-1 receipt [failed the image check](changed.log.gz).

## Reproduce

Use the [lab setup](../../runbook.md) on the recorded parent with the
four-board Microkit 2.3.1 SDK. Set PROOF to this directory's absolute
path. Run one QEMU Arm virt Cortex-A57 TCG instance at a time. Apply the
patch before call-1 and call-3. Reverse before stock-2 and after rx.
For rx substitute test-serial-rx-pressure for test-trace-paired.

    gzip -dc "$PROOF/call.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-nm -S --size-sort _build/qemu_virt_aarch64/child_spawn_parent.o
    gzip -dc "$PROOF/call.patch.gz" | git apply -R

On the retained revision with REMOTEOS_SDL_BIN configured, run in Bash

    make GUEST_OS=none qualification-trace-call-replay
    cargo test --locked --offline -p xtask --lib completed_poll_requires_delivery
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check qualification-trace-{outline,window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend}-replay

[Rust](full.log.gz), [host](host.log.gz), formatting and
[policy and twelve historical replay suites](regression.log.gz) passed.
