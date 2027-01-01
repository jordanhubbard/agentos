# Place a diagnostic progress job on an installed Arm runtime

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [Base](base) ·
[Host dispatcher](../../../../xtask/src/bin/agentos-place.rs) ·
[Manager helper](../../../../tools/management/node.c) ·
[Live test](../../../../xtask/tests/management/installed_pair.rs)

## Operator contract

The supported job is `arm-progress`, the preinstalled first Arm worker.
It exercises the local service and reports progress and denial counters.
It cannot accept arbitrary executables. PC99 has no admission channel
and can only participate in the membership check. Use a trusted Linux
lab host, private loopback connections to dedicated SSH managers and
one operator. Require fresh, independently identified target boots,
unused Arm sequence numbers, and a verified image and console before
submitting. No credentials or network listener are added to either disk.

Set MGMT_POOL to an ordered JSON array of one to sixteen enrolled
managers. For each member provide the integer loopback SSH port, expected
Linux manager boot ID, absolute private identity path and a dedicated
known_hosts path pinned to the enrolled host key for that port. Obtain
the ID with `cat /proc/sys/kernel/random/boot_id` through the already
pinned SSH session. Paths may contain ASCII alphanumerics, slash,
period, underscore and hyphen. Example structure with dummy values:

```json
[{"port":2201,"boot":"b34fe602-e6bc-42e3-89f6-ae034234d459","identity":"/private/pc.key","known_hosts":"/private/pc.pin"},
 {"port":2202,"boot":"dbdda223-e787-427c-b040-fd1d57d81472","identity":"/private/arm.key","known_hosts":"/private/arm.pin"}]
```

Use `make management-place` once. The dispatcher checks every member
even after finding an Arm runtime. A missing, stale, unrecognized or
unauthenticated member aborts the operation. Duplicate ports or boot
IDs are rejected. The first Arm runtime in inventory order is selected.
The dispatch connection checks its boot and role again before invoking
the fixed command. A claimed or unavailable slot fails the submission.
There is no automatic retry, alternate placement or load balancing.
The SSH timeout applies per connection.

The helper locks the control port across STATUS, START, two progress
samples separated by a requested half second, STOP and final STATUS.
It checks initial idle state, sequence, epochs, the worker slot, monotone
counters, at least 4096 progress events, no second worker activity
and identical stopped counters. It waits until after retirement to
print the receipt. The ten-second helper alarm limits the local attempt.
An error, death or timeout can leave a worker active. Treat missing
confirmation as uncertain execution. Follow the [recovery procedure](../../runbook.md#ssh-during-installation-and-after-boot).

The exclusive /run/progress.claim file is consumed before opening the
control port. It outlives a target restart under the same manager.
The guard is volatile and root can bypass it. This is a per-manager
one-shot operation. It cannot provide cluster-wide ownership, exactly-once
execution, storage fencing or protection against a hostile administrator.

## Reproduce on private QEMU storage

Use the [paired install setup](../installed-pair/) for MGMT_DEPS,
MGMT_WRITER, MGMT_ARM, GNU_EFI_SOURCE and toolchain. Use KVM for the
two Linux managers. Arm virt and PC99 are separate TCG targets.
The paired test generates a private inventory and invokes the built
agentos-place binary. The test first proves PC99 boot and pauses that
target while its independent manager remains reachable. Neither operator
keys nor SSH ports are needed to replay the committed records.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
make GUEST_OS=none test-management-node test-management-place
MGMT_RESULT="$out/paired" make GUEST_OS=none qualification-installed-pair
MGMT_RESULT="$out/management" make GUEST_OS=none qualification-management
cargo test --locked --offline -p xtask --bin agentos-place --test management
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The C component test uses a socket pair to verify all six request
frames, success at the progress threshold, stale initial state, flat
progress, counter regression, activity by the other worker, post-stop
changes and insufficient progress. The live test uses the actual virtual
UART. Result sequence 6 is a final STATUS in the placed path. The
harness tries a stale command with that sequence, requires zero state
disclosure, verifies the stopped counters again at sequence 7 and then
runs the second worker. On restart and in the independent four-role
test, the original raw sequence still checks invalid-epoch admission,
progress, eviction and the second worker's cross-write fault.

## Live results

| Run | First sample | Second sample | Stopped | Worker 1 denials at stop |
|---|---:|---:|---:|---:|
| [First](first/placement.json) | 390 | 7074 | 7188 | 7192 |
| [Final](final/placement.json) | 416 | 6882 | 7045 | 7049 |

These diagnostic worker counters do not measure job
throughput. Both runs rejected a PC-only inventory and
an eligible Arm member followed by a stale PC manager. The valid
inventory listed PC first. Each run refused a second submission
after the claim. The final run also refused a wrong client key and
substituted host pin through the dispatcher itself. Only the test
intentionally submits twice.

The [first build](live.sha256) used the same helper and placement CLI
as the [final build](final-live.sha256). The final harness added both
credential refusals and moved its Arm payload marker check before
calling the ready handler. [Versions](versions) identify the lab.
The [wire test](wire.gz) was added after the first launch. The offline
placement replay and its Make rule were added after the final launch.

Recheck both saved runs with
`make GUEST_OS=none qualification-placement-replay`. The reader correlates
the selected manager with Arm restart history, checks console archives
and binds the returned stop counters to the subsequent sequence 7
reply. It rejects substitution of the PC manager and a changed counter.
Archive replay assumes trusted capture and cannot prove live processes.

The [first](first.gz) and [final](final.gz) paired tests passed in
137.21 and 142.02 seconds. The [four-role regression](management.gz)
passed both tests in 154.32 seconds. [Host](host-final.gz) passed
including 682 focused tests with 171 ignored. After adding offline
replay, the [placement replay](replay.gz) and [component suite](component-final.gz)
passed with two CLI and ten management tests, four VM cases ignored
by the component invocation. The live paired and four-role commands
above selected their respective VM cases separately. No native OS
change, new OS gate, general scheduler or physical test is claimed.
