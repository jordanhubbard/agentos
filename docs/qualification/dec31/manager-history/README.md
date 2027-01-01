# Recover completed management jobs after losing both managers

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Environment](versions)

## Operator contract

Follow the [paired management setup](../pc-reconcile/#reproduction)
and the [recovery instructions](../../runbook.md). For Linux operators
with a trusted local filesystem and procfs, set MGMT_JOURNAL to an
absolute private directory before dispatch. Leave it unset to retain
the existing workflow. Save the MGMT_MANAGER and MGMT_REQUEST pair
from stderr. Use a fresh random ID per job. All dispatchers sharing
the directory reserve IDs across both architectures.

After inventory validation and before sending a job, the dispatcher
publishes `ID.intent` exclusively. After validating the remote reply,
it publishes `ID.done` before printing. Each publication syncs the
temporary file, installs without replacement and syncs the directory.
The record includes the original boot, job, request and format version.
The reader requires canonical JSON and checks the SHA-256, binding and
typed receipt. Live reconciliation with journaling enabled can finish
an existing reservation or confirm an identical result. No completion
means unknown, including when a command failed before reaching the
target. A new process can inspect completed results without pool access.

```sh
# Export the original MGMT_JOURNAL, MGMT_MANAGER and MGMT_REQUEST.
unset MGMT_POOL
make GUEST_OS=none management-history-pc  # PC99 survivor
# For an Arm progress job use that job's original identifiers.
make GUEST_OS=none management-history-arm
```

This opt-in history trusts the operator and local storage. It supplies
no proof of current ownership, fencing or exactly-once execution. No
manager recovery is possible from intent alone after losing the only
remote receipt. Host power failure, controller reboot, disk durability
and tampering by the owner remain outside this test.

## Reproduction

Use the [same inputs and host prerequisites](../arm-reconcile/#reproduce).
Each deployment runs two KVM management environments with pinned loopback
SSH, a Q35 EPYC-Milan-v2 TCG target and an Arm virt TCG target. Use
private scratch on a host with KVM. The installed runs overlapped.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
make GUEST_OS=none test-management-place
MGMT_RESULT="$out/recovery" timeout -k 15 800 taskset -c 0-7 make GUEST_OS=none qualification-management-history
MGMT_RESULT="$out/baseline" timeout -k 15 800 taskset -c 8-15 make GUEST_OS=none qualification-management-pc
make GUEST_OS=none qualification-management-pc-replay
make test-host
```

## Evidence

The [first pilot](first.gz) used discarded stdout and path-based
publication. It failed after the Arm restart. The [timeout and refusal](first/arm-runtime-restart/control-loss.json)
were recorded, but the reader returned OS error 11 without recording a
complete late frame. The previously introduced reader-ready acknowledgement
alone did not eliminate this intermittent failure. Its cause remains
unknown. This pilot never reached both offline queries.

The next [journal](full.gz) and [ordinary](ordinary.gz) installations
both refused Arm progress. Neither reported the failing predicate.
The [failed request](full/result.json) left intent only. Its
[offline lookup](unconfirmed.gz) exited with Make status 2 and
`completion unconfirmed`. No evidence supports attributing either
failure to a specific counter, scheduling or journal behavior.

The [manager helper](../../../../tools/management/node.c) now distinguishes
an invalid state, foreign counters, regression, unstable stopped counters,
flat progress and insufficient progress. Failed final validation reports
the reason and the two worker counts to the administrator on stderr.
It still withholds the receipt, leaves the guard set and never retries.
The requested half second, six commands, monotonicity, retirement and
4096 minimum are unchanged. [Component](node.gz) and [Clang with
ASan and UBSan](sanitized.gz) checks included injected rejections and
exact clean output. [Seven dispatcher tests](updated.gz) include concurrent
reservation, descriptor-bound publication across rename, changed valid
JSON, a recomputed envelope around invalid calls, FIFO and symlink refusal.

The installed journal scenario redirects the real dispatcher stdout to
`/dev/full`, requires an output error after each recorded completion
and rejects duplicate submissions. A second ID per job is refused by
the occupied manager. It stays reserved and cannot produce history.
The tests independently inspect both original claims over SSH and check
the PC serial and Arm sequence 7 witnesses. After revocation and the
usual target checks, the harness kills and waits for its own management
QEMUs, removes the installation scratch directory and runs fresh local
queries without MGMT_POOL. It compares results to the live observations
and refuses stale boot IDs. This models manager loss after receipt capture,
with a surviving operator filesystem.

The [repeat](repeat.gz) began before the C diagnostic edit and overlaps
the change, so it is supporting evidence only. Both managers were killed
with signal 9. The [PC](repeat/pc99-history.json) recorded 32 calls.
[Arm](repeat/arm-history.json) advanced from 955 to 10919 and stopped
at [11399, 0, 11402, 0]. Both the direct historical queries and the
[PC](lookup-pc.gz) and [Arm](lookup-arm.gz) Make wrappers returned
matching receipts. The installed test took 108.39 seconds.

The final [recovery run](recovery.gz) with the diagnostic manager
took 110.09 seconds. The [PC manager](recovery/pc-runtime.exit) and
[Arm manager](recovery/arm-runtime.exit) exited by signal 9.
[PC history](recovery/pc99-history.json) reports 32 calls and challenge
4599287258. [Arm history](recovery/arm-history.json) records progress
from 415 to 9083, with [9373, 0, 9377, 0] at retirement. The
[installed pair](recovery/result.json) retained both image pins and
removed scratch. The successful runs include the complete late STATUS
and do not erase the pilot failure.

The simultaneous [ordinary control](control/result.json) on CPUs 16–23
failed at 3792 after starting at 61. This is 304 below the required
minimum. Those CPUs have a different [host topology](topology) and
reported maximum clock from CPUs 0–7 and 8–15. These are shared CPU
sets without exclusive reservations. Neither affinity nor load is a
proven explanation. The earlier two unclassified refusals stay unclassified.

The [ordinary repeat](baseline.gz) on 8–15 passed in 106.19 seconds
with [114 to 7553](baseline/arm-reconciled.json) and unchanged limits.
These timings cover installed test execution excluding Make prerequisites.
[Replay](replay.gz) passed 12 archived pairs including both journal
recoveries and separately confirmed refusal of the incomplete Arm
record. Replay copies archived entries into a private directory and
cannot authenticate the archive independently. The test harness reuses
fixed IDs in separate disposable directories only.

[Host checks](final-host.gz) passed with 684 focused tests and 174
ignored. [Final sources](sources.sha256) include the offline replay
additions. No seL4 target code changed. No new OS gate, bare-metal
test, physical media write or release qualification is claimed.
