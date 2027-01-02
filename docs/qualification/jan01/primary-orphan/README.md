# Does the admitted Arm worker stop when its manager dies?

[Criteria](criteria.txt) · [Original manager-loss experiment](../primary-loss/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Measurement

The earlier experiment sampled QMP running state. That observation alone
could also describe an idle target. This check holds a duplicate of the
private QEMU Arm PTY across loss of the Linux management VM. The test
host already owns QMP, the terminal and the guest. No new port is
published. The ordinary bridge still checks its peer before forwarding.

Require the same three complete replies as before, ending in an active
status. Reap the manager and require the submission to fail without a
receipt. Wait for the bridge to exit on disconnect. Compare the logged
wire to the pre-kill prefix again, then send STATUS 4 and STATUS 5 on
the held descriptor. These are diagnostic requests with a 300 ms host
sleep between reads and the next request. Each consumes one sequence
number. They do not launch, stop, reassign or renew the worker.

Both replies must show the first worker active, epoch one, no worker
retired and zero progress and denial counts for worker two. Require
both worker-one counters to advance strictly between the two post-loss
samples. After explicit QMP quit and reap, require the QEMU serial log
to equal the prefix and both received replies byte for byte. The XOR
detects some framing errors and provides no authentication.

Keep the original operator intent unconfirmed. Reuse the two installed
disks only after the old target exits. Require replacement placement,
prior request refusal and disconnected journal checks. This harness
can fence its own QEMU children. It has no physical fencing authority.
It does not establish uninterrupted execution, timing guarantees,
recovery of the interrupted workload or host loss behavior.

## Reproduce

Use the [same private media and prerequisites](../primary-loss/#reproduce).
Set kit to the trusted absolute kit directory and MGMT_DEPS to the Linux
dependencies. Use available CPUs in place of the recorded affinity.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact MGMT_DEPS
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/loss" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-manager-loss
    MGMT_RESULT="$logs/pair" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-placement
    cargo test --locked --offline -p xtask --test management -- primary::loss::replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observed

**The worker continued after loss of its manager.** In the [102.09 s
exercise](loss.gz) the [prefix](runtime/cut/observed.tx) was observed
624,286 µs after submission began, before the kill. The [manager exit](runtime/cut/arm-runtime.exit)
and [failed submission](runtime/cut/submission.stderr.gz) preceded the
two [samples](runtime/cut/progress.json).

| Post-loss STATUS | Worker one progress | Worker one denials | Worker two progress and denials |
|---|---:|---:|---:|
| 4 | 590 | 594 | 0, 0 |
| 5 | 8,492 | 8,495 | 0, 0 |

The [five replies plus console](runtime/cut/wire.tx) include the exact
[post-loss bytes](runtime/cut/post.rx). These observations are from
a trusted harness. The open PTY prevents a full cable disconnect.
Neither archived bytes nor their XOR can independently prove the order
of the process exits and serial traffic.

After [fencing](runtime/cut/fence.json), the [replacement Arm job](runtime/arm-reconciled.json)
grew from 558 to 13,356 and stopped at 13,535. The [PC job](runtime/reconciled.json)
completed 32 calls. The [offline inventory](runtime/inventory.json) still
includes the old unconfirmed request, two deliberate refusals and two
historical completions. Replaying a lost request on another manager
would risk running it twice.

Both [archive readers](replay.gz) passed. The new reader rejects short
wire logs, manipulated replies and stalled progress or denial counters
even with a corrected checksum. [Management](management.gz) passed
47 with 73 ignored. [Host regression](host.gz) passed including 746
focused tests with 212 ignored. The [first bridge check](bridge.gz)
lacked bad.raw in the portable kit. With all seven pins in the
[primary build](../primary-uart/) verified, the [direct regression](direct.gz)
passed, including bad payload refusal. To repeat that check set
PRIMARY_OUT to that full build and MGMT_ARM to the Arm admission inputs,
then use a fresh MGMT_RESULT with make GUEST_OS=none test-arm-primary-ssh.

## Ordinary pair regression

The [first pair run](pair.gz) on CPUs 16,18,20,22 failed in 92.88 s.
The [PC completed](short/reconciled.json). Arm [submission](short/arm-submission.json)
reported 84 then 1,559 over a manager wait of 500,161,134 ns. This
missed the minimum 4,096. A read-only [inspection](short/arm-refusal.json)
returned the same interval and counts for the same request. Both
returned status 1 and zero stdout. The [failed verdict](short/result.json)
remains in the archive. The failure occurred in ordinary placement
without the post-loss observer and does not identify a cause.
After adding a check for this failure, the [final suite](checks.gz)
passed 48 management tests with 73 ignored and [host tests](host2.gz)
passed. These replays do not change the live verdict.

    cargo test --locked --offline -p xtask --test management -- --exact primary::loss::paired_short_refusal
    MGMT_RESULT="$logs/repeat" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-placement

The [unchanged repeat](repeat.gz) on CPUs 8,10,12,14 passed in 121.39 s.
Both [first](repeat/runtime/placement.json) and [second](repeat/second/placement.json)
boots met the floor. Different affinity and overlapping work preclude a
causal comparison. The passing repeat provides no guarantee under load.
