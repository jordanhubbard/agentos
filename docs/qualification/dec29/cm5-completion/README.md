# Hosted compute completion before worker admission and publication

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Supervisor](../../../../tools/cm5-pool/launch.c) ·
[Compute child](../../../../tools/cm5-pool/compute.c) ·
[Trust model](../../../TCB.md)

## Reproduction and fix

On the base revision apply the [callback test only](regression.patch.gz)
and run test-cm5-probe-binding below. The shader reference callback
exits zero before device dispatch. In a separate CPU tile the transform
exits zero without computing. The [old supervisor](before.gz) admitted
the worker and reported tile status zero. This reproduces incorrect
local success. It does not establish publication of corrupt results
through the coordinator's separate verifier.

Each launch now uses a zero-initialized [completion word](../../../../tools/cm5-pool/worker.h)
in its own memfd. The child performs a release store after all work
and checks. The supervisor loads it with acquire ordering only after
observing timely clean exit and reaping that child. A missing store
returns rejection status 1. The probe can no longer authorize work.
Late observations still take the deadline path. No network field
changed. Rebuild the executable and refresh its deployment pins.

The supervisor also validates offset and count before staging input.
The [guard tests](bounds.gz) fork independent supervisors for short,
oversized, wrapping and past-end ranges with inaccessible input.
All four exit through the validation failure. The same suite and
real callback tests passed [ASan and UBSan](sanitizers.gz) with leak
detection disabled. The flag cannot authenticate a malicious process
with write access to the work page. The application still verifies
results independently.

## Transport tests

The [first combined run](focused.gz) passed the local tests. Its MPI
case returned status 1 from rank five and the expected abort from
the coordinator, but the [rank diagnostic](initial-mpi.txt) was missing.
The local fault runner now disables buffering after reopening stderr
on the shared per-case file. Production workers ignore this setting.

The [six-rank MPICH run](mpi.gz) checks a zero exit after producing
valid shader words but before recording completion. [Rank five](mpi-tile.txt)
reported failure and the coordinator rejected map one. The harness
compared all 1572840 bytes of the caller's shared output to the original
zero file after abort. [Checksums](output.sha256) match. The ordinary
[software run](maps.jsonl) verified nine maps. No physical GPU was used.

The [TLS probe](tls-probe.txt) stopped before joining. In a separate
six-worker run [slot one](tls-1.txt) retired after its first assignment.
The [coordinator](tls-root.txt) rejected offset four on the first
attempt without publishing map one. The [network tests](network.gz)
also cover stopped and late children, replacement and job ownership.
[Earlier TLS run](tls.gz) preceded the final work-page layout.
These use authenticated Linux processes on one host.

## Reproduction

For the private MPICH and SPIR-V tools use the [host setup](../cm5-claim-owner/).
Use at least four available CPUs and a private lab per command.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp OMP_DYNAMIC=FALSE LP_NUM_THREADS=1
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_CC=gcc CM5_LIBS="-lmpich -lvulkan"
export CM5_CFLAGS="-I$MP/include/x86_64-linux-gnu/mpich -L$MP/lib/x86_64-linux-gnu"
make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding CM5_LAB="$(mktemp -d)"
ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding CM5_LAB="$(mktemp -d)" CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
make GUEST_OS=none test-cm5-probe-mpi qualification-cm5-pool CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-timeouts test-cm5-same-boot test-cm5-jobs CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-requests CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [requests suite](requests.gz) passed eight cases including both
early exits. It runs in the existing TLS CI job. The earlier 23-case
network run covered the probe, before adding the tile case to requests.
The [host suite](host.gz) passed including 657 xtask tests and 135
ignored. The [OS gate](gate.gz) uses a separate local clone with the
same worker runtime. Its snapshot predates the added TLS request cases
and ARM media preflight.

## ARM emulator

