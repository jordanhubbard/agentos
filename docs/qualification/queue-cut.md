# Stopped queue and network checks

December 20, 2026. Use the AArch64 Buildroot, GICv2, QEMU TCG and SDK
profile in [receiver qualification](receiver.md). The same page gives
the pinning procedure and memory requirements. Keep the export log
separate and private. Generate new checkpoints for this version.

## Decision

A consumed request with no completion needs backend state that v5 cannot
reconstruct. Pending block and transmit requests also require device
notification or replay semantics. Refuse these cases. Posted receive
buffers are normal on an idle Linux guest. Preserve their contents and
validate ownership before binding fresh queues. Resetting a queue would
invalidate the guest driver's view of ownership.

The [VMM](../../platform/guest-vmm/guest_vmm.c) checks the five split
rings against the pinned MMIO maximum of 128. Each used cursor must equal
the device's last consumed index. The available index may lead by at
most one ring on receive queues, accounting for 16-bit wrap. All 15
metadata spans must be disjoint. The [receive walk](../../platform/include/platform/guest_ring_cut.h)
then checks up to 128 distinct direct writable descriptors per device,
including chained descriptors. Each nonempty span must be contained
in RAM and disjoint from metadata and other posted buffers. The static
table is reused only by the single-threaded stopped receiver.

The [console adapter](../../platform/serial-virt/vmm_virtio_console.c)
rejects unfinished TX, failed RX/TX, pending local bytes and mismatched
private RX progress. Fresh RX progress starts at zero. The receiver sets
it to the validated consumed index so the libvmm RX pump can check its
next completion. Re-export checks that local state. The [network adapter](../../platform/net-virt/vmm_virtio_net.c)
requires matching MAC and carrier, empty local active queues and no
pending link change. It restores negotiated STATUS into the fresh
adapter. No interface or attachment is created from an imported MAC.
The device digest covers the additional eight bytes. Input fields are
cleared before the receiver reconstructs the snapshot.

These checks assume a trusted controller and immutable staging memory.
They cover one instant. They cannot establish runtime validation against
a guest modifying descriptors, atomicity with a remote switch or driver,
delivery of packets outside the VMM, authenticated network ownership,
full feature negotiation or independent execution. The stopped importer
keeps the guest scheduling context detached. See the separate
[execution trials](execution.md). Pending hardware interrupts, guest
FP/SIMD, timer injection and fault/reply state still constrain activation.

## Reproduction and observations

Run the following serially, plus the [offline procedure](receiver.md#reproduction).

```sh
make test-guest-ring-cut-host
cargo test -p xtask
make test-host policy-check
make qualification-checkpoint-import
make qualification-checkpoint-quorum
make qualification-checkpoint-recovery
```

The [host fixture](../../tests/platform/test_guest_ring_cut.c) exercised
wrap, cross-device aliasing, cycles, invalid spans and flags. An initial
Rust test assumed a 256-entry descriptor table. Its overlap address
became valid when the fixture switched to 128. The corrected test overlaps
the last two bytes. All 180 unit and two additional xtask tests passed.
Host and policy checks passed with remoteos-sdl skipped. The full multi-board
gate from the previous report predates these changes.

The [first retained image](dec20/checkpoint-uB02QV.json) had two
occupied list registers. The board transfer succeeded but the [offline
load](dec20/checkpoint-load-naUZ39.json) refused it. No archived interrupt
was cleared or replayed. Before publishing future retained or independent
snapshots, the [controller](../../xtask/src/qualification/handoff/checkpoint.rs)
checks the published interrupt shadow while the source remains sole
owner. If occupied, it resumes through CC and suspends again, at most
four total cuts. It rejects an occupied final export. The original
suspend timestamp includes retries. Ordinary whole-board transfers
carry hardware state separately.

The [direct test](dec20/checkpoint-import-4cu29v.json) deliberately
resumed after the first clean suspend, then suspended again. The first
two [attempt records](dec20/cut-attempts.json) show this path. The third
is the [new retained run](dec20/checkpoint-mlpJ9E.json), clean on the
first attempt. Exhaustion of four consecutive busy cuts was not observed.
The direct test took 38.707 s overall. It preserved 115 posted network
buffers and 128 console postings, with console receive index 16.
The [offline import](dec20/checkpoint-load-MPq1UL.json) took 14.055 s
with no source launch. These durations include setup and fault injection.

Both final tests rejected ten index corruptions, six descriptor faults
per receive queue and three incompatible network fields. Each retry
restored the bytes in the paused destination. Full RAM, register, device,
interrupt and volume comparisons passed. See also the [earlier chain
trial](dec20/checkpoint-import-mxA0W4.json) before the retry change.

The [quorum run](dec20/checkpoint-quorum-BSiiMU.json) took 3.692 s from
suspend through resume acknowledgement and 7.928 s through the service
challenge. The [post-write loss run](dec20/checkpoint-recovery-fzBfO3.json)
measured 3.746 s and 8.266 s respectively before the injected crash.
A cold boot under epoch 3 restored service after 29.184 s, with a fresh
network and verified durable writes. Both transfers used the entire
QEMU board on one host. No physical fencing or remote replication was
tested. No additional guest OS was qualified.

The nine [source hashes](dec20/cut-source.sha256) match the final lab
checkouts. The 268 hashed files in `_build/evidence/dec20-queues/`
include command logs, serial output, failures and
receipts. The two private bundles were removed after checking their
manifest pins and every payload digest. The remaining activation work
stays under MAC task_6d0b4524d16e490c9a3c91ebf136737a.
