# Reconcile a PC99 submission through its original SSH manager

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Host and inputs](versions)

## Operator procedure

This applies only to the opt-in [PC99 admission image](../pc-admission/)
and matching updated pc-runtime management initrd. Install the new
dispatcher and helper together. The private helper now requires
`submit REQUEST` or `inspect REQUEST`. The CLI adds a request field
to the PC receipt. The Arm interface is unchanged.

1. Set MGMT_POOL to the [pinned inventory](../arm-placement/#operator-contract)
   of private loopback managers. Record the boot ID and use a fresh
   32-digit lowercase hexadecimal MGMT_REQUEST for each new job.
   If omitted on submission the dispatcher draws 16 bytes from
   /dev/urandom. Retain stderr alongside stdout in a private directory.
2. Run `make GUEST_OS=none management-place-pc` once. Before sending
   the command the dispatcher reports MGMT_MANAGER and MGMT_REQUEST
   on stderr. Save the original pair even when the reply is lost.
3. For uncertainty, fence the workload against further dispatch. Set
   MGMT_MANAGER and MGMT_REQUEST to that exact pair. Keep the enrolled
   host pin and boot ID. Run `make GUEST_OS=none management-reconcile-pc`.
   This reads only the named manager. Other entries must remain
   syntactically valid but are not contacted. The returned members
   field is inventory size. It cannot establish current quorum.
4. Require a pc99-reconcile receipt for the original request, manager,
   challenge, 32 calls and retirement. Cross-check the terminal serial
   log. A failed read leaves the outcome unknown. The inspection can
   be repeated. Do not resubmit, clear a claim, redirect to a new
   manager or infer absence from a timeout. Escalate to the operator
   for independent console and fencing checks if evidence is lost.

The [dispatcher](../../../../xtask/src/bin/agentos-place.rs) checks the
boot and role on pinned SSH, including in the helper session. The
[helper](../../../../tools/management/pc.c) creates an exclusive claim
before waiting for a prompt. It records the request ID and the 16 hex
digits of the target challenge only after sending the frame to the
local FIFO. A crash between sending and recording leaves an empty
claim. This deliberately prevents a second grant or positive recovery
from incomplete evidence. Inspection never opens the request FIFO.
It requires an exact regular claim and a fresh snapshot with matching
challenge, ordered service and fault checks, teardown and final park.

The ID correlates operations. It confers no authority and is not sent
to the target. This relies on exclusive control of the console link
and trustworthy management root, capture files and dispatcher. The
claim is volatile and does not survive manager reboot. A repeatable
terminal observation cannot prove who transmitted a frame on a shared
link, continued target liveness, physical fencing or exactly-once
execution across machines.

## Reproduction

Use the [PC admission prerequisites](../pc-admission/#reproduction)
including the pinned PC99_ADMIT_DISK, MGMT_DEPS, MGMT_ARM and
GNU_EFI_SOURCE. Both deployments use private regular files and
temporary keys. The managers use Linux under KVM and loopback SSH.
The EFI-installed targets use Arm virt and Q35 EPYC-Milan-v2 under
TCG. No physical disk argument. Allow a fresh output directory for
each scenario and enough space for the installation scratch disks.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
make GUEST_OS=none test-management-pc test-management-node test-management-place
make GUEST_OS=none test-management-pc CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all"
MGMT_RESULT="$out/discard" timeout -k 15 800 taskset -c 8-15 make GUEST_OS=none qualification-management-pc-reconcile
MGMT_RESULT="$out/ordinary" timeout -k 15 800 taskset -c 16-23 make GUEST_OS=none qualification-management-pc
make GUEST_OS=none qualification-management-pc-replay
taskset -c 24-29 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The replay uses the checked-in captures. The two live runs overlapped
on a shared host. The [test](../../../../xtask/tests/management/installed_pc.rs)
checks each fresh installation before its private scratch files are
removed. The destructive claim truncation is confined to the disposable
pc-runtime guest after both successful reads.

## Results

| Case | Live test seconds | Prompt challenge | Terminal evidence |
|---|---:|---:|---|
| [Discarded](discard.gz) | 103.61 | 4698668713 | [Read-only recovery](discard/reconciled.json) |
| [Ordinary](ordinary.gz) | 112.87 | 6275622293 | [Submission](ordinary/pc.json) and [inspection](ordinary/reconciled.json) |

In the discarded run the pinned SSH session invoked the real submit
helper and sent its stdout to /dev/null. The test verified an empty
reply and a successful process exit, then obtained the challenge
through inspection. This models lost receipt data after successful
execution. It does not inject a network partition, crash the manager,
or assert that the command always succeeds after a broken connection.

Both runs refused queries before submission, for the Arm role, with a
stale PC boot and with the wrong request. A stale unrelated inventory
entry did not block reading the named manager. Each run checked the
terminal console against the receipt and found the same bytes after
repeated inspection. The duplicate submission failed. In the discarded
run, truncating the claim then prevented inspection and still blocked
resubmission. Both Arm jobs and their restart audits passed, the PC SSH
key was revoked, installed disk identities were retained and scratch
cleanup was confirmed in [both](discard/result.json) [results](ordinary/result.json).

[Component checks](component.gz) included all 48 truncated lengths,
an oversized claim and wrong ID, invalid and zero challenges, plus
Clang address and undefined behavior sanitizers on the C helper tests.
[Offline replay](replay.gz) accepted both runs and three earlier pairs.
It checks new request and operation fields, rejects mismatched IDs and
discard flags, and retains grant, counter, manager and restart checks.
The replay uses trusted local archives and cannot reproduce SSH.
[Final host tests](final-host.gz) passed including 684 focused tests,
174 ignored. The changes concern the external manager, dispatcher and
tests. Target images and the seL4 runtime are unchanged. No fresh OS
gate, hardware test or physical isolation claim.
