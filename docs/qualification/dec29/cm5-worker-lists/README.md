# Bind two worker policy snapshots to a one-use grant

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Toolchain](versions) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#pin-both-worker-lists) ·
[Trust model](../../../TCB.md)

## Scope

The [coordinator check](../cm5-start-policy/) protects the issuer's
choice of signed revocation list on coordinator restart. A worker
independently restores an operator list and the latest list delivered
by the coordinator. Both may still have valid signatures after a disk
rollback. A single revision cannot distinguish two valid lists issued
at the same number.

The [worker](../../../../tools/cm5-pool/network.c) authenticates both
lists before admission. When the local grant ends in a space followed
by `lists` and LF, the [transaction](../../../../tools/cm5-pool/permit.h)
compares their exact SHA-256 digests in operator then delivered order.
The issuer controls the complete value. The comparison and creation
of the start nonce are one transaction. No additional credential or
network round trip is required. Only workers with an enrolled job and
coordinator can use this selector. Each job still needs trustworthy
issuer history, scoped mTLS credentials, independent fencing and an
honest worker supervisor. Per-map updates remain mandatory.

## Recovery with wire v3

The [test](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs)
runs three etcd voters and independent Linux QEMU kernels on one host.
The original six guests use revision 17 for both lists. The supervisor
reaps them after a coordinator crash with 36 durable tiles. It transfers
the job to tmpfs and issues fresh grants requiring operator list 17
and delivered list 18. The coordinator also needs an exact revision
18 digest. The test provisions the new worker disks from trusted lab
inputs. It does not replicate worker disks automatically.

| Denied guest | Architecture | Operator / delivered | Challenge |
| --- | --- | --- | --- |
| [Slot 0](lists/resume/old-local.txt) | Arm | 16 / 18 | Older operator state |
| [Slot 1](lists/resume/old-received.txt) | x86 | 17 / 17 | Older delivered state |
| [Slot 2](lists/resume/conflict-received.txt) | Arm | 17 / 18 | Different valid delivered list |
| [Slot 3](lists/resume/no-selector.txt) | x86 | 17 / 18 | Selector removed |
| [Slot 4](lists/resume/conflict-local.txt) | Arm | 17 / 18 | Different valid operator list |
| [Slot 1 replay](lists/resume/spent-worker.txt) | x86 | 17 / 18 | Matching grant already consumed |

All five initial denials preserved the grant records and left their
start keys absent. Each subsequent authorized worker consumed its own
grant. The replay preserved all seven start records for that epoch.
QEMU guest forwarding opens a host socket at boot. The harness checked
that the socket closed with zero job bytes. It also required exit 2, the expected refusal
and absence of start, device probe, shader and dispatch markers. A
spent start has its own reason, which also tests handling the longer
etcd failure reply. Only voter traffic is needed for admission.

The [first run](first.gz) preceded the slot 4 challenge. In the
[final run](restart-lists-final.gz) 18 distinct boots included the
six denied guests. The [replacement coordinator](lists/resume/coordinator.txt)
restored all 24 CPU and 12 software Vulkan tiles. Its six workers
computed the remaining 12 offsets once each, without retries. Both
196,608-pixel results verified with zero errors. The 20,478 ms from
crash detection to normal coordinator exit includes deliberate denied
boots and remaining work. It is not a live migration pause measurement.
Compare the [original](lists/initial/checkpoint.json) and
[restored](lists/resume/checkpoint.json) manifests.

## Confirmed completion with wire v4

The [separate v4 run](confirm-lists.gz) required pinned coordinator and
worker grants at enrollment, using list 17 for all three inputs. All
six guests were admitted. All 24 software Vulkan dispatches matched
credits. The [coordinator](confirmed/coordinator.txt) reported a
completion mask of 63 with no unconfirmed slots. This checks successful
enrollment and completion. The conflicting lists and rollback tests
above ran on v3 only.

## Reproduction

Use the [mixed lab](../../dec28/cm5-fleet-vulkan/#run) on Linux with
the [transfer requirements](../cm5-checkpoint-stream/) and private
disposable directories. Run the fixed job fixtures sequentially.
Keep keys and guest images out of the evidence tree.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in restart-lists restart-policy confirm confirm-lists; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-jobs CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib archived_fleet_restart
cargo fmt -p xtask -- --check
```

The offline test compares worker and coordinator traces, hashes and
dispatch counts. It challenges the denial reader with the wrong reason
and a spurious device probe. Only the live lab checks the transaction
and transport. No physical GPU, hardware isolation, multi-host fencing
or native seL4 assurance follows from hosted software Vulkan.

## Regressions

[Coordinator-only policy](restart-policy-final.gz), [ordinary confirmed
completion](confirm-final.gz), [job checks](jobs.gz), [receipt replay](archive.gz)
and the [host suite](host.gz) passed. The latter includes 656 library
passes and 125 ignored tests. The [quorum test](quorum.gz) rejected
the selector on an [unscoped worker](unscoped.txt), verified nine new
and nine restored maps in both legacy modes, and refused starts after
two voters were stopped. No full OS gate was run for this Linux change.
