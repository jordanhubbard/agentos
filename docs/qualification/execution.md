# Independent execution on a fresh seL4 board

December 20, 2026. This is a disposable single-host stop-and-copy
experiment. Only the [receiver lab profile](receiver.md) is in scope.
It uses Buildroot, one Cortex-A57 vCPU, 512 MiB guest RAM, a private
64 MiB raw volume, GICv2 and libvmm block, net and console. QEMU 10.2.1
virt-10.2 TCG runs seL4 and the VMM on each emulated board. The guest
uses its existing drivers and no migration agent. The external switch
and HTTP peer remain alive throughout.

## Reproduce

Use the [pinned dependencies and isolated checkout](runbook.md).
Run one scenario at a time in a checkout. The last two require etcd
and etcdctl with the existing quorum lab dependencies. No host device,
LAN or persistent service is needed. Keep the evidence directory private.
Never use the generated execution image for a tenant or physical boot.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
make qualification-checkpoint-import
make qualification-checkpoint-execute
make qualification-checkpoint-execute-quorum
make qualification-checkpoint-execute-loss
```

The first command must leave the guest stopped. The last command expects
a committed but dead target and no guest execution on that target.
A successful experiment does not make archived bundles generally restorable.
The offline loader always selects the stopped image.

## Execution boundary

```text
 Buildroot shell (source) --- partial HTTP response --- external switch
          |                                               |
 CC suspend, SC detached                                  |
          |                                               |
 export v5 + raw disk --> verify copy --> reap source      |
                                         |                |
                       optional source fence in etcd       |
                                         |                |
                  fresh seL4 / fresh VMM / private disk    |
                         run EL1 GIC setup, stop           |
                         install snapshot, read back       |
                         rebase counter, hold              |
                         optional owner CAS                |
                         bind SC, resume TCB               |
                                         |                |
                 same shell, new CC session <--- HTTP tail
```

The [controller](../../xtask/src/qualification/handoff/checkpoint.rs)
builds a separate receiver image while the source runs. Source and
destination QEMU processes never overlap in these cold trials. The
[standby variant](standby.md) overlaps blank receiver startup only.
The controller rechecks the receiver
image digest and uses the new board's mappings for every frame.
There is no QEMU migration stream. The privileged controller still has
full emulator access via QMP and the shared destination RAM file.
Only the fresh online trial carries a live peer, shell witness and
receiver identity to the [activation path](../../xtask/src/qualification/handoff/checkpoint/import.rs).

The [VMM](../../platform/guest-vmm/guest_vmm.c) initialises the existing
virtual CPU interface from temporary EL1 code at the guest RAM base.
It verifies CTLR enabled and PMR 0xf0 before suspension. It replaces
the stub and scratch bytes with the original guest RAM. This uses
a fixed GIC configuration. General VMCR and APR restoration remains open.
The receiver checks the [stopped object state](queue-cut.md), translates
the virtual counter offset, waits for explicit dispatch, binds the SC and
resumes the TCB at the restored PC. The normal Linux boot routine never
runs on the receiver. The experiment requires observed source hvc0 traffic
and selects the [virtio route](../../platform/serial-virt/vmm_virtio_console.c)
before the first new console input.

The [first run](dec20/checkpoint-execute-thdQCT.json) missed the shell
deadline despite timer and network IRQ activity. The fresh console
adapter had no history of transmitted output and the controller could
write before dispatch. The next trial addressed both conditions. The
[stopped control](dec20/checkpoint-import-SqOU3n.json) still completed
without dispatch.

## What is measured

Each elapsed time starts at the first suspend request. This includes
a deliberate resume and second cut, all negative probes and a fresh
board boot. Dispatch is the controller observing the VMM acknowledgement.
It is an upper bound on dispatch time, not a direct measurement of the
first restored instruction. The shell test includes a one-second guest
sleep. The final challenge includes a digest of the existing 16 KiB TCP
transfer, disk work and a two-packet ping. A separate control session
connects on the target. Guest uptime must advance and the same shell PID
must report its private variable and tmpfs token. In the extended trials
the guest hashes another 256 KiB before and after handoff, writes those
bytes at 4 MiB and syncs. The host checks the entire destination disk
and verifies the source did not change.

|Run|Dispatch (s)|Shell (s)|Challenge (s)|Guest uptime before → after sleep (s)|
|---|---:|---:|---:|---|
|[Initial success](dec20/checkpoint-execute-A5rae5.json), receiver built during pause, token only|13.596|17.344|22.646|19.77 → 24.21|
|[Extended A](dec20/checkpoint-execute-x3y95S.json)|9.818|11.657|17.959|22.06 → 24.17|
|[Extended B](dec20/checkpoint-execute-JeTEI5.json)|9.761|11.873|17.099|22.02 → 24.31|
|[Quorum](dec20/checkpoint-execute-quorum-W9oLeV.json)|11.047|13.174|19.185|21.85 → 24.21|
|[Quorum repeat](dec20/checkpoint-execute-quorum-808MXQ.json)|11.380|13.756|19.769|25.66 → 28.06|

The extended pair ran concurrently in separate checkouts. They missed
the five-second target even before the service challenge. Host and
guest clocks diverge during suspension. Time between two guest samples
does not exclude regressions between samples. No timing or network
invisibility is promised.

## Quorum and loss

Three disposable local etcd members use mTLS. After the original process
exits the controller syncs a local fence receipt and uses a transaction
to move from reserved to staged. The fence binds the instance, receiver
image, format, CPU, RAM, interrupt and device hashes, disk digest, clock
frequency and frozen virtual ticks. The target has a separate disk.
The controller recomputes the digest using the receiver readback and the
actual target volume. With QEMU paused, the [etcd client](../../xtask/src/qualification/quorum.rs)
tries a changed digest, the correct digest and a replay. Only the middle
transaction may succeed. It checks the owner, cooldown and audit revision
before allowing dispatch. Release requires target exit and verified disks.

The [loss injection](dec20/checkpoint-execute-loss-RA3xnQ.json) killed the
paused destination after commit. The original process was already gone.
Both disks retained the cut hash, stale rollback failed and target-2
remained the recorded owner. There was no automatic restart. If the
outcome is uncertain, keep all copies offline. A lost local test store
is no authority to restart a workload. This diagnostic has no durable
multi-host recovery service.

## Boundaries

Only the cooperative local controller enforces process exit and dispatch.
The switch, debug memory transport and etcd all share one host. There is
no external power fence, shared storage lease, WAN transfer or proof
against an independently malicious operator. The test makes no change
to seL4 and confers no additional verification. Hardware FP/SIMD register
continuity, arbitrary CPU interface state, interrupts in flight, queued
fault IPC and backend operations outside the observation point remain
unqualified. The lab rejects occupied list registers. It cannot establish
continuous execution, live precopy, sustained dirtying convergence or a
safe general restart policy. Keep M6 open.

## Evidence

[Selected transition logs](dec20/execute-events.json) preserve timing
and transaction results. The [changed implementation hashes](dec20/execute-source.sha256)
match the last quorum checkout and host regression. The first quorum
and receiver-loss runs preceded a header comment and a Rust unit test.
Earlier trials are development snapshots. The host regression included
181 xtask unit tests and two additional tests, make test-host and
policy-check. The optional remoteos-sdl binary was absent. Dry runs
rejected a wrong board and a missing importer. The earlier full gate
predates the new execution build. Private logs and 322 file checksums
are under `_build/evidence/dec20-execution/`.

The UART includes an existing legacy MSG_SERIAL_OPEN binding diagnostic.
The route measured here uses serial_virt and hvc0. No host USB serial
claim follows from the console results.
