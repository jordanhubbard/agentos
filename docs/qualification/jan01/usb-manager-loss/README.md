# USB manager loss during Arm execution

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Scenario](../../../../xtask/tests/management/usb_placement.rs)

The [operator client](../usb-placement/) runs on the test host.
The disposable setup VM is an x86 SSH server with a Linux FTDI driver.
The Arm virt target runs the pinned seL4 image and talks to that
driver over QEMU serial. Both VMs are children of one Linux supervisor.
Only this exercise starts Arm paused and arms the existing
[pidfd monitor](../../../../xtask/src/manager_fence.rs) before resuming it.

The client must reserve a request and the helper must reach boot wait.
The test then requires the matched payload marker, ready delimiter and
three checked replies with the job running. It kills only the manager.
An independent target exit fails. The guard must send SIGKILL through
the target pidfd and observe exit. The elapsed interval starts before
killing the manager and ends after reaping Arm. A fourth reply or even
a partial frame after the observed cut fails. Identical output bounds
serial activity only. The target may execute between samples.

The client must report uncertain execution without printing success.
Offline history must deny completion. A repeated submission and an
inspection must fail the dead manager's SSH eligibility check before a
new reservation. This case cannot establish duplicate suppression on
a live manager. See the separate [journal interruption](../usb-placement/).
Preserve the pending intent. A dead VM loses its volatile claim.
Do not treat that loss or an SSH disconnect as permission to retry.

This harness does not install a watchdog on external machines. There
is no proof of power removal, partition handling, isolated physical USB
or Pi execution. The normal placement command cannot stop a remote CPU.

## Repeat

Use the [control build and pin exports](../usb-progress/#repeat) with
a new private directory and disposable credentials. Credentials give
full administrative access. Keep the generated images and keys private.

    set -eu
    umask 077
    work=$(mktemp -d)
    export PRIMARY_OUT SETUP_BYTES=201327104
    for mode in manager-loss submit interrupted; do
        MGMT_RESULT="$work/$mode" taskset -c 8,10,12,14 make GUEST_OS=none test-control-usb-"$mode"
    done
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Results

The [first build](build-first.gz) reached the [same missing Context
import](enroll-error.gz) as the [initial compile](compile.gz).
After fixing the import, [compilation](compiled.gz) and a [fresh control
build](build.gz) passed. The setup disk digest was
f725d5fab3a6cfacf0ec1e88f50a002c05aecc1f1f541b3aeb1598374facd51d.
No operator key or disk is included.

* [Manager loss](cut.gz) ran on CPUs 16,18,20,22. The [measured
  interval](cut/result.json) was 42,747 µs, one observation. The
  [manager exit](cut/usb-menu.exit) and target signal were SIGKILL.
  The [observed cut](cut/observed.tx) matched the [final bytes](cut/wire.tx).
  The [SSH error](cut/interruption.txt) is shown with CR removed.
  The [original inventory](cut/reserved.json) matches the [final
  inventory](cut/after.json).
* [Ordinary placement](ordinary.gz) ran on CPUs 24,26,28,30 and
  [completed](ordinary/submitted.json). These two exercises overlapped
  the control build's separate debug check on CPUs 8,10,12,14.
* [Interrupted publication](interrupted.gz) on CPUs 16,18,20,22
  [failed](interrupted/result.json) before exercising the journal
  failure. The sample reached 3777, below the required 4096. A
  [separate repeat](repeat.gz) on CPUs 8,10,12,14 reached 4519 and
  [reconciled](repeat/reconciled.json) after the local publication
  error. Neither the cause nor a reliable performance margin follows.
* [Management tests](management.gz) passed 54 with 82 ignored, including
  refusals of early, late and forged cuts. [Host tests](host.gz) passed
  including 754 xtask tests with 214 ignored. The explicit VM exercises
  above are separate from those counts.
