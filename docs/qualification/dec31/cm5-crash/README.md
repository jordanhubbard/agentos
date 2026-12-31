# Mixed CPU recovery after abrupt coordinator VM loss

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions)

## Failure boundary

The [clean disk test](../cm5-cold/) killed a coordinator process
and let Linux unmount. This case stops the application after the
successful save of tile three on step five, before credit. A
[host supervisor](../../../../tools/cm5-pool/cut_vm.rs) observes the
serial marker, kills its direct QEMU child and requires signal 9 from
wait. The host, filesystem cache and storage remain available. No
power-loss durability or remote fencing claim follows.

The x86 KVM coordinator alone holds a private 32 MiB ext4 disk. Three
AArch64 TCG and three x86 KVM workers use private QEMU stream links.
The [startup check](../../../../tools/cm5-pool/test_startup.c) has
a distinct kvm-cut mode for the first phase. Only slot six must end
at the save marker with no exit, drain or shutdown receipt. All other
guest checks remain active. The second deployment requires ordinary
shutdown for all seven new guests.

## Pilot and recovery procedure

[Initial run](pilot.gz) failed with Make exit 2 and timeout 124. The
[signal receipt](pilot/cut.json) establishes coordinator loss. The
original VM timeout started before Linux boot and was as short as the
worker receive timeout alone. Some workers were still running when the
launcher exited. The [startup report](pilot/startup.jsonl) is incomplete.
Keep the worker receive timeout unchanged. Give just the first phase
worker emulators 180 seconds for boot, work, timeout and shutdown.

While those workers were waiting, the stopped coordinator's disk was
copied from the private lab for [inspection](inspection.txt). On a copy,
journal replay exposed 99 tiles. Even with stale block and inode counts
the read-only checker returned zero. The correction pass returned 1
and a subsequent read-only check was clean. The pilot never restarted.

## Recovery on disposable files only

1. Wait for all seven emulator processes to exit before using the
   checkpoint. Record the selector independently from the first log.
   Keep the raw compressed original in private scratch. The committed
   evidence includes hashes and logs without disk contents or TLS keys.
2. Require needs_recovery on the original ext4 volume. Copy it and
   compare the bytes before opening the copy for journal replay.
3. Replay the journal on the copy. Inspect with a forced read-only
   scan. Reject unexpected reports. If only free-space counters need
   correction, run preen on the copy, require status 1 and then require
   a clean repeat. Check that the recovery flag has cleared and the
   original digest still matches.
4. Extract the roster and 99 tile files offline and hash them. Restart
   with the original job selector. Require the original volume UUID,
   a rejected default format, a rejected wrong selector, and fresh TLS
   joins before restoring results. After clean unmount, verify every
   original file against the new inventory of 145 records.

Archived dumpe2fs reports omit trailing whitespace and the final blank line.
The reader checks the retained receipts. It does not rerun filesystem
recovery on private data. The launcher uses operator-owned scratch.
Never run this procedure against a shared disk or an active volume.

## Observations

| Deployment | Unique boots | Step five fresh credits by slot | Final sum |
|---|---:|---|---:|
| [First](first/) | 14 | 2,6,2,4,2,5 | 4031247 |
| [Repeat](repeat/) | 14 | 2,5,2,6,2,4 | 4031247 |
| [Final](final/) | 14 | 1,7,1,5,1,6 | 4031247 |

All six workers in each case reported losing the request stream after
map five. All three recovered copies required counter corrections.
Each restored 99 tiles, completed 45 fresh tiles and verified all six
step sums. The original compressed disks matched their saved digests.
First preceded the extra UUID check against the offline headers.
Final added a subreaper around each VM launcher after the pilot showed
that terminating a timeout wrapper can leave its child running briefly.
The [cleanup regression](cleanup.gz) covered detached children.

[Replay](replay.gz) checked the original startup reports and all three
transcripts. It rejected reversed shutdown modes and altered signal,
journal flag, filesystem UUID, unmount and save marker evidence.
The [clean deployment](cold/), [startup and earlier recovery checks](regress.gz)
and [host suite](hostfinal.gz) passed. The focused xtask library had
682 passes and 167 ignored. No native target code changed.

## Reproduce

Use the [cold setup](../cm5-cold/) with the staged tools on PATH.
The additional [Linux subreaper](../../../../tools/cm5-pool/local_run.c)
requires procfs. Use a new lab each time. The following commands use
the two CPU placements on madmax. The tests measure correctness only.
Some launches and host checks overlapped.

    d=$(mktemp -d)
    n=first;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-crash CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=repeat;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-crash CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=final;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-crash CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=cold;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-cold CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-mixed-crash-replay
    make GUEST_OS=none test-cm5-mixed-cold-replay test-cm5-mixed-resume-replay test-cm5-kvm test-cm5-startup
    make GUEST_OS=none test-cm5-cleanup CM5_LAB="$d/cleanup"
    timeout -k 5 1800 taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/hostfinal"
