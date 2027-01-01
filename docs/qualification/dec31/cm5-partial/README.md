# Interrupted startup during a second fleet recovery

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent](base) · [Versions](versions) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#a-second-or-later-coordinator-loss)

The [issuer](../../../../xtask/src/cm5_reservation.rs) formerly required
a start for every worker even when a replacement failed before admitting
the whole fleet. Fabricating those starts would destroy the audit trail.
The new [request](final/repeat.json) records the exact set for each
interrupted recovery. The successor ID binds this observation. The
already-issued ID stays unchanged. Full starts retain their previous
encoding. A partial start requires the same checkpoint digest at the
next transfer and an independent fence for the current allocation.

## Live trial

[Harness](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs) ·
[Run log](pilot.gz) · [Transactions and guest receipts](final/)

One Linux host ran three TLS etcd voters, a Linux coordinator and QEMU
Linux workers. Even slots used Arm virt TCG, odd slots x86 q35 KVM.
Vulkan used software rendering. The harness reaped the participating
guests after each coordinator SIGKILL.

| Epoch | Workers | Checkpoint tiles at end | Observation |
|---|---|---|---|
| [Original](final/initial/) | 0–5 | 36 | Killed after save |
| [Replacement](final/resume/) | 0–2 | 36 | Killed after three authenticated joins before dispatch |
| [Final](final/second-resume/) | 0–5 | 48 | All six completion acknowledgments |

The 1,181,104 bytes copied into tmpfs and back had SHA-256
`d68d6be02484e7f8c5eb6ca63728ecfa3fd1bfa76642fbbc5cd0d0fecb1d452f`
both ways. Both copies rejected corruption, truncation, overwrite and
profile mismatch. The worker local list remained at 0x17 and the
delivered policy floor at 0x18.

The quorum accepted mask 7 and rejected 63, 3 and 11, including a
different three-worker set. It rejected a changed parent, stale fence,
replay and obsolete release. A delayed Arm worker at slot 4 using the
superseded grant sent zero job bytes and left its start absent.
The final coordinator restored 24 CPU and 12 compute tiles, dispatched
12 compute tiles and verified both 196,608-pixel maps without retries.
Retirement left 18 starts (7 + 4 + 7) and zero holds.

[CLI checks](test-cm5-reserve.gz) exercise all 64 mask encodings and
compare generated requests to the archived transactions. Only mask 7
was accepted live for the partial case. [Host checks](test-host.gz)
include the archive replay. The offline fixture tests were added after
launch. [Full-start regression](complete.gz) exercises two transfers
with all seven starts each time. The live runs overlapped on this host.
No performance comparison follows.

The trusted issuer must fence old processes and storage, establish no
progress and preserve the start history. These tests cover local
filesystems and emulated guests. Physical exclusion, remote storage,
native seL4 authority, DMA and VideoCore remain untested here.

## Reproduction

Use the [mixed fleet prerequisites](../cm5-atomic/#reproduce) on Linux
with KVM, private loopback ports and /var/tmp separate from /dev/shm.
Keep the lab private because it contains credentials.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
for mode in partial repeat; do
    cpus=0-23
    if test "$mode" = repeat; then cpus=16-31; fi
    lab=$(mktemp -d)
    timeout -k 10 360 taskset -c "$cpus" make GUEST_OS=none \
        "qualification-cm5-fleet-restart-$mode" CM5_LAB="$lab"
done
build=$(mktemp -d)
for target in test-cm5-reserve test-host; do
    taskset -c 0-15 make -j4 GUEST_OS=none "$target" BUILD_TMP_DIR="$build"
done
```
