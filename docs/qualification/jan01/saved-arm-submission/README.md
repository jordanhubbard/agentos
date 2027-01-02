# Capture Arm placement failures on saved pairs

[Criteria](criteria.txt) · [Placement](../../../../xtask/tests/management/installed_pair.rs) · [Live fault](../../../../xtask/tests/management/short.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [incomplete second boot](../pair-exit/first/next.gz) preserved an
unconfirmed journal intent. Its error survived in redirected console
output but the saved-pair branch bypassed the ordinary Arm submission
capture. The manager and its private short-run details disappear when
the disposable VMs are reaped.

Both paths now wrap the original submission in submit_arm. The saved
branch still uses restart::place with the existing journal and a new
request. The ordinary branch keeps its journal-free command. Each
records arm-submission.json with the manager, PID, host elapsed time,
optional vCPU scheduler samples, status, stdout length and diagnostic.
On a failed short exchange, only the matching boot prefix and a 32-digit
hexadecimal request permit the existing read-only lookup. A diagnostic
never turns the submission into a success. The lookup in placement
does not write to the journal. The lost-reply and duplicate-submission
scenarios deliberately keep their different protocols.

## Controlled refusal

Use a Linux KVM host with the [short test dependencies](../arm-short/),
MGMT_DEPS and MGMT_ARM containing the two pinned admission files.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS MGMT_ARM
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/full" taskset -c 16-23 make GUEST_OS=none test-arm-short
    MGMT_RESULT="$lab/drop" taskset -c 16-23 make GUEST_OS=none test-arm-short-discard

QMP paused the actual Arm worker after the third frame. In the visible
run the progress counter moved from 137 to 1170 over 500109464 ns.
Automatic inspection returned the same refusal as independent inspection
of the original ID, with exit 1 and zero stdout. With output deliberately
discarded, no automatic lookup occurred. Independent inspection recovered
191 to 590 over 500100616 ns. Both journals retained only the original
unconfirmed intent. Guard and claim metadata and UART bytes stayed fixed
through inspection. No job was accepted. The short test QEMU command
omits thread naming, so its CPU samples are null. The measured host
interval includes the placement process, SSH and scheduling.

## Installed pair

The [separate installation](separate/result.json) on CPUs 16–23
failed before a saved boot. Its journal setup deliberately tests
broken output and does not take this capture path. It reached 3276
from 42 in 500150279 ns. The state was preserved.

For a saved boot, use a fresh disposable pair following the
[third lab procedure](../pair-exit/) through verified recovery.
With the same environment and original disks run

    pair_make check-qemu-pair
    pair_make boot-qemu-pair
    pair_make check-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list

Record each exit and check offline history even if boot fails. Timing
is variable. Never rerun a submission on an uncertain generation.
The observed preflight passed, [boot 5](boot-5/observed.gz) failed,
and subsequent [preflight](boot-5/observed-after.gz) refused. During
the 1133231007 ns host [submission](boot-5/arm-submission.json) bracket
TCG thread 42574 accumulated 258434711 ns CPU and 7722386 ns runnable
wait. Those are neither a partition of host time nor measurements
confined to the manager interval. Both submission and [lookup](boot-5/arm-refusal.json)
reported 459 to 3168 over 500168347 ns. This misses the absolute
4096 requirement. The [journal](boot-5/inventory.json) contains a
completed PC receipt and exactly one unconfirmed intent for that
Arm request. Boot 5 remains incomplete. No diagnosis of the underlying
timing variation, recovery permission or physical acceptance follows.

The live runs used a separate checkout with the same placement and
short-test code. The subsequent diff in installed_pair.rs adds only
two tests. The [host run](host.gz) passed including 754 xtask library
tests with 214 ignored. The [final management run](final.gz) passed 67
with 87 ignored, including rejection of unrelated inspection triggers
and replay of boot 5. Use `make -j4 GUEST_OS=none test-host` and
`cargo test --locked --offline -p xtask --test management`.
