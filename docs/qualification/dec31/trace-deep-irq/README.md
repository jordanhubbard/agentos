# IRQ scheduling context and 100 ms requester

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Images](images) ·
[Host and SDK](versions)

The [position analysis](../trace-position-phases/) identified a large
difference between the two IPC handoffs on the first and second calls.
In an [earlier binding experiment](../../dec25/trace-donor/) budget
probes observed serial replies on client scheduling contexts. The
ordinary boots met batch limits but missed direct p99. Here the
parent receives 4 ms per 100 ms instead of 2 ms per 50 ms. Test
whether the larger burst helps while keeping a nominal 4% per role.

| Profile | Requester | Serial | Collector | Extra notification binding |
|---|---:|---:|---:|---|
| stock | 2/50 ms | 2/50 ms | 2/50 ms | none |
| [deep](../trace-request-depth/deep.patch.gz) | 4/100 ms | 2/50 ms | 2/50 ms | none |
| [deepirq](deepirq.patch.gz) | 4/100 ms | 2/50 ms | 2/50 ms | serial SC to IRQ notification |

The root tests the serial device IRQ count and binds the serial
scheduling context to its existing notification before startup.
The new schedule receipt requires exactly one successful binding.
This changes accounting and potentially liveness. It adds no capability
to a client. The three scheduling contexts keep 56 extra refills,
flags zero and priorities 150/225/235. Neither the receipt nor the CPU
reservations identify who paid for a particular call. No plugin runs
in this comparison.

## Cost results

Each cell gives median throughput loss / p99 latency increase in
percent relative to that boot's plain arm. Negative values favor
tracing. The gate uses unrounded ticks and strict 5% / 10% limits.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | -0.13 / -89.68 | 1.72 / 26.31 | 1.08 / 26.33 |
| stock-2 | 3.4 / 10.13 | 4.88 / 10.47 | 5.4 / 1.05 |
| stock-3 | -2.08 / -92.04 | 1.63 / -1.11 | 1.65 / -0.79 |
| deep-1 | 1.68 / -20.49 | 5.33 / 28.41 | 5.6 / 28.31 |
| deep-2 | 7.21 / -66.61 | 3.66 / 29.28 | 6.83 / 29.27 |
| deep-3 | 4.23 / -90.51 | -1.48 / 65.19 | -1.78 / 65.09 |
| deepirq-1 | -5.88 / -9.14 | 1.6 / 23.14 | 1.68 / 23.06 |
| deepirq-2 | -7.44 / -69.83 | 4.8 / 46.95 | 4.7 / 47 |
| deepirq-3 | 19.71 / 398.59 | 5.29 / 0.42 | 9.58 / 0.43 |

Keep the original schedule. Only stock-3 met all six limits.
The first two deepirq trials met both direct limits but missed batch
and combined p99. The last missed the direct limits and the two
remaining rate limits. All nine paired boots passed the pressure
protocol, the [RX test](paired/rx.log.gz) completed overflow and
recovery, and [restoration](paired/restored.log.gz) reproduced the
stock image. The host was shared, and affinity did not reserve CPUs.

The [reader](../../../../xtask/src/qualification/trace_release.rs)
requires distinct timing series and the exact pinned loader, image,
schedule and role-specific receipts. It challenges a missing or
duplicate IRQ suffix and altered budget, period, flags and refill
count. [Replay](replay.gz) passed. The [cost screen](screen.gz) exited
2 as required for zero of three. Substitution of the deep-1 launch
for deepirq-2 [failed on image identity](mixed.gz). Using deepirq-1
instead [failed on duplication](duplicate.gz). To repeat, copy paired
under a fresh SCHED_WORK and replace the three corresponding receipts.
The earlier failed [campaign](../../dec29/trace-bounded/) stays open.

## One-way client and follow-up Call

