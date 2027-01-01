# PC admission across an SSH timeout

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Parent](base) · [Criteria](criteria.txt) · [Versions](versions) ·
[Operator procedure](../../runbook.md)

The [display regression](../ssh-display/) lost two PC submit sessions
on CPUs 16–23. The test uses GNU timeout around a pinned SSH client
for eight seconds. The [manager helper](../../../../tools/management/pc.c)
arms a 13-second alarm and waits for the PC prompt after creating its
exclusive claim. The [dispatcher](../../../../xtask/src/bin/agentos-place.rs)
allows 16 seconds per SSH invocation. The eight-second test limit, helper
alarm, placement timeout and original verdicts are unchanged. Neither
earlier session preserved a post-timeout console or claim. Their outcomes
remain unknown.

## Reproduction

Set up [PC admission](../pc-admission/) and the
[installed-pair prerequisites](../pc-reconcile/), including MGMT_DEPS,
MGMT_ARM, MGMT_WRITER, GNU_EFI_SOURCE and the pinned PC99_ADMIT_DISK.
Use a host with KVM, private loopback access and sparse-file space.
All target disks are disposable files. The PC has an emulated UART.
No physical machine or network equipment is used.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
MGMT_RESULT="$out/absent" taskset -c 0-7 make GUEST_OS=none qualification-management-pc-absent
MGMT_RESULT="$out/double" taskset -c 8-15 make GUEST_OS=none qualification-management-pc-timeout
MGMT_RESULT="$out/control" taskset -c 16-23 make GUEST_OS=none qualification-management-pc-reconcile
make GUEST_OS=none qualification-management-pc-replay
cargo test --locked --offline -p xtask --test management
taskset -c 24-31 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$out/build"
```

These affinity sets reproduce the lab placement. They did not reserve
processors. Some runs overlapped. Use a fresh MGMT_RESULT each time.
The original discard test still requires successful SSH exit and empty
stdout. On exit 124 it now attempts to preserve claim size classification,
console bytes and read-only reconciliation twice before failing. Each
observation spans separate sessions. A nonempty claim alone proves
neither validity nor completion.

## Before a prompt

[Absent](absent/result.json) ran a fresh pc-runtime manager without a
target. The remote shell printed its PID before exec. At 8,023,390 µs
the client timed out with no stdout and the claim was empty. Six seconds
later that PID was gone and the claim still empty. The real dispatcher
could not confirm completion. Two deliberate negative submissions
(original and different IDs) were denied on this isolated, disconnected
fixture. The console stayed empty and the same manager remained pinned.
Never use a new submission to test an uncertain production job.

## After completion

The installed pair uses a real PC helper. The SSH shell captures its
successful nonempty stdout, emits only a fixed marker on stderr and
sleeps 12 seconds before it could release the receipt. The client must
time out with that marker and zero stdout. A new connection requests
inspection using the original manager and request ID, without the
challenge. Verify the recovered challenge against the terminal console,
the retired 32-call job, refusal of further admission, a damaged claim,
Arm job receipts, restart checks, key revocation and installed disk hashes.

The first [cut](cut/disconnect.json) timed out at 8,022,638 µs.
Launch through recovery took 8,299,750 µs. The first unforced
[discard run](observe/pc.json) on CPUs 16–23 recovered in 6,709,496 µs.
These historical runs preceded the two-snapshot check.

In the final [double run](double/disconnect.json) the SSH client
returned 124 after 8,022,337 µs. [Inspection one](double/timeout-0.json)
finished at 8,699,998 µs. [Inspection two](double/timeout-1.json)
ran from 13,700,138 through 14,458,849 µs. Both returned challenge
4564211775 and identical receipts. Both console snapshots matched
the terminal serial record. The final launch_to_reply_us field in
this scenario includes the deliberate delay and repeat check. It
does not measure downtime or the first successful recovery.

The offline reader checks the captured status, elapsed time, empty
output, held marker, manager and job bindings. It rejects mutations to
each, including a timestamp before the deadline or at recovery. It
compares both diagnostic snapshots with the same terminal bytes,
requires the inter-read delay and cross-checks the two receipts.
The archives omit local ports and interactive identity output from
role summaries. They support replay under local archive trust.
They cannot reproduce a live SSH connection.

A local client timeout does not simulate a partition or machine failure.
These tests cover completion before reply delivery and an absent target.
They establish neither remote cancellation nor the outcome of a crash
during the claim write. No system image, helper, dispatcher, authority,
or OS timing change was made. No new OS gate or physical installation.

## Regressions and retained failure

The concurrent [control](control/result.json) on CPUs 16–23 failed
after 93.48 s. The PC inspection returned a [retired
job](control/reconciled.json). The subsequent Arm helper rejected an
increase from 140 to 1,644 events, below the required 4,096 at the
second STATUS. The [helper](../../../../tools/management/node.c)
requests a 500 ms delay before that STATUS and checks the six exchanges
before recording a claim. A short run is a fencing event. There is no
measurement here of actual sleep or vCPU scheduling that would explain
this result. It is separate from both earlier SSH deadline failures.

The new Make targets remain opt-in. Host regression passed 716 focused
tests with 195 ignored. The management integration binary passed 13
tests with 11 opted out. Live cases are reported separately. Final
paired replay includes the failed Arm verdict alongside its PC result,
and checks the three successful pairs (observe, cut and double) with
the prior captures. The logs and .rc files retain the intermediate
replays as well.

The [isolated repeat](repeat/result.json) used the same unmodified
discard target on CPUs 16–23. This time the PC client hit its deadline
after 8,033,475 µs. The two diagnostic reads confirmed a retired job
at 8,838,650 and 14,598,203 µs from launch with matching console bytes,
one grant and challenge 6120310691. This is a real timeout without the
injected sleep. It does not locate completion relative to the timeout.
The test preserved failure and stopped before the Arm job. The
earlier short Arm result remains unresolved. The final reader checks
both snapshots even for this failed test. See [complete replay](complete.gz)
and [integration tests](all.gz).
