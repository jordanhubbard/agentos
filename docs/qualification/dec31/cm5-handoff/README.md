# Retain six boards through a confirmed restart

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Operator steps](../../../../tools/cm5-pool/README.md#fenced-checkpoint-handoff) ·
[Predeclared checks](criteria.txt) · [Toolchain](versions)

The previous restart test installed seven grants individually. Interruption
could leave mixed epochs. The [issuer](../../../../xtask/src/cm5_reservation.rs)
now generates one conditional update to the active job, six board holds,
one tenant hold and seven grants. The [confirmed restart](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs)
uses it for a single transition from a fresh v4 job. No release or deletion
is needed between epochs. The old active ID guards against a concurrent
retirement or another transfer winning first. See the [transaction tests](../../../../xtask/src/qualification/quorum/cm5/atomic.rs).

## Observations

[Run log](handoff.gz) and [role logs](receipts/) cover three authenticated
etcd 3.5.16 voters, a Linux host coordinator, three Arm virt TCG workers
and three x86 q35 KVM workers per epoch. Each worker ran Linux. The
test killed the coordinator after 24 CPU and 12 software Vulkan tiles,
reaped all six guests, then transferred a 1,181,104 byte v4 checkpoint
to another local filesystem. Changed, truncated, wrong-profile and
overwrite attempts failed. The restored snapshot matched.

* The [verdicts](receipts/verdicts) show nine deliberate refusals. Absent
  and incorrect source fences, paused quota and changed inventory failed
  before transfer. Replay, source retirement and premature release failed
  afterwards. The source fence remained insufficient even after completion.
  A fresh fence allowed retirement once. Each rejected transaction left
  the full cm5 key and value listing unchanged.
* Five bad worker list configurations spent no new starts. Policy advanced
  from revision 17 to 18. Twelve distinct boots were observed. The
  [replacement](receipts/resume-coordinator.gz) dispatched 1/3/1/3/1/3
  remaining compute tiles with zero retries, verified both 196608-pixel
  maps with zero errors and confirmed all six completions. Crash observation
  to replacement coordinator exit took 21.349 s including negative tests.
  This single elapsed time describes job recovery, not VM downtime.
* The final state retained fourteen starts and a terminal job record.
  All grants and holds were gone. The [CLI checks](cli.gz) compare both
  generated transactions byte for byte with [submitted input](fixture/)
  and reject malformed nested requests before output.

The [fresh allocation regression](fresh.gz) recovered all three voters
with matching keys before fenced release. [Host tests](host.gz) passed,
including 703 focused xtask tests with 188 ignored. The two fleet cases
above ran explicitly.

## Limits

The issuer trusts verified export and import, checksums, inventory and
independent exclusion. The allocation ID binds the checkpoint selection.
Workers consume the existing v4 wire grants without reading that digest.
The same leaf set, job and tenant persist. This path supports one restart.
The lab owns all credentials, uses process reap as its fence and runs
on one host. No physical fencing, board identity, VideoCore, DMA, native
seL4 scheduling, cross-host durability or VM migration claim follows.
No OS gate was run for the host issuer and qualification changes.

## Reproduce

Follow the [fresh pool prerequisites](../cm5-atomic/#reproduce).
Use a private filesystem distinct from /dev/shm and a fresh lab per run.

```sh
set -eu
umask 077
for target in qualification-cm5-fleet-restart-confirm qualification-cm5-fleet-confirm-lists; do
    lab=$(mktemp -d /var/tmp/cm5.XXXXXXXX)
    timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "$target" CM5_LAB="$lab"
done
timeout -k 10 780 taskset -c 16-31 make GUEST_OS=none test-cm5-reserve
timeout -k 10 780 taskset -c 16-31 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