The [pinned seL4 syscall dispatcher](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/api/syscall.c#L568-L587)
passes canDonate=false for Send and true for Call. With no pending
notification, a blocking [receive](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/endpoint.c#L158-L173)
can [return the notification scheduling context](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/include/object/notification.h#L25-L38).
A one-way sender can then transfer an IPC message without supplying
a budget for the [receiver](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/endpoint.c#L86-L112).
The protocol normally uses Call. A client holding the endpoint can
choose Send without modifying the service. This risk concerns holders
of that authority. The disposable child does not receive the parent's
serial endpoint.

[Corrected cases](oneway/final/criteria.txt) exercise this path immediately
after the generation-one malformed frame checks. Each test uses the
authorized parent slot and the full eight-word STATUS frame. The
[Send](oneway/final/send.patch.gz) or [Call](oneway/final/call.patch.gz) is followed
by the ordinary STATUS Call, frame validation, success and baud checks.
The probe runs before ordinary measurements and is excluded from all
timing decisions. Its [TCG observer](oneway/final/probe.c) records just the
five HINT numbers to an exclusive file and flushes each stage. It
requires one Arm vCPU and has broad VM visibility. Use only in a
private lab. HINTs indicate instruction execution and do not prove
which scheduling context was present in the kernel.

| Stage | Observed point |
|---|---|
| 104 | Before the first Send or Call |
| 105 | After the first syscall returns |
| 106 | After encoding, before the follow-up Call |
| 107 | After the follow-up Call returns, before frame validation |
| 108 | After validating the ordinary reply |

### Preserved test failure

The [first pilot](oneway/criteria.txt) printed a diagnostic using the
caller's own slot before testing status. This incremented TX and broke
the [idle-slot invariant](../../../../kernel/agentos-root-task/include/contracts/serial_status_frame.h).
Deep Send, IRQ Call and stock Send all failed that check after HINT
106. IRQ Send timed out at the same last observed HINT. No positive
control from the pilot established liveness. Its [original observer](oneway/probe.c)
had only four stages with 107 after validation. To replay the original
build, override TRACE_PROBE_SOURCE with the absolute path to that file
and use the first pilot patches in oneway.

The corrected build moves the serial line after all timed calls and
adds the return observation before validation. No idle check was
removed. For the [IRQ Send disassembly](oneway/final/irq-send.asm.gz),
104 and 105 surround the first SVC at 0x401fd4. The next SVC is at
0x402020 between 106 at 0x40200c and 107 at 0x402034. The bracket
also includes register preparation and stores. A missing 107 alone
cannot identify the exact instruction where progress stopped.

### Corrected progress result

| Boot | Stage sequence | Result |
|---|---|---|
| [Deep Send](oneway/final/deep-send.log.gz) | 104–108 | Full protocol passed |
| [IRQ Call](oneway/final/irq-call.log.gz) | 104–108 | Full protocol passed |
| [IRQ Send](oneway/final/irq-send.log.gz) | [104–106](oneway/final/irq-send.stages) | 60 s timeout |
| [Stock Send](oneway/final/stock-send.log.gz) | 104–108 | Full protocol passed |

**Reject the IRQ-bound candidate on liveness as well as timing.**
The Send returned, and the caller reached the second syscall bracket
but never recorded a return before timeout. The matched Call control
and both active Send controls completed. This is consistent with the
non-donating path described above. The failed boot lacks the final
binding receipt. Its pinned image and stages identify the experiment.
We did not observe a live scheduling-context pointer, prove an infinite
stall or test whether external IRQ traffic would recover the service.

The [progress reader](../../../../xtask/src/qualification/trace_oneway.rs)
requires the precise launch identity, original host exit status, exact
stage sequence, boot and serial readiness, and the complete [timeout
verdict](oneway/final/timeout.txt). It rejects different last stages
and a changed deadline. Successful controls require completion and
unchanged protocol checks. This evidence assumes private lab files.
The observer does not authenticate the source of a HINT.

[Progress replay](oneway-replay.gz) verified the timeout and all three
positive controls. The [progress screen](oneway-screen.gz) exited 2.
All three restoration boots reproduced the same stock image digest.
The [host suite](host.gz) passed 675 tests with 162 ignored. The
[63 regression targets](regressions) passed [archived checks](archive.gz).
These results cover an Arm QEMU lab and host tooling only. The strict
30-pair gate remains open.

## Reproduce

Use a clean private checkout at [base](base), the pinned SDK and
submodules, Clang, QEMU and offline Cargo cache. Use the original
lab build path for matching binaries. The [reader parent](reader-base)
matches this lab in kernel, platform, services, tests/child-spawn
and Makefile. The [launcher delta](reader-delta.patch.gz) extracts
the delivery check with its original order selected on the live path.

Set e to this evidence directory's absolute path. Follow [order](order).
Apply exactly one scheduling patch for deep or deepirq. For rx use
deepirq with test-serial-rx-pressure. Leave stock and restored clean.
Reverse each patch with git apply -R after its boot.

    gzip -dc "$e/../trace-request-depth/deep.patch.gz" | git apply -
    gzip -dc "$e/deepirq.patch.gz" | git apply -

Save combined output in paired/NAME.log.gz, the exit code in NAME.rc
and the image digest line in NAME.sha256.

    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

For the separate [one-way sequence](oneway/final/order) put the
[pinned header](../../dec24/trace-scheduler/) in an absolute private
SCHED_WORK, set SEL4_SDK and MICROKIT_SDK to the pinned SDK, and build
the plugin in the evidence checkout.

    make GUEST_OS=none qualification-trace-oneway-probe

Back in the lab use deep for deep-send, deepirq for irq-call and
irq-send, and stock for stock-send. Apply the call or send patch
after selecting the schedule. Reverse in reverse order afterwards.
Choose a new path for each stages file. Store receipts in oneway/final
alongside the stages. The progress test has its own timeout.
The last restored boot uses no plugin, 300 s QEMU and 390 s outer.

    gzip -dc "$e/oneway/final/$operation.patch.gz" | git apply -
    export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
    export AOS_SCHED_OUT="$SCHED_WORK/$name.stages"
    timeout -k 10 150 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=60
    llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf
    unset AOS_SCHED_PROBE AOS_SCHED_OUT

In the evidence checkout unset SCHED_WORK before archived replay.

    make GUEST_OS=none qualification-trace-deep-irq-replay
    make GUEST_OS=none qualification-trace-deep-irq-screen
    make GUEST_OS=none qualification-trace-oneway-replay
    make GUEST_OS=none qualification-trace-oneway-screen
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
