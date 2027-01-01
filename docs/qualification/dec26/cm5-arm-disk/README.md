# Worker policy across Arm cold boots

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base commit and versions](versions.txt) ·
[Operator recovery](../../../../tools/cm5-pool/README.md#preserve-worker-policy-across-restarts)

## Reproduce

Use the [Arm guest setup](../cm5-input/README.md#arm-guest-regression)
with the pinned Ubuntu kernel, Microkit SDK and e2fsprogs. The test
creates six 16 MiB files inside a temporary directory. It needs no
physical disks, loop devices, host mounts or root permissions.

    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    export CM5_LAB=$(mktemp -d)
    timeout -k 20 1100 taskset -c 0-15 make -j6 qualification-cm5-six-disk
    make GUEST_OS=none qualification-cm5-six-disk-replay

The replay checks the archived logs and hashes. Only the first command
after environment setup runs guests and reads the filesystems. Use a
new lab directory for each live run. Boot IDs, credentials, image hashes
and the distribution of work vary by run.

## Test boundary

Each worker is a separate QEMU virt Cortex-A57 TCG machine with one
vCPU, 2 GiB RAM and a seL4-hosted Linux guest with a custom initramfs.
The seventh machine runs a Linux coordinator directly on QEMU. Six
private Unix socket links carry network traffic. Workers use protocol
v3 over mutual TLS. The workload is a CPU stencil.

The host seeds two signed lists in a slot-specific directory on each
ext4 filesystem. Guest init mounts the emulated virtio disk, supplies
the worker state path and unmounts after the worker exits. After each
round the harness reaps the machines, runs read-only e2fsck and compares
each list byte for byte with its expected signed input using debugfs.
Each phase includes the input hashes, independent readback hashes,
guest consoles and VMM serial logs. The harness discards keys, private
images and disks on exit.

This tests persistence through orderly shutdown within one lab run.
It assumes trusted guest root, host, storage assignment, issuer and
clock. The test uses ext4 without a journal. It cannot establish
power-loss durability, resistance to whole-volume rollback, real-time
expiry across downtime, native worker isolation, DMA protection or
physical CM5 and VideoCore behavior. No formal assurance is claimed.

## Observations

The [result](six-disk/result.json) covers three rounds of seven distinct
boots. All workers restored operator revision 16 every time.

| Round | Received on startup | Coordinator | Verified maps | Final sum |
| --- | --- | --- | ---: | ---: |
| [Initial](six-disk/) | 16 | 17 on map 1, then 18 | 6 | 4031247 |
| [Stale](six-disk/cold/) | 18 | 17 | 0 | no output |
| [Recovery](six-disk/recovery/) | 18 | 18 | 6 | 4031247 |

All six workers refused map 1 in the second round. The coordinator
stopped on the first failed acknowledgement. Recovery changed the
coordinator initramfs only among the hashed inputs. Both successful
runs verified 32,771 points per step with 24 tiles per map. All 18
[filesystem checks](launch.txt) passed. The 36 reads matched the
expected signed files. The replay also exercises edited worker logs.
[Additional negative runs](rejections.log.gz) changed the cold image
hash, truncated the recovery readback list or reported a false map
count. Each failed the expected check.

An earlier two-round [pilot](pilot-end.txt) used the old seven-boot
summary. Discard its [count](pilot-result.json). The three-round test
now publishes a passing result only after checking 21 boot IDs. While
the qualification was running, the Makefile gained a fresh-directory
guard and a shared result literal for offline replay. A separate build
produced byte-identical init and pool binaries and refused a second
build in that directory. The live run used a fresh directory.

Additional checks passed with the following commands. For test-host
use the [pinned RemoteOS client](../cm5-join/remoteos-sdl.digest)
via REMOTEOS_SDL_BIN.

    taskset -c 16-23 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check
    cargo test --locked --offline -p xtask --test cm5_six
    make GUEST_OS=none qualification-cm5-six-sync-replay CM5_SIX_PROOF="$PWD/docs/qualification/dec26/cm5-state"

See [host](host.log.gz), [policy](policy.log.gz), [unit](unit.log.gz)
and [prior receipt replay](replay.log.gz). The unit command ran two
tests and skipped 13 explicitly selected fixture tests. The live and
replay targets select their respective fixture tests separately.

The [diskless regression](regression/) ran another 14 boots with
the same CPU masks. The stale case stopped before map 1. The control
completed all six maps with the same final sum. Both the live pair
and its archived replay passed.

    export CM5_LAB=$(mktemp -d)
    timeout -k 20 1100 taskset -c 0-15 make -j6 qualification-cm5-six-sync
    make GUEST_OS=none qualification-cm5-six-sync-replay CM5_SIX_PROOF="$PWD/docs/qualification/dec26/cm5-arm-disk/regression"
