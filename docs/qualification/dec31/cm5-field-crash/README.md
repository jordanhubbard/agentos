# Mixed Linux Vulkan job recovery after coordinator VM loss

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent](base) · [Host and image hashes](versions)

The [process-loss scenario](../cm5-field-recovery/) unmounted the
coordinator disk before shutting down Linux. The [CPU crash test](../cm5-crash/)
removed the VM while ext4 was mounted. This test applies the latter
fault to the software Vulkan job and keeps both the damaged and intact
recovery paths.

## Execution

Each of three deployments starts six Linux workers and a coordinator
on one shared host. Slots 0, 2 and 4 use Arm TCG. Slots 1, 3, 5 and
coordinator 6 use x86-64 KVM. The workers use Mesa software Vulkan,
private QEMU stream links and mutual TLS. Wrong program, executable
and identity attempts must fail. A pinned cold job uses a private
32 MiB ext4 disk on slot 6. Worker binaries, checkpoint format and
wire protocol are unchanged between the three deployments of a run.

1. The coordinator saves 24 CPU tiles and three verified Vulkan
   tiles. The test build emits the observed map and saved count
   before crediting the third compute result, then stops itself.
   [cut_vm.rs](../../../../tools/cm5-pool/cut_vm.rs) waits for the
   exact 2/3 marker, kills only its direct QEMU child and checks
   signal 9. Only that coordinator may omit drain, exit and shutdown.
   Workers retain their ordinary 120-second request timeout.
2. Preserve the lost disk. Replay its journal on a separate copy.
   Check the volume and 28 files including the roster. On another
   copy change one payload byte of the lowest saved compute offset.
   Require digest rejection before any new Vulkan dispatch and check
   all 196,608 caller output words are unchanged.
3. Restart from a fresh, hash-checked copy of the intact recovered
   disk. Require the original job and volume, 27 exact tile restores,
   the complementary 21 Vulkan dispatches, complete CPU and compute
   verification with 44,979 capped pixels each, 49 final records
   and byte preservation of the 28 originals.

[Receipt checks](../../../../tools/cm5-pool/test_field_recovery.rs)
bind the original and recovered volume IDs, journal state, boot IDs,
admission, saved offsets and worker dispatches. [Startup checks](../../../../tools/cm5-pool/test_startup.c)
distinguish normal shutdown, CPU cut at 5/3 and compute cut at 2/3.
These are test-only changes. Production recovery policy is unchanged.

## Reproduction

Use the [cross toolchain, sysroot and Linux inputs](../cm5-field-recovery/),
a private lab and the same PATH and library search setup. The commands
below assume the original staging layout relative to the checkout.
Use an existing directory for d created with mktemp -d. CPU sets
are host-specific. Run separately with n=first and n=repeat.

    work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-field-crash CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-field-journal CM5_FIELD_CAPTURE="$d/$n/arm/mixed-field-crash"

Keep lost.raw.gz private. The journal check extracts this local
capture to temporary storage, verifies its hash and dirty volume
identity, replays a separate copy and extracts the 28 original files.
It checks each against the first run's manifest and verifies the
last 32 bytes of the 288-byte enrollment record against the job ID
from the console. Only use this on trusted lab captures. To exercise
the negative case, replace lost.raw.gz in a disposable duplicate of
the first capture with the CPU run's lost.raw.gz. Leave the original
manifest in place. Recovery must stop at hash verification.

For the CPU regression and the archived checks run

    n=cpu;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-crash CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-mixed-field-crash-replay
    taskset -c 20-21 make GUEST_OS=none test-cm5-mixed-field-recovery-replay test-cm5-mixed-crash-replay test-cm5-mixed-cold-replay test-cm5-mixed-resume-replay test-cm5-startup test-cm5-ticks
    timeout -k 5 1800 taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/host"

## Evidence

[First](first/result.json) and [repeat](repeat/result.json) passed.
All 42 boot IDs were distinct. Each run used a new job and disk.
Both recovered compute offsets 8192, 24576 and 40960. The damaged
deployment rejected offset 8192 and left the entire output untouched.
On intact recovery slots 0 through 5 received 1, 6, 1, 6, 1 and 6
fresh compute credits, respectively. Every worker contributed.
The two runs overlapped on the same host. The 130 seconds between
first and damaged launch epochs in each run includes startup,
worker timeouts and disk handling. It is not guest downtime or a
recovery service objective.

Both private journal checks passed ([first](first-journal.gz),
[repeat](repeat-journal.gz)). The [substituted volume](substitution.gz)
failed at the hash check with Make exit 2 as required. The
[public replay](replay.gz) checked both transcripts and rejected
wrong startup modes, a different valid job selector, five altered
crash receipts and eight invalid recovery records. It does not
repeat disk recovery. The original dirty volumes remain private.

The [CPU regression](cpu/result.json) also passed 14 boots at its
original 5/3 boundary with 99 restores and 45 fresh credits.
[Prior recovery and startup checks](regression.gz) and
[host tests](host.gz) passed, including 682 passed and 169 ignored
in the xtask library. The live runs used the same runtime sources.
Replay-only rules were added during the runs.

This exercises deterministic job restart after a QEMU process kill.
The storage host and its caches survived. The harness waits for
the old participants to exit and never starts a second writer on
the original volume. This does not prove power-loss persistence,
partition fencing, continuous execution, VM migration, native seL4
worker isolation, DMA containment or VideoCore support.

Archived dumpe2fs reports omit trailing whitespace and the final blank line.
