# Preserve the requested shader through hosted admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Build inputs](versions) · [Fault test](../../../../tools/cm5-pool/test_probe_binding.c)

## Failure and fix

The [length seals](../cm5-page-size/) protect the extent of the shared
work page. The compute process can still write the program bytes.
After completion the old supervisor copied the program from that
page into its private admission record. The [control](control.gz)
ran the final regression against [the old launcher](base). A real
software Vulkan probe ran the affine shader with constant 7, then the
test child changed the constant to 8 after compute_tile returned.
Readiness succeeded and a tile dispatched the substituted shader
with status 0 and first output 8. The test aborted and Make returned 2.
This demonstrates incorrect local admission. The experiment ends at
tile execution and does not show publication through independent map
verification. The [first draft](before.gz) failed to compile due to a
write through a const pointer. The [corrected draft](reproduce.gz)
also reproduced substitution.

[The supervisor](../../../../tools/cm5-pool/launch.c) now invalidates
the old admission and bounds the shader length before taking a private
copy. It launches the probe from those bytes. After timely clean exit
and completion, it checks the supervisor PID, probe flag, stage, mode,
full header, byte count and shader against the request. Only successful
checks install the device and owner. The program never comes back from
the worker as a source of authority. This reuses the existing 64 KiB
private buffer. No wire, native seL4 or work-page ABI changed.

This catches persistent corruption observed at reap. It does not
attest execution, detect transient changes restored before inspection,
or authenticate driver-reported device IDs. The worker and local
supervisor remain trusted, and callers still verify actual results.
Rebuild the workers together and refresh their executable pins.

## Regression and reproduction

Use [the hosted pool setup](../../../../tools/cm5-pool/README.md) with
MPICH, OpenMP, SPIRV-Tools and Mesa software Vulkan. Use a separate
empty CM5_LAB per concurrent command. See [the mixed guest setup](../../dec26/cm5-mixed/)
for the Arm cross tools and both pinned Ubuntu kernels.

```sh
ulimit -c 0
export CM5_LAB=$(mktemp -d) LP_NUM_THREADS=1 OMP_DYNAMIC=FALSE
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
git show a6cf2dd6990f66275a14ddc612bb9fcd8e930d2a:tools/cm5-pool/launch.c >"$CM5_LAB/old.c"
# Expected Make exit 2 and substituted shader status 0
make GUEST_OS=none test-cm5-probe-binding CM5_LAB="$CM5_LAB/control" CM5_RUNTIME="-Itools/cm5-pool $CM5_LAB/old.c tools/cm5-pool/compute.c"
make GUEST_OS=none test-cm5-probe-binding test-cm5-page-size test-cm5-affinity
ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-page-size test-cm5-probe-binding test-cm5-affinity CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
make GUEST_OS=none test-cm5-probe-mpi qualification-cm5-pool
make GUEST_OS=none qualification-cm5-network test-cm5-requests test-cm5-jobs
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[Focused](focused.gz) and [ASan/UBSan](san.gz) checks passed. Make
requires a completed injection and a refusal for each of seven
mutations plus seven supervisor mismatch diagnostics. Both original
and changed programs are refused after each failure. A fresh valid
probe restores dispatch. Missing, truncated, misaligned-length and
oversized inputs are also refused. The pool aggregate now includes
the regression. [Host checks](host.gz) passed with 665 xtask library
tests and 150 ignored.

[MPI](pool.gz) passed with the new seven-field check in the aggregate.
This includes missing and duplicate workers, CPU-only operation,
resource refusal, result corruption, stopped workers and late exits.

## Mixed guest execution

Set work as in the mixed guest setup and stage the pinned Arm image
at the path in [versions](versions). The command used an isolated
seven-VM QEMU TCG network with three Arm workers, three x86-64
workers and an x86-64 coordinator. Software Vulkan used Mesa on
both architectures. No native CM5, VideoCore, DMA, bare-metal or
OS release qualification follows from these Linux guest checks.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$(mktemp -d)"
      CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed "${args[@]}"
```

[All four scenarios](guests.gz) passed, with seven boots apiece.

| Scenario | End-to-end result |
|---|---|
| [Mixed Vulkan](mixed-vulkan/6.log.gz) | All 196,608 pixels verified on both CPU and compute maps, 24 compute dispatches |
| [Vulkan worker loss](mixed-vulkan-loss/6.log.gz) | Dropped 16,404 partial bytes, retried offset 8192, 25 dispatches for 24 credited tiles, zero pixel errors |
| [Mixed CPU](mixed/6.log.gz) | Six verified 32,771-point stencil steps |
| [CPU worker loss](mixed-loss/6.log.gz) | Dropped 2,752 partial bytes, retried offset 1366 on step five, verified step six with sum 4,031,247 |

The normal cases also exercised binary and identity refusals.
The per-machine logs in these directories preserve the observed
architecture, boot identity and dispatches. The worker-loss scenarios
demonstrate retry of deterministic work. They do not migrate guest state.

[Network, request and job regressions](network.gz) recorded 63 passing
scenario rows across three targets, including repeated cases. These
exercise mutual TLS, admission failures, deadlines, checkpoint recovery
and job ownership. [The MPI run](pool.gz) recorded 10 passing scenario
rows plus the explicit rejection, buffer and binding checks.
