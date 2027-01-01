# Cold recovery of a mixed Linux CPU job

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tool and executable versions](versions)

The [RAM restart](../cm5-resume/) depended on one coordinator boot.
In the [pilot](pilot/) the coordinator saved tile three of step five
and died by SIGKILL before credit. PID 1 unmounted the private ext4
volume and powered off. After all seven emulators exited, seven new
guests started. Reusing the selected roster succeeded. Restoring
map-1-offset-31406.tile failed its digest check, exit 2. The pilot
unmount marker says recovered even on failure. Require the exit verdict.

The default map key includes the coordinator Linux boot ID. Preserve
that behavior. The [new opt-in scope](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)
binds the saved profile to a separate job format across boots. The
random selector, roster, ordered worker pins, coordinator executable,
program, input and tile checks remain mandatory. Live workers retain
their actual boot identities. No fallback to unpinned enrollment.

## Results

Three Arm TCG workers and three x86 KVM workers used six private links
to an x86 KVM coordinator. Each phase uses four vCPUs per guest. The
coordinator alone owns the 32 MiB virtual disk. After the cut, the
host checks ext4 read-only and records the original selector outside
the disk. A second initrd archive supplies that selector to the new
coordinator and the phase to workers. Base initrd hashes matched
between phases. The host waits for all original processes before
launching the next group. The old format and a one-digit job mismatch
both fail before listen. Six fresh TLS admissions follow.

| Run | Distinct boots | Tiles restored | New credits on map five by slot | Final sum |
|---|---:|---:|---|---:|
| [First](first/) | 14 | 99 | 2,5,1,6,2,5 | 4031247 |
| [Repeat](repeat/) | 14 | 99 | 2,5,2,5,2,5 | 4031247 |
| [Final](final/) | 14 | 99 | 2,5,2,5,2,5 | 4031247 |

The [reader](../../../../tools/cm5-pool/test_mixed_resume.rs) checks
six step sums against the [uninterrupted control](../cm5-resume/control/).
All 24 tiles on each of four maps and three on map five were restored.
The last two maps needed 21 and 24 fresh results. Each disk contained
100 checked files at the cut and 145 after recovery. All original
records matched byte-for-byte. First used debugfs rdump which emitted
247 ownership warnings on unprivileged host copies. Repeat and final
used individual content dumps. Both offline checks passed each time.
Final also checked filesystem identity and both record sets live.

[Replay](replayfinal.gz) checks all three successes and rejects four
cold and seven RAM transcript mutations. [Job tests](jobs.gz) passed
21 cases including rejection of unknown scope, missing selector and
upgrading a boot-local roster. [Identity](identity.gz) passed both
tests. The [RAM regression](ram/) passed live. Both host runs passed
([latest](hostfinal.gz), 682 passed and 167 ignored in focused xtask).

This assumes a trusted host, exclusive disk, intact credentials,
clean unmount and external selector storage. No power-loss test,
remote fencing, distributed consensus, hostile-storage protection,
exactly-once computation, native seL4, physical GPU or DMA claim.

## Reproduce

Use [mixed lab prerequisites](../../dec26/cm5-mixed/) with staged
tools on PATH, Linux KVM, e2fsprogs and the staged lab location below.
Do not attach physical media. The harness makes a private regular file
and deletes scratch after shutdown. Preserve the logs and hashes.

    d=$(mktemp -d)
    n=cold;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-cold CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=ram;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-resume CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-mixed-cold-replay test-cm5-mixed-resume-replay
    timeout -k 5 300 taskset -c 16-23 make GUEST_OS=none test-cm5-jobs CM5_LAB="$d/jobs"
    timeout -k 5 300 taskset -c 16-23 make GUEST_OS=none test-cm5-same-boot CM5_LAB="$d/identity"
    timeout -k 5 1800 taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/host"
