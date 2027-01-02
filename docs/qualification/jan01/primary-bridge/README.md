# Fence a local Arm VM when its UART bridge exits

[Scope](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Supervisor](../../../../xtask/src/manager_fence.rs) · [Fault injection](../../../../xtask/tests/management/primary/loss.rs)

The Arm control path has three separate Linux children. A healthy SSH
connection to the manager can outlive its UART bridge. The opt-in
supervisor pins the manager, bridge and paused Arm target with pidfds
before resuming the target. One thread monitors all three. Either
control process exiting requests SIGKILL of the target, with target exit
taking priority on simultaneous readiness. The caller checks wait status
and reaps the target before any reuse. The original two-child API remains
available. Both automatic exercises now cover both control processes.

The test kills only the bridge at the active third reply. After reaping
the target it checks the original SSH boot ID and only then kills the
manager for teardown. The arm-runtime.exit record belongs to that later
step. The measured interval starts immediately before bridge injection
and ends at the target exit event. It includes host scheduling. An
unchanged wire log cannot rule out execution between the last reply and
target death. The old placement stays unconfirmed.

## Reproduce

Use the [retained keyboard admission kit](../primary-install/) on a
trusted Linux host with [manager prerequisites](../primary-fence/).
Use private local paths, fresh disposable QEMU processes and available
CPU sets. The setup writes only to disposable files.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact MGMT_DEPS
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/bridge" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-bridge-loss
    MGMT_RESULT="$logs/manager" taskset -c 0,2,4,6 make GUEST_OS=none test-primary-auto-fence
    cargo test --locked --offline -p xtask --lib manager_fence::
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

This is local process supervision on one host. It cannot detect a hung
process or network partition. It provides no physical power control,
distributed ownership guarantee or proof about outstanding I/O. The
manager, host kernel and supervisor remain trusted. Ordinary operator
commands do not automatically acquire a watchdog.

## Results

The [baseline harness patch](before/test.patch.gz) applies to 0c925a0d7.
The original supervisor observed only manager exit. After the
[bridge was killed](before/bridge.exit), samples of the supervisor's
[direct children](before/observed) showed both VM processes still present
in non-zombie states over 2.5 seconds. These are UTC time-of-day samples,
not a progress measurement. The [test failed](before/result.json) with
an automatic fence timeout. CPU affinity was 8,10,12,14.

The first dual-monitor [bridge run](short/run.gz) at 16,18,20,22
observed [target exit in 3135 µs](short/fence.json) and verified
the [same manager](short/manager-after-reap) as the [cut](short/cut.json).
The replacement Arm job [failed](short/result.json) at 2302 events
after a 500106229 ns interval, below 4096. Keep the run failed.
The [independent manager kill](manager/run.gz) at 0,2,4,6
observed [target exit in 2564 µs](manager/fence.json) and
[passed](manager/result.json) through offline reconciliation.
Separate runs and CPU sets do not establish causation or tail latency.

The [process tests](unit.gz) cover both triggers, target-first exit,
stale handles and a stopped target. [Host tests](host.gz) passed,
including 753 xtask tests with 213 ignored.

A [fresh run](repeat.gz) with the baseline CPU set 8,10,12,14 and
unchanged thresholds passed in 113.89 s. The [watchdog](runtime/cut/fence.json)
observed target exit in 2575 µs. The [replacement Arm job](runtime/arm-reconciled.json)
advanced from 564 to 13510, then retired at 14496. The [PC job](runtime/reconciled.json)
completed 32 calls. The [inventory](runtime/inventory.json) retained the
original [unconfirmed intent](runtime/cut/cut.json). The [management suite](management.gz)
passed 51 tests with 77 ignored, including archive consistency checks
and rejection of substituted PIDs, signal, time limit and SSH identity.
The replay checks consistency of trusted records and cannot attest their origin.
