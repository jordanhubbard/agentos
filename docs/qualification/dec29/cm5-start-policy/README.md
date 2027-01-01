# Pin coordinator revocation policy to one quorum start

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools and binaries](versions) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#pin-the-signed-list-at-coordinator-admission) ·
[Trust assumptions](../../../TCB.md)

A job checkpoint and the external policy directory have independent
lifetimes. A trusted operator may recover an older policy directory
together with its matching, still valid signed certificate revocation
list. The local revision comparison alone accepts that pair. The issuer
can now require the exact authenticated list at coordinator startup.
The coordinator compares its digest as part of the existing grant value
in the same etcd transaction that checks the start key and creates
the nonce. The local selector cannot supply a digest. No additional
credential, network round trip, shared mount or worker permission is
needed.

## Exercise

The [live harness](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs)
uses three local etcd voters with mutual TLS, six Linux guests on one
host (three Arm virt TCG, three x86 q35 KVM), and software Vulkan. The
[initial grant](policy/initial/coordinator.txt) uses list 17. After 24
CPU tiles and 12 compute tiles it kills the coordinator before the
last credit, reaps the six guests and moves the job data to a different
filesystem using the [offline CLI](../cm5-checkpoint-stream/).
The supervisor provisions a replacement policy directory separately
from the job stream. The source copy remains at revision 17.

The issuer grants a new epoch for the digest of signed list 18.
Every refusal below precedes any listener announcement and exits 2.
After each refusal the harness reads the start key and grant through
the root test client. The start key must be absent and the grant record,
including modification revision, must be unchanged.

| Challenge | Evidence | Rejection |
| --- | --- | --- |
| Missing policy record | [resume](policy/resume/missing.txt) | Local recovery |
| Valid list 18 with different bytes and same issuer | [resume](policy/resume/conflict.txt) | Grant compare |
| Valid list 17 on a matching recovered floor | [resume](policy/resume/stale.txt) | Grant compare |
| Extra selector byte | [new](policy/initial/malformed.txt), [resume](policy/resume/malformed.txt) | Local parser |
| Selector removed | [new](policy/initial/downgrade.txt), [resume](policy/resume/downgrade.txt) | Grant compare |

A newer authenticated policy can advance the local floor before the
transaction. The conflicting contender therefore uses a separate copy.
Its local record must match the conflicting list 18. The winning
copy must still contain 17 immediately before authorized startup.
The [replacement coordinator](policy/resume/coordinator.txt) and all
six replacement workers applied 18 on both maps. They dispatched
exactly 12 remaining offsets, verified both 196,608-pixel results with
zero errors, and reported zero retries. Both spent permits failed.
Compare [initial](policy/initial/checkpoint.json) and
[final](policy/resume/checkpoint.json) hashes and start revisions.

The [first run](first.gz) passed before the grant metadata and
independent downgrade directory checks. The [final run](restart-policy-final.gz)
took 8,877 ms from detected crash to coordinator exit, including the
negative tests and remaining computation. The destination was volatile
tmpfs. This is a controlled restart with trusted fencing. Remote storage,
physical GPUs, native seL4 protection, live VM migration, hostile
holders of credentials and rollback of the issuer remain outside this
result. The receipt replay checks log consistency. The live test is
required to exercise authentication and transactions.

## Reproduction

Follow the [mixed fleet prerequisites](../../dec28/cm5-fleet-vulkan/#run)
and [transfer setup](../cm5-checkpoint-stream/). Use a private host
with KVM, a writable /dev/shm on a separate filesystem and fresh
directories. Run only one fixed job fixture per network namespace.
Keep test credentials and initramfs images private.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in restart-policy restart-transfer restart-damage confirm; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-jobs CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## Regression results

[Legacy transfer](restart-transfer-final.gz), [damaged checkpoint](restart-damage-final.gz),
[confirmed completion](confirm-final.gz) and [18 job checks](jobs.gz)
passed. The [quorum suite](quorum.gz) verified nine new and nine
restored maps in each legacy mode and denied the two-voter outage.
The [worker](worker-selector.txt) rejected the coordinator-only
selector before connecting or consuming its permit. The [host suite](host.gz)
passed including 656 library tests with 123 ignored. The hardware
and full OS gates were outside this Linux-only change.
