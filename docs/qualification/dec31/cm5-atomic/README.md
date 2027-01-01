# Atomic admission for one six-board CM5 pool

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent revision](base) · [Tool and input identities](versions) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#reserving-six-boards-atomically)

## Scope

Previously the trusted test issuer installed worker grants in a loop and
wrote the coordinator grant later. Interrupting that sequence could
publish a subset. A one-use start key excludes a competing start under
the same identity and epoch. It does not by itself reserve a board
across identity changes or enforce an aggregate tenant quota.

The [issuer](../../../../xtask/src/cm5_reservation.rs) produces one conditional
transaction containing fifteen writes. A successful commit holds six
distinct inventory identities and one tenant allocation, records the
job and publishes all seven existing v4 grants with the same CRL digest.
There is no automatic lease expiration. The participants consume starts
through the unchanged [client](../../../../tools/cm5-pool/permit.h).
See the [quorum tests](../../../../xtask/src/qualification/quorum/cm5/atomic.rs)
and [integration](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs).

This is an opt-in trusted Linux issuer for a fresh job. There is no
automatic selection, certificate discovery, worker replacement,
checkpoint resume or partial CPU/GPU sharing in this profile. Only
the confirm-lists fixture adopts this path. Other harnesses have their
own disposable quorums. The two-slot VM placement service is unchanged.
The test board IDs are synthetic. No real CM5, physical fencing, DMA,
native seL4 enforcement, VideoCore or bare-metal acceptance follows.

## Execution

The host ran three local etcd 3.5.16 voters with client certificates
and RBAC. Six Linux QEMU guests each used four vCPUs. Slots 0, 2 and 4
used Arm virt TCG. Slots 1, 3 and 5 used x86 q35 KVM. The coordinator
ran on the host. Every live map required all six slots to contribute
and 24 tiles to verify without retry. Software Vulkan used lavapipe.

* [Pilot](pilot.gz) used the disposable admin for issuance and fence
  assertions. Its public [request](fixture/reservation.json) and transaction
  inputs are the byte-for-byte CLI test fixtures.
* [Scoped run](scoped.gz) separated issuer and fencer certificates,
  added five denied writes and challenged the same board under a
  replacement certificate. The administrator provisions inventory,
  quotas, roles and ACLs. The trusted test process owns all credentials.
* [Unchanged v4 regression](regression.gz) ran the independent
  confirmation profile without atomic reservations.

The [final run](recovery.gz) includes all three voter crashes. See the
[16 verdicts](receipts/verdicts), [exact requests and replies](receipts/),
[coordinator](receipts/coordinator.gz) and individual console logs.
Only disposable public identifiers and receipts are included. The
private data directories, certificates, keys and guest images stay out
of the archive.

| Observation | Result |
| --- | --- |
| Missing inventory or unapproved tenant | No state change |
| Two launched contenders for the same boards | One winner, seven grants and six board holds |
| Different inventory, same occupied tenant | Refused with unchanged state |
| New leaf and free tenant, one occupied board | Refused with unchanged state |
| Cancellation | Only the unstarted winner could cancel. Reissue refused |
| Worker execution | Six distinct boots and six finish confirmations |
| CPU tiles by slot | 3, 5, 3, 5, 3, 5 |
| Software compute tiles by slot | 2, 6, 2, 6, 2, 6 |
| Integrity | Both 196,608-pixel fields verified with zero errors |
| Voter recovery | Term 2 to 3, all member identities retained, same pool keys and values |
| Cancellation after start, missing or mismatched fence | All refused |
| Matching fence after local teardown | Zero active grants or board holds, seven starts retained, second retirement refused |

The two contender clients launched before either result was collected.
There is no claim that their transactions reached the leader at the
same instant. The issuer could not write the job fence or coordinator
start. The fencer and coordinator could not write the coordinator grant.
A worker could not write its board hold. These denials do not constrain
a compromised administrator. After guest and coordinator exit the lab
killed and reaped each voter, starting with the leader, then reused
the three original data directories. A new election and exact namespace
readback preceded the fence tests. This covers process loss on one
host with storage intact. No power-loss durability claim.

[CLI and input tests](cli.gz) and [make test-host](host.gz) passed
with 703 focused tests and 188 ignored. The dedicated live test ran
separately. The [earlier CLI](cli-before-recovery.gz) and [host](host-before-recovery.gz)
passes predate the voter crash extension. This change concerns the
trusted host issuer and qualification code. No OS gate was run.

## Reproduce

Use the [mixed-fleet setup](../../dec28/cm5-worker-fleet/#reproduce)
and [x86 kernel](../../dec28/cm5-worker-race/#run), Arm cross compiler,
Vulkan sysroots and SPIR-V tools. Export CM5_ARM_CTL, CM5_ARM_SYSROOT,
CM5_ARM_CC, LD_LIBRARY_PATH and CM5_RACE_KERNEL as in those instructions.
On this Ubuntu host etcd-client and etcd-server 3.5.16-10 were extracted
with dpkg-deb into a private directory and its usr/bin prepended to PATH.
Use KVM access and a host with the recorded CPU sets. Use private fresh
labs. Never reuse the test certificates.

```sh
set -eu
umask 077
make GUEST_OS=none test-cm5-reserve
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
for target in qualification-cm5-fleet-confirm-lists qualification-cm5-fleet-confirm; do
    lab=$(mktemp -d)
    timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "$target" CM5_LAB="$lab"
done
```

To compare the final reservation transaction locally without contacting
any voter, run from the repository root after building the CLI.

```sh
dir=docs/qualification/dec31/cm5-atomic/receipts
tmp=$(mktemp -d)
_build/cargo/debug/agentos-cm5-reserve reserve <"$dir/reservation.json" >"$tmp/request"
gzip -dc "$dir/reserve.txn.gz" >"$tmp/expected"
cmp "$tmp/request" "$tmp/expected"
```
