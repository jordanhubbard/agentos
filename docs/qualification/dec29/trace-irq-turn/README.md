# Requester admission with the serial context bound to its IRQ

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Replay](replay.gz) · [Reader](../../../../xtask/src/qualification/trace_turn.rs)

## Decision

Keep the active driver and stock admission path. The existing
schedule checker rejected all six diagnostic boots. Each launcher
reported conflicting refill evidence and Make returned 2. The extra
binding changes which scheduling context can pay for service.
The stock checker must continue to reject these images. No new
system guarantee or 30-boot qualification follows.

The [direct patch](direct.patch.gz) binds the existing serial scheduling
context to its sole IRQ notification. The [yield patch](yield.patch.gz)
adds one requester Yield after pool exhaustion, before either arm.
Both keep full STATUS frames, priorities 150/225/235, three 2 ms
reservations per 50 ms, 56 extra refills each and the bounded child
wait. See the [earlier binding](../../dec24/trace-donate/) and
[turn clock](../../dec28/trace-admission/). Root reports binding
success. These timestamps cannot identify the context charged during
individual dispatches or establish safety under hostile caller exhaustion.

## Diagnostic results

One Arm virt Cortex-A57 TCG vCPU used the seL4 release kernel on
a shared host. Some host compilation overlapped. Each row covers
100 generations. Cells show median rate loss / p99 growth in percent
from the guest's 62.5 MHz counter. Limits are strictly below 5 / 10.
The last columns sum admission alone and full lifetimes including
setup, admission, probe, completion wait and teardown in guest seconds.

| Boot in launch order | Direct | Batch | Combined | Admission | Lifetime |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Direct 1](direct1.gz) | −1.96 / −75.82 | 1.57 / 1.48 | 1.50 / 2.62 | 0.000061 | 16.374 |
| [Yield 1](yield1.gz) | 12.78 / −7.36 | 0.99 / 1.74 | 1.09 / 1.71 | 0.881 | 22.789 |
| [Yield 2](yield2.gz) | 12.81 / 1.22 | 0.89 / 1.74 | 0.89 / 2.17 | 0.991 | 17.709 |
| [Direct 2](direct2.gz) | −2.20 / −0.21 | 0.89 / 51.70 | 0.95 / 51.44 | 0.000057 | 16.436 |
| [Direct 3](direct3.gz) | 2.46 / 15.21 | 1.16 / −1.09 | 2.68 / −1.13 | 0.000076 | 24.104 |
| [Yield 3](yield3.gz) | −1.09 / −2.97 | 1.45 / −21.12 | 1.39 / −3.67 | 2.435 | 22.480 |

Only direct 1 and yield 3 met all six numerical limits. Yield 3
also had the longest admission plus probe at generation 100, when
the parent exercises the stalled collector. Admission took 285,535
ticks and the probe 78,476,284 ticks, totaling 1.260 s. The narrower
one-second deadline runs from traced direct start through drain.
Its maximum across all six was 21,939,866 ticks (351.04 ms).

Replay requires the precise launcher refusal, pinned loader and image,
one IRQ binding receipt immediately before the unchanged refill and
priority pair, plus authority, pressure, idle slot, STATUS and trace
loss and recovery checks. It recomputes all costs from guest rows
and compares the direct summary, the only timing summary emitted
before refusal. It rejects altered mode, binding, endowment, verdict
and turn records. The ordinary acceptance path is unchanged.

## Reproduction

Use a clean checkout at the recorded base with both patches and the
[stock SDK](../trace-bounded/). Run one patch at a time. Preserve logs
and check the precise failure before continuing. Times vary.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY SCHED_WORK
d=docs/qualification/dec29/trace-irq-turn
for n in direct1 yield1 yield2 direct2 direct3 yield3; do
    patch="$d/${n%?}.patch.gz"
    gzip -dc "$patch" | git apply -
    rc=0
    timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$n.log" 2>&1 || rc=$?
    gzip -dc "$patch" | git apply -R -
    test "$rc" = 2
    grep -Fx 'Error: test failed for board qemu_virt_aarch64: missing, conflicting or misplaced pressure refill evidence' "$n.log"
done
make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

On the updated revision run the following offline checks.

```sh
make GUEST_OS=none qualification-trace-irq-turn-replay qualification-trace-turn-replay qualification-trace-park-poll-replay qualification-trace-bounded-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [stock boot](stock.gz) restored the image hash recorded by the
[30-boot campaign](../trace-bounded/). Its protocol passed and
its costs were 3.21 / −93.08, 0.46 / −23.15 and 0.44 / −23.30.
The [host suite](host.gz) passed including 657 xtask tests and 137
ignored. All four replay targets passed. An early invocation before
all six files existed refused the incomplete archive.
