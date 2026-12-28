# Short direct events with a shared STATUS call

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and base](versions.txt) ·
[Order and status](order.txt) · [Replay](replay.gz)

**Retain stock.** All six paired Arm QEMU boots passed functional
checks. Neither arm met all six cost limits on any boot. The experimental
patch stays outside the build. The 30-boot campaign remains open.

## Experiment

The [shared call](../../dec27/trace-call/) previously passed the
cost screen on two of three boots. [Short events](../../dec26/trace-short-direct/)
passed direct throughput on three. The [combined trial](pilot.patch.gz)
retains the eight-word exchange in one non-inlined function for direct
and batch requests. The collector expands a five-byte direct event
from the configured test producer to the original 19-byte serial line.
All 64 batch decisions, the single wake, overflow and recovery, budgets
and timing boundaries stay unchanged. Expansion can increase output
from a full ring. Both [GCC](gcc.gz) and [Clang](clang.gz) checked
all offsets, identity, splits and bounds with undefined behavior
sanitization. [Object sizes and image identities](sizes.txt) show
run_generation shrank by 668 bytes and timed_status added 364.

Each [paired boot](paired/) has 100 generations at 62.5 MHz on one
Cortex-A57 TCG vCPU. Cells show median rate loss / p99 increase in
percent relative to the same boot's plain arm. Limits are strictly
below 5 / 10 respectively. Negative means faster.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 23.13 / 1.50 | 25.62 / 18.12 | 5.74 / 18.10 |
| smallcall-1 | 21.48 / −0.78 | 2.17 / 10.46 | 2.60 / 10.46 |
| smallcall-2 | 0.48 / −0.53 | 47.08 / 21.49 | 45.84 / 21.54 |
| stock-2 | 0.98 / −3.53 | 32.45 / 47.69 | 32.30 / 44.97 |
| stock-3 | −17.80 / 1.09 | 3.86 / 19.95 | 3.75 / 19.81 |
| smallcall-3 | 16.22 / −9.59 | 32.01 / 20.32 | 31.86 / 20.39 |

The longest interval through drain was 31,098,713 ticks (497.58 ms).
On smallcall-1 and smallcall-3 even the interval through IPC return
alone exceeded the direct rate loss limit. A faster subsequent append
alone cannot recover those observations. All controls also missed
batch p99. These timers include descheduling, so this pilot cannot
attribute the variance to specific instructions or predict hardware
performance. The separate [receive boot](paired/rx.log.gz) checked
41,608 bytes, 1,300 rejections and four TX checkpoints.

## Replay correction

A receive-pressure and paired verdict both report 100 ordered batches.
Swapping the former into a paired log [passed on the parent](before.gz).
The reader now compares the complete launcher list, including the
fixed pressure marker and the gift withdrawal fault. The [same
substitution](after.gz) fails. The new replay target tests both
directions of substitution.

The [first regression run](first-tests.gz) exposed four failures.
Two historical launcher layouts put the fault just before the ledger.
Also, older and deliberately incomplete serial evidence must remain
measurable while missing pressure or authority receives no credit.
The reader recognizes both historical layouts and retains separate
checks on the serial stream. This is a consistency check on trusted
host records. It cannot authenticate a rewritten transcript.

## Reproduce

Use the [four-board lab](../../runbook.md) and the recorded base
in a clean checkout. Set PROOF to this directory's absolute path.
Follow order.txt, applying the patch before smallcall-1 and smallcall-3
and reversing it before stock-2 and after rx. Keep the build path
unchanged. For rx substitute test-serial-rx-pressure. Preserve both
streams, Make exit status and the disk image digest on every invocation.

    gzip -dc "$PROOF/pilot.patch.gz" | git apply
    for cc in gcc clang
    do
        make test-log-ring-host GUEST_OS=none BUILD_TMP_DIR="$(mktemp -d)" CC="$cc -DAGENTOS_TRACE_PAIRED -fsanitize=undefined -fno-sanitize-recover=all"
    done
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$PROOF/pilot.patch.gz" | git apply -R

After reverting the patch, [paired](test-trace-paired.gz) and
[RX](test-serial-rx-pressure.gz) stock boots passed with the shared
launcher constants. These functional checks overlapped host testing
and are excluded from the pilot. [Rust](tests.gz) passed 682 tests
with 70 ignored. [Host](host.gz), [policy](policy.gz), formatting and
[16 earlier replay targets](regress.gz) passed. Run in Bash with the
pinned SDL operator configured.

    make GUEST_OS=none qualification-trace-short-call-replay
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo fmt -p xtask -- --check
    make GUEST_OS=none policy-check
    taskset -c 20-27 make GUEST_OS=none qualification-trace-{mr-call,compact,call,outline,window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend,release}-replay
