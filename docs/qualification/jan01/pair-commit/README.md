# Finish a verified pair boot after a process interruption

[Acceptance](criteria.txt) · [Source](../../../../xtask/tests/management/saved.rs) · [Scope](https://github.com/jordanhubbard/agentos/issues/468)

The saved-pair harness used to truncate result.json to publish a completed
boot. Losing the process during publication could strand a pair with both
requests already committed. The harness now writes a private temporary
file, syncs the file, stages a successful result exclusively as verified.json
and renames it over the incomplete marker. Fenced outcomes use atomic
publication and retain their separate [fence recovery](../usb-recover/).

Use `make GUEST_OS=none finish-qemu-pair` only when final publication of
a verified success was interrupted. It takes the pair lock and requires
no operator session. It checks the exact incomplete marker, the prepared
bytes for the last generation, the full history and recovery chain,
the journal, the challenges, and the original disks and firmware.
The digest binds length-prefixed disk identity, challenge and inventory
bytes. The final rename consumes the prepared file. The command runs
no VM and submits no job. Ordinary boot and fence recovery refuse a pending
publication. Missing or conflicting evidence requires operator investigation.

If a command reports an incomplete boot without `verified.json`, preserve the
generation and journal. Check the manager logs and outstanding reservations
before any further work. An incomplete boot can already have completed jobs.
Only a verified staged result permits `finish-qemu-pair`. A recorded fence
has its own recovery command. A pending file alone cannot prove success.

This assumes trusted private local files and cooperating lock holders.
The digest detects inconsistency. It gives no authentication against the
owner or rollback of the whole history. Existing older results with no
digest still use the original checks. Directory and journal writes have
no new power-loss guarantee. Loss before staging, live or orphaned VMs,
unanswered IPC, stale SSH grants and changed device identities remain
outside this completion path. Never construct a missing receipt by hand.

## Run in a fresh disposable lab

Follow [the keyboard prerequisites](../pair-keyboard/) including the
two pinned admission inputs, mtools and KVM. The following Bash sequence
intentionally terminates the test process once. Keep all paths private
and on one filesystem. Do not run the fault target against a shared pair.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS USB_MODULE PC99_ADMIT_DISK MGMT_ARM
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    lab=$(mktemp -d)
    export PAIR_STATE="$lab/pair"
    make GUEST_OS=none install-qemu-pair-local
    make GUEST_OS=none check-qemu-pair
    if make GUEST_OS=none interrupt-qemu-pair >"$lab/interrupt" 2>&1; then exit 1; fi
    grep 'Interrupted after verification' "$lab/interrupt"
    grep 'exit status: 86' "$lab/interrupt"
    (cd "$PAIR_STATE" && sha256sum journal/* media/* boot-1/verified.json) >"$lab/before"
    if make GUEST_OS=none boot-qemu-pair; then exit 1; fi
    make GUEST_OS=none finish-qemu-pair
    (cd "$PAIR_STATE" && sha256sum journal/* media/* boot-1/result.json) >"$lab/after"
    sed 's|boot-1/verified.json|boot-1/result.json|' "$lab/before" | cmp - "$lab/after"
    if make GUEST_OS=none finish-qemu-pair; then exit 1; fi
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none check-qemu-pair
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observations

A prior lab had a different filesystem device number at preflight.
Its disks still matched the two expected content digests. The original
identity checks stayed in place. The existing files served only as
read-only admission inputs to a fresh installation. A first [setup
attempt](install.gz) failed because mmd was absent from PATH. Adding
the staged mtools directory and using a new output allowed the
[keyboard installation](fresh.gz) to finish in 118.67 s. Installation
used the unchanged setup path from the base revision. A [build
failure](unit.gz) in the new test harness from a duplicate helper name
was fixed before running the boot scenarios.

[Interruption](interrupt.gz) exited 86 after checking both job receipts
and VM teardown. [Ordinary boot](refused.gz) refused publication in
progress. [Explicit completion](finish.gz) took 0.08 s in the test
runner, excluding build and Make time. [Before](before.sha256) and
[after](after.sha256) match across ten journal files, two installed disks,
the Arm boot reader and the renamed six-record result. [Second
completion](repeat.gz) was refused. The prepared file contained exactly
the [published result](boot-1/result.json). This is process interruption
on one Linux host with emulated PC99 and Arm virt targets, separate
from Pi execution, physical fencing and live migration.

The next [normal boot](reboot.gz) passed in 49.29 s, advancing the
journal from six to [eight entries](boot-2/inventory.json). The
[final preflight](final.gz) accepted the history. The [management
suite](unit3.gz) passed 38 tests with 58 ignored including the separate
opt-in runs above. The [host suite](host.gz) passed including 727
library tests with 203 ignored. [Tool versions](versions).
