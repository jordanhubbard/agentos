# Test the disks written by the keyboard installer

[Operator guide](OPERATOR.md) · [Criteria](criteria.txt) · [Parent](base) ·
[Versions](versions) · [Input hashes](SHA256SUMS) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The earlier [keyboard test](../verified-media/) stopped after setup
shutdown and whole-disk verification. The provisioning checks exercised
disks before installation. The new test holds both files across setup,
target checks and readback. It never substitutes a separately unpacked
target. All media are private diagnostic images on disposable regular
files.

## Path and evidence

1. The [archive reader](../../../../xtask/tests/management/inventory.rs)
   copies at most 34 MiB through one regular input descriptor. It checks
   the private archive pin before calling GNU tar. Four fixed members go
   to stdout and then to private files. The receiver checks an independent
   manifest digest and capacities and decompresses setup. The loose
   transfer path remains available.
2. The [keyboard test](../../../../xtask/tests/management/local.rs)
   boots x86-64 UEFI setup under KVM. It cancels both target selections
   and checks zero write bytes before confirming each operation. The
   [compact](checked/writes.json) and [fitted](large/writes.json) results
   include block statistics. The sparse writer need not write every zero.
   After shutdown the test compares each path to its open descriptor,
   expected length and full digest. It repeats these checks after both
   targets and requires scratch cleanup before recording overall success.
   This assumes private trusted scratch. It cannot exclude transient
   same-account substitutions between observations.
3. [Target checks](../../../../xtask/src/qualification/provision.rs)
   inspect GPT or MBR, FAT and both pinned profiles before boot.
   [PC serial](checked/desktop-port.serial.gz) records deleted-slot
   refusal, unmapped-write denial and 32 survivor calls on the IDE
   snapshot boot. The second boot uses read-only USB and no serial
   capture. Both display the expected 1920×1080 survivor pattern.
   [USB QMP](checked/desktop-qmp.json.gz) and
   [events](checked/events.jsonl.gz) cover CPU topology, memory, reads
   and zero writes to the two 64 MiB SATA and NVMe decoys. The harness
   checks both decoys byte for byte. The EPYC-Milan-v2 TCG
   [warnings](checked/desktop-usb.log.gz) include unavailable CPU
   features. This is no qualification of the HP Ryzen CPU.
4. The [Arm reader](checked/pi-reader.log.gz) first refuses automatic
   execution on QEMU virt. It then reads exactly 2,825,196 bytes from
   agentos.img through FAT and compares both U-Boot digest reports to
   the pinned Pi admission payload. The PC and Arm guests exit by QMP.
   No Pi 5 execution, physical USB, power-loss durability, SSH,
   heterogeneous cluster or DMA assurance follows.

## Reproduction and negative cases

Follow the [operator guide](OPERATOR.md) with private paths. This
Linux lab used CPUs 0,2,4,6,8,10,12,14 for compact transfer and direct
archive, 16–19 for the compact repeat and firmware refusal, odd CPUs
1–15 for the fitted transfer and 20–27 for its direct archive. Some
jobs overlapped. Times include the harness and are not benchmarks.

For the [firmware fault](damaged/result.json), select the loose compact
transfer and set PI_READER to a new 1,058,456-byte all-zero regular file.
[Both writes](damaged/writes.json) succeeded. The outer test rejected
the reader before PC boot. For [unknown archive](wrong-archive/result.json)
set KEYBOARD_ARCHIVE to that file. For [ambiguity](ambiguous/result.json)
use the reviewed compact archive and also supply the loose compact
variables. Both commands must fail before keyboard setup. The management
regression separately tests disk replacement, final symlinks and changed
bytes. The earlier [verification](verify.gz) and [keyboard-only](transfer.gz)
targets passed for the loose compact transfer.

    cargo test --locked --offline -p xtask --test management
    cargo test --locked --offline -p xtask --lib keyboard_written_pc_disks
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

[Management](regression.gz) passed 78 tests with 95 ignored. The
[PC replay](replay.gz) checks serial and all four loose-transfer
scanouts and challenges a changed pixel in each. The [host suite](host-replay.gz)
passed including 756 xtask tests with 215 ignored. The additional
replay is test-only. No production installer or OS image changed.

## Live results

The [menu](checked/menu.png) and [PC](checked/verified-pc99.png)
and [Pi](checked/verified-pi5b.png) completion screens come from the
compact repeat. The first loose runs preceded direct-archive support.
The direct runs used the archive path. After sharing the menu keys and
device mapping between the old and new keyboard tests, the compact
repeat checked the refactored path. All raw and staged test images
remain outside Git.

| Input | Elapsed seconds | Outcome |
|---|---:|---|
| [Loose compact](compact/) | 80.52 | Pass |
| [Loose fitted](large/) | 267.25 | Pass |
| [Compact archive](direct/) | 81.43 | Pass |
| [Fitted archive](direct-fit/) | 357.52 | Pass |
| [Compact archive repeat](checked/) | 89.41 | Pass |

The compact results matched byte for byte across all three runs.
The fitted archive matched the loose fitted result and keyboard write
receipt byte for byte. Both fitted runs checked 8,000,000,000 PC bytes
and 16,000,000,000 Pi bytes after boot and firmware inspection.
