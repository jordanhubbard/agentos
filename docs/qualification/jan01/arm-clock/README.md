# Arm virt suspension and very late replies

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Previous FIFO observation](../arm-uart-flags/) · [Test implementation](../../../../xtask/tests/management/reboot/pause.rs)

**Two missed replies eventually appeared on the target transmit log.**
This distinguishes a delay from permanent loss in these two executions.
The original reads failed with zero bytes. The timeouts and guarded
refusals still stand. The manager never accepted a later reply as a
receipt. Keep abrupt suspension open.

|Trial|Stopped interval (s)|Bytes at verdict|First observed complete TX after resume (s)|
|---|---:|---:|---|
|[a1](a1/pause.json)|4.426201|0|84.368533–84.469307|
|[a2](a2/pause.json)|4.417334|39|Within original check|
|[a3](a3/pause.json)|4.441371|0|39.904473–40.004721|
|[a4](a4/pause.json)|4.433283|39|Within original check|
|[c1](c1/pause.json)|4.432952|39|Within original check|
|[c2](c2/pause.json)|4.507496|39|Within original check|
|[c3](c3/pause.json)|4.500164|39|Within original check|
|[c4](c4/pause.json)|4.423472|39|Within original check|

All eight used the same pinned Arm target, private Linux management
VM and four allowed host CPUs. Each group launched four jobs together.
Two failed jobs were still observing logs during the second group.
Group order and interference limit comparisons. These are individual
observations, with no estimate of general reliability.

## What changed

The a group used the existing abrupt SIGSTOP and SIGCONT. In the c
group, the test used the disposable VM's private QMP socket to stop
guest execution before SIGSTOP and continue it after SIGCONT. It
required running → paused → paused → running. The second paused state
was observed after SIGCONT. Management kept running separately.
Both modes require a stopped child, the exact queued eight-byte STATUS
14, the helper alarm, rejection of a duplicate request and a complete
39-byte reply matching the worker counters. An uncertain command still
requires fencing. The harness never resends it. QMP authority stays
with the test owner. No target payload or scheduling setting changed.

The host measures the stopped interval from waitpid confirmation to
immediately before SIGCONT. This excludes time to stop and confirm the
process and time until actual execution resumes. A coordinated pause
also includes separate monitor operations. The original 400 ms wait
and independent three-second reader start after resuming execution.
The optional diagnostic reads only the target chardev log after the
normal verdict and UART observations, at roughly 100 ms intervals until
105 seconds from SIGCONT. Brackets use the start of the last incomplete
read and the end of the first complete read. They describe visibility
in a host file. They cannot establish delivery to the manager.

The original 585-byte control.tx and later 624-byte delayed.tx share
the same prefix. Replay verifies every earlier reply and the final
sequence, counters and XOR. All 12 post-verdict FIFO samples in each
miss showed RX empty. The [previous failure](../arm-uart-flags/check/flags.json)
had pending input instead. An empty FIFO by itself cannot prove that
the controller received, executed or answered the request.

## Timing hypothesis

The [serial driver and virtualizer](../../../../boards/rpi5/port.xml)
each receive 500 µs per 10000 µs. The [controller](../../../../xtask/src/qualification/arm/port.rs)
receives 1000 µs per 10000 µs. The repository's [MCS overrun path](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/sporadic.c#L257-L290)
can move refills forward by repeated periods. If the entire elapsed
stall H were charged to one active scheduling context with budget B
and period P, a simplified single-refill model gives a further delay
near H × (P/B − 1). The model gives 84.098 s at 5% for a1 and 39.972 s
at 10% for a3. The first estimate falls about 0.27 s below its bracket.
These are approximate comparisons. There is no direct measurement of
which context was active at suspension, guest elapsed time or actual
refill charges. The local seL4 source is a model reference and has
not been bound to the precise debug kernel in this image. Timing
agreement alone cannot identify the responsible service. A coordinated
VM pause is useful for planned tests. Unexpected host stalls, physical
board behavior and migration remain separate acceptance questions.

## Reproduction

Use the [Arm flags setup](../arm-uart-flags/) including compact manager,
pinned admission files and pidfd access. Leave all optional AOS flags
unset in the parent. Use Bash. Run each group in its own scratch space.
Keep failures even when separate comparisons pass.

```bash
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
work=$(mktemp -d)
for mode in stall suspend; do
    for n in 1 2 3 4; do
        (
            rc=0
            MGMT_RESULT="$work/$mode$n" taskset -c 8,10,12,14 \
              make GUEST_OS=none "test-arm-$mode" >"$work/$mode$n.log" 2>&1 || rc=$?
            echo "$rc" >"$work/$mode$n.rc"
        ) &
    done
    wait
done
cargo test --locked --offline -p xtask --test management -- --exact reboot::queue::suspension_receipts
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The recipe waits between groups for easy repetition. To reproduce
the original overlap, start the second group while the first group
observes missing replies. For the [private SSH pair](../../dec31/placement-address/)
use the same command as the previous Arm flags test plus
AOS_PAUSE_TRIAL=coordinated before taskset inside its isolated namespace.

## Installed pair and limitations

[First launch](pair/result.json) failed before the suspension experiment.
The progress counter advanced from 543 to 2887 in 500146838 ns.
The [contract](../../../../kernel/agentos-root-task/include/contracts/arm_admission.h)
requires at least 4096 at the second observation. The manager refused
the job. This overlapped the late-log observations, which does not
establish the cause. No pause result came from this attempt.

A [fresh pair](paired/result.json) after those observations passed in
60.13 seconds. [Progress](paired/placement.json) advanced from 424 to
11938, and the [suspension](paired/pause.json) held the process for
4.417135 seconds. The replay checks the nine boots that reached the
experiment, including both failed abrupt suspensions, with altered
states, time bounds, and counter substitutions with repaired XOR.
The earlier placement failure remains open. The test changes affect
the host harness only. No physical acceptance or scheduling policy
change follows.

[Versions and pins](versions). The archived replay passed. Management
passed 24 with 28 ignored and test-host passed with 718 xtask library
tests and 195 ignored. Live experiments have their own logs and exit codes.
