# Losing an Arm worker during a cold Vulkan restart

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Disk check](pixels-criteria.txt) ·
[Source parent](base) · [Tool and binary identities](versions)

## Scenario

Each trial retains the three seven-guest deployments of
[mixed-field-crash](../cm5-field-crash/). Linux workers 0, 2 and 4 run
under Arm TCG, workers 1, 3, 5 and coordinator 6 under x86-64 KVM.
Compute uses Mesa software Vulkan. All guest instances are on one host.
The six workers use separate QEMU stream links and mutual TLS.

1. Kill the coordinator QEMU process after saving three compute
   tiles. Keep the original disk offline and replay the journal on a
   copy. Wait for the old participants to exit before restarting.
2. Require a damaged clone to fail verification without publishing
   any of the 196,608 compute outputs or assigning new compute work.
3. Use another copy of the intact recovered volume. After admission
   and restore of 24 CPU and three compute results, Arm slot 2 computes
   its first new tile. Its supervisor corrupts the first word of the
   result and sends the 20-byte header and 16,384 bytes of payload.
   It stops. [PID 1](../../../../tools/cm5-pool/arm_init.c) verifies
   SIGSTOP, kills that child and requires SIGKILL from waitpid. The
   Linux guest still exits normally. This fault is enabled only in
   the intact cold phase of the new test build.

The [coordinator](../../../../tools/cm5-pool/network.c) drops the
partial frame and retires the peer. The [queue](../../../../tools/cm5-pool/queue.h)
appends a single retry. The new test log records the assigned slot,
map, offset and attempt. [Replay](../../../../tools/cm5-pool/test_field_recovery.rs)
derives the expected victim offset from the third missing tile in the
original file manifest. It requires a separate worker's attempt-1
dispatch, no victim credit and exactly the complementary 21 completed
offsets. A retried tile can execute twice. One completed credit does
not imply exactly-once execution.

## Disk validation

All trials retain the original 28 records among 49 final records.
The private journal check compares the saved records and job ID with
the actual dirty image after replaying its journal on another copy.
Keep lost.raw.gz private. The public archive contains checksums,
transcripts and ext4 reports with trailing whitespace trimmed.

The first two launches preceded the offline pixel checker. For the
last two, debugfs extracts every tile from the final unmounted disk.
A separate Rust implementation computes the Q12 field and checks the
little-endian payload of both maps. The test overwrites the first
payload byte of the retried compute tile in a throwaway copy. It
requires the correct map, pixel index and incorrect value 255 in the
failure and rechecks the unchanged extracted files against the final
manifest. The public replay can verify the receipts only.

## Results

All four overlapping trials passed, with 84 distinct boot IDs and
four independent jobs and volumes. Each restored 24 CPU tiles and
three compute tiles. The failed supervisor sent offset 32768 in
each trial. The coordinator discarded 16,404 partial bytes, including
the header. No credit went to slot 2. Counts at discard include the
three restored tiles. The other columns show the credited replacement
and fresh results by slot.

| Coordinator | Done at discard | Retry | Credits 0 through 5 | Private journal |
|---|---:|---|---|---|
| [First](first/cold/6.log.gz) | 22 | x86 slot 1 | 1,7,0,6,1,6 | [Pass](first-journal.gz) |
| [Repeat](repeat/cold/6.log.gz) | 23 | Arm slot 0 | 2,6,0,6,1,6 | [Pass](repeat-journal.gz) |
| [Readback](readback/cold/6.log.gz) | 23 | Arm slot 0 | 2,6,0,6,1,6 | [Pass](readback-journal.gz) |
| [Final](final/cold/6.log.gz) | 22 | Arm slot 0 | 2,6,0,6,1,6 | [Pass](final-journal.gz) |

[Readback](readback/pixels.log.gz) and [final](final/pixels.log.gz)
each verified 196,608 pixels per map with 44,979 capped. Both damaged
copies failed at pixel 32768 with 255 instead of 1. All four private
journal checks recovered the 28 expected original records. Image
hashes for pool and init on each architecture match across launches.
Replay and offline checks evolved during the runs. The host-side
pixel challenge receipt check was added after the last launch.

[Archive replay](replay.gz) rejected nine altered retry transcripts,
incorrect job and loss records, altered challenge values and the
prior eight recovery negatives. [Earlier scenarios](regressfinal.gz)
and [host tests](hostcomplete.gz) passed, including the xtask library
with 682 passed and 169 ignored. Production scheduling and the normal
worker protocol were unchanged.

## Reproduce

Use [the same Linux staging setup](../cm5-field-crash/), including
KVM, Mesa and the pinned host and guest inputs. Start in the checkout
with d set to a new private directory. Use separate n values for each
launch. The original runs overlapped on a shared host. The first,
repeat and final runs used CPUs 0 through 15. Readback used 16 through
31. Adjust the staging root and host CPU numbers for your machine.
The current live target always runs offline verification.

    d=$(mktemp -d)
    n=first
    work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-field-retry CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-field-retry-journal CM5_FIELD_CAPTURE="$d/$n/arm/mixed-field-retry"

To use the second CPU set in a fresh shell with the same d

    n=readback
    work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-field-retry CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-field-retry-journal CM5_FIELD_CAPTURE="$d/$n/arm/mixed-field-retry"

For repository replay, regressions and host tests

    make GUEST_OS=none test-cm5-mixed-field-retry-replay
    taskset -c 20-21 make GUEST_OS=none test-cm5-mixed-field-crash-replay test-cm5-mixed-field-recovery-replay test-cm5-mixed-crash-replay test-cm5-mixed-cold-replay test-cm5-mixed-resume-replay test-cm5-startup test-cm5-ticks
    timeout -k 5 1800 taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/hostcomplete"

The private disk check expects a trusted local lab. Ext4 reports in
the public archive omit trailing whitespace. No checkpoint disks,
TLS private keys or guest filesystems are included. No tests here
cover physical power loss, network partitions, independent distributed
fencing, seL4 worker isolation, native VideoCore or DMA protection.
