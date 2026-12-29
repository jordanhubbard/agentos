# Recover a retained scheduling context from a silent child

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pre-run criteria](criteria.txt) · [Base and tools](versions)

The [retained context profile](../trace-context-reuse/) preserved a
single CPU reservation over 100 cooperating child lifetimes. A child
that never signalled could leave the parent waiting forever. These
two Arm virt profiles now poll the existing badged notification and
yield to other runnable work. No new capability or timer interrupt
is required. The two-second guest deadline starts **after** the
generation's serial probes. It bounds the wait when the parent is
scheduled. It does not bound a blocking service call or promise an
exact wall-clock time to reclamation.

In the fault profile only, child 50 writes an invalid response magic
in a tight loop instead of signalling. The parent suspends it on
expiry, withdraws its mapping and frame capability and checks the
poison as a fault witness. It skips ordinary result acceptance.
After unbinding the child it checks that a second unbind fails,
revokes the pool, checks capability absence, and continues on the
same scheduling context. The deadline measurement includes the
teardown checks. An unexpected child timeout fails the profile
after reclamation. Generation zero is the existing separate
withheld-frame experiment and keeps its original blocking wait.

The host checks one canonical timeout row, a nonzero charge at 50,
enough guest time for both the probes and the wait, and the original
cumulative budget at all 100 checkpoints. A correct numerical result
cannot substitute for the missing notification. Both images are
excluded from ordinary cost qualification. This exercises a trusted
test parent and a deliberately uncooperative child on seL4 under
QEMU. Other launch paths, physical hardware and hostile parents
remain outside this result.

## Reproduction

Use the SDK and tools in [versions](versions), with MICROKIT_SDK and
SEL4_SDK pointing to that SDK. Each live run builds its own image.
Run sequentially so the two builds do not share writable output.

```sh
unset AOS_TRACE_BATCH AOS_SCHED_PROBE SCHED_WORK
timeout -k 15 500 taskset -c 8,10,12,14 make -j4 test-child-budget-timeout QEMU_TEST_TIMEOUT=300
timeout -k 15 500 taskset -c 8,10,12,14 make -j4 test-child-budget-reuse QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-child-timeout-replay
make -k GUEST_OS=none qualification-trace-context-reuse-replay qualification-trace-credit-replay qualification-trace-child-budget-replay
make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [host suite](host.gz) passed, including 642 Rust library tests
with 92 ignored. [Prior replays](prior.gz) passed. In three separate
scratch copies of the fault log, remove the timeout row, substitute
124999999 for its ticks or set generation 50's charge to zero.
Run the new replay with SCHED_WORK set to each copy's parent of
paired/. [All three failed](negative.gz). Unit tests also cover a
duplicated event, wrong generation, excessive time and impossible
elapsed time.

## Measurements

[Both live captures](paired/) passed. [Replay](replay.gz) checked
the loader, image hash, ordinary profile exclusion, ordered decisions,
pressure, distinct samples and the accounting summaries.

| Boot | Guest seconds | Charged µs | Maximum excess over earned µs | Generation 50 charge µs |
|---|---:|---:|---:|---:|
| Silent child | 105.916 | 595471 | 8175 | 10047 |
| Cooperating control | 95.057 | 534014 | 9852 | 4351 |

Both maxima are below the single initial allowance of 10000 µs.
The stalled generation spans multiple refill opportunities. Its
125201558 ticks from start of wait through teardown equal 2.003225 s.
All 50 later generations passed. No sliding-window guarantee follows.

The direct p99 cost target still fails. In the silent and control
profiles respectively the plain / traced p99 ticks were 29180 /
2962972 and 46109 / 2940914. Traced IPC alone measured 2962867
and 2940423 ticks at p99. Both already exceed the corresponding
plain complete-call limit by IPC return. The observed tail cannot
be eliminated by removing only the subsequent append time with
these timings fixed. Separate phase percentiles do not identify the
same request. These are two diagnostic runs under varying host load.
Keep ordinary tracing and the 30-boot promotion rule unchanged.

The [full local gate](gate.gz) passed all 47 QEMU checks including
two-guest VNET routing and durable reconciliation. Command was
`timeout -k 30 2200 taskset -c 16-27 make -k gate`. This run covers
the retained-context change before the separate native tile change.
