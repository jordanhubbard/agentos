# Automatic local fencing after Arm manager exit

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Supervisor](../../../../xtask/src/manager_fence.rs) · [Exercise](../../../../xtask/tests/management/primary/loss.rs)

The [observation-only test](../primary-orphan/) found that the worker
could continue after losing its manager. The automatic test instead
arms a Linux watchdog while the Arm QEMU child is still paused. It
accepts two owned child handles and opens pidfds while the supervisor
has exclusive responsibility for reaping. A separate thread waits on
both descriptors. If the manager exits first, the thread sends SIGKILL
to the target through its pidfd and waits for target exit. A poll error
requests a shutdown but cannot return a successful fence. If the target
has already exited, no signal is needed and the caller cannot credit a
watchdog kill. No PID supplied by an operator or by SSH is accepted.

The exercise installs the PC and Arm virt disks with the keyboard setup,
boots Arm and kills the manager only after observing a granted START
and active STATUS. It requires failed submission, no returned receipt,
and the original three replies unchanged through target exit. It measures
host monotonic time from immediately before the manager kill to the
watchdog seeing target exit, including scheduling delays. The supervisor
also checks the child's wait status. A timeout or signal failure aborts
the run. The supervisor must reap the original target and verify the
installed disk identities before booting replacements. The journal
retains the interrupted request as unconfirmed.

## Reproduce

Use the [private kit and prerequisites](../primary-orphan/#reproduce).
The trusted Linux host needs pidfd_open, pidfd_send_signal, poll and
permission to signal its own children. The tests run only on disposable
QEMU processes. Set kit and MGMT_DEPS to the absolute input directories.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact MGMT_DEPS
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    work=$(mktemp -d)
    cargo test --locked --offline -p xtask --lib manager_fence::tests
    MGMT_RESULT="$work/live" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-auto-fence
    MGMT_RESULT="$work/observe" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-manager-loss
    cargo test --locked --offline -p xtask --test management -- primary::loss::replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Scope

This opt-in policy is local to the supervisor and its single-process
guests. Ordinary operator commands do not install a watchdog. The
supervisor, kernel, host storage and control of child processes are
trusted. Target death does not prove whether earlier operations reached
external storage. PID identity is local and cannot authenticate a
remote machine. A management service hang, SSH link loss or partition
may leave the manager process alive. Physical power control, DMA,
host outages and distributed ownership remain separate. Never use
the failure of a placement request to authorize another copy.

## Results

In the [102.30 s automatic run](live.gz), the watchdog observed target
exit [25,568 µs](runtime/cut/fence.json) after injection began. The
[manager](runtime/cut/arm-runtime.exit) and target had distinct process
IDs. The 543-byte [wire](runtime/cut/wire.tx) matched the [pre-kill
capture](runtime/cut/observed.tx) exactly. That proves no additional
logged reply. Exit is established separately by the pidfd event and
wait status. The [interrupted intent](runtime/cut/cut.json) remained
unconfirmed in the [offline inventory](runtime/inventory.json). After
reap and disk verification, the new [PC job](runtime/reconciled.json)
completed 32 calls. The [new Arm job](runtime/arm-reconciled.json)
advanced from 851 to 13,509 and stopped at 13,750.

In the separate [112.54 s observation run](observe.gz), Arm progress
advanced from [888 to 5,394](observe/progress.json) after manager exit,
before manual QMP shutdown. The two runs used different CPU affinities.
This is a functional comparison, not a latency distribution or a promise
that nothing executes during the shutdown window.

[Process tests](unit.gz) passed for a suspended target, a surviving
sibling, target-first shutdown and stale handles. [Replay](replay.gz)
covered the original three-frame experiment, observation and automatic
fence. It rejected changed IDs, a 2 s observation, signal substitution,
a missing pidfd flag and QMP quit. The [management suite](management.gz)
passed 49 with 74 ignored. [Host tests](host.gz) passed including 748
focused tests with 212 ignored. The live build preceded the addition
of test-only replay checks. No target OS code was changed.
