# Shared STATUS calls using register arguments

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions](versions.txt) ·
[Capture order](order.txt) · [Replay](replay.gz)

**Keep the stock requester.** All six paired Arm virt QEMU boots passed
the protocol. None met every performance limit. The three experimental
boots missed batch throughput, so no 30-boot campaign was started.

## Experiment

The [previous shared call](../../dec27/trace-call/) passed the cost
screen on two of three boots. The [trial patch](mr.patch.gz) uses
one non-inlined STATUS exchange for the direct and batch loops.
CallWithMRs passes four words in registers. The requester clears the
other four words in its IPC buffer on each call. It checks the full
reply and the idle slot, preserving the original decision, timing
boundaries, caller authority, scheduling and collector protocol.
The [object sizes](sizes) show run_generation shrank by 400 bytes
and [timed_status](timed_status.asm) added 372 bytes.

Each [paired capture](paired/) has 100 generations at 62.5 MHz on a
single Cortex-A57 TCG vCPU. Each generation has one direct call and
64 ordered batch decisions per mode. Metrics compare traced and plain
inside one boot. Each cell gives median rate loss / p99 latency increase,
in percent. Both must be strictly below 5 / 10. Negative means faster.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 7.39 / 2.75 | 32.55 / 19.59 | 32.34 / 19.55 |
| mr-1 | 31.09 / 1.97 | 45.57 / 24.36 | 45.88 / 24.31 |
| mr-2 | 15.53 / 12.83 | 49.50 / 18.37 | 49.49 / 19.11 |
| stock-2 | 11.08 / −3.71 | 2.42 / 20.44 | 3.03 / 20.39 |
| stock-3 | 6.32 / −3.53 | 30.88 / 1.23 | 30.85 / 20.41 |
| mr-3 | 2.19 / −11.06 | 32.58 / −0.99 | 32.50 / −0.86 |

The maximum through drain was 34,243,406 guest ticks (547.895 ms).
Both mr-1 and mr-2 already missed the direct rate limit at STATUS
return. In mr-2 generations 1 and 97 also crossed the direct p99
threshold before publication. Changes confined to the subsequent
ring append cannot recover those samples at fixed IPC durations.
The [separate RX test](paired/rx.log.gz) checked 41,608 bytes, 1,300
rejections and four TX checkpoints with overflow and recovery.
Guest elapsed time includes descheduling. The short series, variation
in controls and shared host load preclude a causal or hardware claim.

## Conflicting launch results

The old [reader](../../../../xtask/src/qualification/trace_series.rs)
looked for the launcher verdict only after the serial footer.
Prepending a failure to an existing passing capture [passed replay](before.gz).
The common parser for successes and deadline diagnostics now requires
exactly one verdict in the transcript and requires it after the serial
footer. The [same input](after.gz) fails before timing credit. This
checks consistency of trusted local receipts. It cannot authenticate
a replacement transcript.

## Reproduce

Use the [lab setup](../../runbook.md), four-board SDK and versions above.
Set PROOF to the absolute path of this directory. In a clean checkout
of the parent commit follow order.txt, applying the patch before mr-1
and mr-3 and reversing it before stock-2 and after rx. Use the same
build directory throughout. For rx replace test-trace-paired with
test-serial-rx-pressure.

    gzip -dc "$PROOF/mr.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-nm -S --size-sort _build/qemu_virt_aarch64/child_spawn_parent.o
    gzip -dc "$PROOF/mr.patch.gz" | git apply -R

To reproduce the conflicting result on the parent and fixed revision
run these commands from the repository root. The parent accepts the
changed transcript and the fixed revision exits 2.

    d=$(mktemp -d)
    src=docs/qualification/dec27/trace-call
    cp -r "$src" "$d/conflict"
    { echo 'FAIL [board=qemu_virt_aarch64]: prior run'; gzip -dc "$src/paired/call-1.log.gz"; } | gzip -nc >"$d/conflict/paired/call-1.log.gz"
    make GUEST_OS=none qualification-trace-call-replay SCHED_WORK="$d/conflict"

On the revised tree with REMOTEOS_SDL_BIN configured, [Rust](unit.gz)
passed 679 tests with 69 ignored. [Host](host.gz), [policy](policy.gz)
and [15 prior replay suites](regress.gz) passed. Run in Bash.

    make GUEST_OS=none qualification-trace-mr-call-replay
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check
    taskset -c 20-27 make GUEST_OS=none qualification-trace-{compact,call,outline,window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend,release}-replay

The [local regression gate](gate.gz) passed 47 QEMU checks after
restoring the stock requester. This does not qualify the trial patch.

    timeout -k 30 2000 taskset -c 0-15 make gate
