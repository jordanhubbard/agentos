# Cross-check Arm worker progress against the private service

[Criteria](criteria.txt) · [Base](base) · [Environment](versions) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [old C test](https://github.com/jordanhubbard/agentos/blob/a9466702f90b95ad4e96010944858a1024ca5cdd/tools/management/test_node.c#L287)
accepted 4096 completions with no service refusals. The placement client
accepted equal counts. Both tests [passed before the change](before.gz).
Those fixtures expose a missing consistency check. No evidence of that
failure was found in the reviewed QEMU records.

## Contract and limits

In the [first worker](../../../../boards/rpi5/admission.c#L237-L254),
STOP, STATUS and malformed REPLACE each draw a refusal before the loop.
Valid REPLACE exchanges do not contribute. Each loop then requires a
refused STATUS before publishing a completion. The [private service](../../../../boards/rpi5/admission.c#L13-L36)
counts the denial before replying. On this single-vCPU target the
higher-priority manager samples both pages without the worker intervening.
At zero work, zero through four denials are possible. At positive work
there must be three or four more denials than published completions.
The fourth covers an in-flight reply or publication. The job cannot
reach counter saturation in its measurement window.

The [Linux helper](../../../../tools/management/node.c#L124)
checks all six frames during submission and reinspection, including
when validating a short record. Inconsistent service counts cannot
be a successful claim or support recovery as a mere timing miss.
The [Rust rule](../../../../xtask/src/arm_progress.rs) serves the
[controller](../../../../xtask/src/bin/agentos-place.rs), journal,
paired tests and [UART replay](../../../../xtask/tests/management/arm_frames.rs).
Summary receipts only expose the full set of counters at STOP.
Their format is unchanged. Inconsistent historical summaries now
fail validation. Retain such records for investigation.

The third-to-fourth sample must increase and the **fourth reading**
must reach 4096. A third reading of 4095 followed by 4096 can pass.
The 500 ms wait, CPU budget, target images, STOP stability and foreign
counter checks are unchanged. This workload-specific check cannot
establish authenticity against a dishonest manager, worker or forged
coherent transcript. Revisit it before changing worker setup, concurrency
or the service protocol.

## Evidence

* [Pinned frames](frames.sha256) cover all 134 files named control.tx
  under docs/qualification with exactly 234 bytes in the base checkout.
  [C](node-final.gz) and [Rust](replay.gz) both saw 48 short and 86
  at or above the floor. Every copy with the denial counts zeroed and
  checksums recomputed was rejected. Counts refer to files, which may
  include repeated trials. [Summary scan](receipts.tsv.gz) lists 463
  matching JSON records, including duplicates, with columns for path,
  stopped work, service denials and difference. 246 had difference three
  and 217 had four.
* [Placement tests](components.gz) passed 15. The [management suite](final.gz)
  passed 87 with 107 ignored. [Host checks](host.log.gz) passed including
  767 focused xtask tests with 219 ignored. The final C archive test and
  exact Rust archive totals were rerun separately after test-only edits.
* A [fresh paired install](install.gz) with the changed manager and
  controller passed in QEMU. The [result](result.json) covers saved
  PC99 and Arm virt admission disks. [Placement](placement.json),
  [reconciliation](arm-reconciled.json) and [offline history](arm-history.json)
  agreed on 416 to 10615, stopped at 11325 with 11329 denials. Saved
  [preflight](check.gz) passed. This single run provides no evidence of
  a timing improvement. Earlier [short failures](../pair-console/)
  remain failures. No physical board, Pi execution or OS assurance claim.

## Reproduce

Use the [compact saved-pair inputs](../pair-console/) including the
[relocated drivers](../installer-drivers/), offline Cargo workspace,
Linux KVM management VMs and disposable target disks. CPU masks are
specific to this host.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1
export AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1
make GUEST_OS=none test-management-node test-management-place
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
export PAIR_STATE="$(mktemp -d)/state"
taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none install-qemu-pair
make GUEST_OS=none check-qemu-pair
```
