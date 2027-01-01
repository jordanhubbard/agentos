# Reconcile a six-board allocation before launch

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent](base) · [Toolchain](versions) ·
[Operator steps](../../../../tools/cm5-pool/README.md#check-an-uncertain-reservation-before-any-start)

## Test boundary

The [quorum harness](../../../../xtask/src/qualification/quorum/cm5/atomic.rs)
waits for successful etcdctl process exit but does not read the original
[reserve](restart/reserve.log) or [handoff](restart/resume-job.log)
verdict before proceeding. The logs remain available for independent
audit. This exercises loss of the verdict at the caller. No network
partition or client timeout was injected. Either transaction verdict
can exit zero.

The [issuer](../../../../xtask/src/cm5_reservation.rs) now builds one
read-only transaction for each case. Both branches get the same job.
The harness requires a complete success reply for the exact allocation
and compares all cm5 keys and values before and after each inspection.
It exercises three local authenticated etcd 3.5.16 voters with RBAC,
a host coordinator and three Arm virt TCG and three x86 q35 KVM Linux
workers per stage. The lab controls all roles and simulates board IDs.
These results do not establish physical fencing, hardware identity,
VideoCore, DMA or native seL4 isolation.

## Observed results

* [First trial](pilot.gz) failed on the [blank line](pilot/inspect.log)
  after SUCCESS. The corrected test requires that line and the exact
  trailing newline. [CLI pilot](cli-before.gz) failed due to a temporary
  reply filename collision between test cases. Separate files fixed it.
* [Restart](restart-confirm.gz) passed in 42.51 seconds. Pre-reservation
  and pre-transfer reads failed as expected. The [unstarted job](restart/inspect.log)
  passed. [Pausing quota](restart/inspect-paused.log) retained the same
  job value with FAILURE. Restoring quota restored success. After the
  fenced handoff, [inspection](restart/inspect-resumed.log) passed while
  a changed checkpoint and rotated board enrollment each failed.
  Restored inventory passed. The same query failed after starts.
  The [replacement coordinator](restart/resume-coordinator.gz) recovered
  24 CPU and 12 compute tiles, dispatched the remaining 12 across all six
  workers with zero retries and verified both 196608-pixel maps. Crash
  observation to replacement exit took 21.886 seconds including negative
  tests. Retirement retained 14 starts and removed the holds.
* [Fresh job](confirm-lists.gz) passed in 19.17 seconds. All six workers
  contributed to each map, with zero retries. Inspection correctly
  refused the started allocation. All three voters recovered with
  unchanged key values before retirement. Seven starts remained.
* [CLI regression](cli-final.gz) and [compressed fixture replay](archived.gz)
  passed one library test and five CLI tests. Generated queries match
  the submitted bytes. The checker refused wrong jobs, crossed epochs,
  failure verdicts, symlinks and missing or extra bytes. The CLI checks
  were added separately from the live transaction harness. A copied old
  success can pass. The operator must preserve the association between
  the fresh authenticated invocation, its query and the captured reply.
  [Host suite](host.log.gz) passed with 709 focused tests and 191 ignored.
  Only fixture compression and the associated test reader changed after
  the host run. No guest or target runtime changed.

## Reproduce

Follow the [fresh fleet prerequisites](../cm5-atomic/#reproduce).
The checkpoint filesystem must differ from /dev/shm. Use fresh private
directories, isolated loopback and the listed CPU sets on a suitable host.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
for target in restart-confirm confirm-lists; do
    lab=$(mktemp -d)
    timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
        "qualification-cm5-fleet-$target" CM5_LAB="$lab"
done
make GUEST_OS=none test-cm5-reserve
timeout -k 10 780 taskset -c 24-31 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