The [first CPU attempt](arm.gz) had a cached Ubuntu kernel but no
local ISO link. [All six board launches](absent-media.txt) failed
opening their read-only disk. The harness now checks media before
building any VMM boards, except when using separate writable disks.
The [missing path test](missing.gz) fails explicitly with Make status 2.
The preflight checks file type, readability and nonzero size. It does
not authenticate the media.

For each case the seventh Arm virt QEMU boots a Linux coordinator
directly. Each of six separate single-vCPU Cortex-A57 systems boots
agentOS on seL4 MCS and an Ubuntu kernel with a private test initramfs.
The workers run in those Linux guests. Seven machines share one host.
Each worker uses its own isolated Unix socket link. This topology
does not demonstrate physical cores, VideoCore, DMA isolation, native
seL4 tile authority or VM migration.

Use the [Arm setup](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms)
and the four-board SDK from [versions](versions). With a relocated
toolchain set ARM to its root containing cross and sysroot. Install
the pinned Ubuntu kernel under _build/guest-images and the ISO at
the default path or pass CM5_ARM_MEDIA as below. Use a private lab.
The initial GPU interruption trial used the default ISO link before
adding the media check. Subsequent runs used the same ISO. Build
and gate work overlapped on the shared host.

```sh
set -eu
umask 077
export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export LD_LIBRARY_PATH="$ARM/cross/usr/lib/x86_64-linux-gnu:${LD_LIBRARY_PATH:-}"
export CM5_ARM_CC="$ARM/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$ARM/sysroot -B$ARM/cross/usr/bin/aarch64-linux-gnu-"
export CM5_ARM_SYSROOT="$ARM/sysroot"
export CM5_ARM_MEDIA="$HOME/.cache/agentos/isos/ubuntu-26.04-desktop-arm64.iso"
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
lab=$(mktemp -d)
for scenario in six-vulkan-cut six six-cut six-vulkan; do
    /usr/bin/timeout -k 15 620 taskset -c 0-23 make -j6 test-cm5-arm CM5_ARM_CASE="$scenario" CM5_LAB="$lab"
done
make test-cm5-six-receipts GUEST_OS=none CM5_LAB="$lab"
make qualification-cm5-six-replay GUEST_OS=none CM5_SIX_PROOF=docs/qualification/dec29/cm5-completion
```

## Six-worker results

| Case | Result | Recovery |
|---|---|---|
| [CPU](six/6.log.gz) · [build](stencil.gz) | Six verified stencil steps on 32771 points, final sum 4031247 | No retries |
| [CPU loss](six-cut/6.log.gz) · [build](cut.gz) | Same steps and sum | Discarded 2752 partial bytes on step five, one retry |
| [Software Vulkan](six-vulkan/6.log.gz) · [build](render.gz) | CPU and shader each verified 196608 pixels, 44979 capped | 24 of 24 shader dispatches credited |
| [Software Vulkan loss](six-vulkan-cut/6.log.gz) · [build](vulkan.gz) | Same pixels and cap count | Discarded 16404 partial bytes, 24 of 25 dispatches credited |

The loss builds include deliberate board interruption hooks. They
killed slot two during a reply and recomputed a pure tile. This
does not establish exactly-once execution, failover of a stateful VM
or transparent migration. Each case includes the guest binary hashes,
boot profiles, serial and console transcripts and coordinator result.
The [raw receipt tests and earlier archive](receipts.gz) and the
[new archive replay](replay.gz) passed. The reader checks 28 distinct
boot identities and rejects changed receipts, invalid credits and
mixed worker schedules. These are trusted test records.

The [final host run](final-host.gz) passed with 657 xtask tests and
135 ignored. To repeat the separate gate, apply [this snapshot](gate.patch.gz)
to a fresh checkout at the recorded base with matching submodules,
the four-board SDK and Ubuntu kernel and ISO above. Then run
`taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300`. The gate uses
its own tests and does not include the seven-machine experiments.

The separate gate returned zero with 47 QEMU PASS records, including
two-guest VNET routing and persistent reconciliation after reboot.
The five worker runtime files (worker.h, launch.c, compute.c, pool.c
and network.c) matched the gate checkout byte for byte.
