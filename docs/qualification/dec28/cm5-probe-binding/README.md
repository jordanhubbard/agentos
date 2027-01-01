# Keep Vulkan tiles bound to local readiness

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools and inputs](versions)

## Failure and correction

The [original test](before.c.gz) admitted the affine shader using a
real lavapipe dispatch. It then changed one SPIR-V constant from seven
to eight in the supervisor's application buffer. The next child accepted
the changed shader and returned 20 instead of 19 in the final lane.
The [baseline assertion](before.log) failed. This exercised the internal
launch API. No remote shader upload was involved. The example coordinator
also independently checks tile output.

The supervisor now records the exact probed bytes and Vulkan identity
only after a timely successful exit. A new readiness attempt immediately
invalidates the old entry. PID and mode must match. A tile uses a copy
of the admitted program. A different or absent shader admission leaves
the private work page without a runnable program. A device mismatch
stops the child before GPU dispatch. The CPU stage can already have run.
The [private ABI](../../../../tools/cm5-pool/worker.h) changes by one
48-byte device record. Rebuild and repin both sides together.

The device and driver UUID, vendor, model, API and driver version come
from a trusted Vulkan implementation. They cannot prove physical identity
or resolve indistinguishable devices. This is a continuity check across
execs in one cooperating supervisor. A hostile process or driver can
forge these values. It supplies no GPU reservation or DMA containment.
No V3DV or physical CM5 ran.

## Regression results

* [Focused test](final.gz) and [ASan and UBSan](san.gz) cover missing,
  inherited, changed, failed, renewed and CPU-only admission, plus
  faults in the device or driver ID supplied to a real Vulkan child.
  The [first build](compile.gz) hit a local variable name collision.
  [Affinity tests](focused.gz) passed after correction.
* [Six MPI ranks](mpi.gz) exercised the CPU and software Vulkan maps,
  publication, retries and failure cases. With an injected identity
  mismatch on rank 5, the [device](device-change.log) and
  [driver](driver-change.log) runs aborted. The [Make test](remote.gz)
  compared all 1,572,840 bytes of the caller's output against zero.
* The [mixed run](mixed.gz) booted three Arm virt TCG and three x86
  KVM Linux guests with TLS and three etcd voters. Both 196,608-pixel
  [maps](coordinator.jsonl) had zero errors. All six guests contributed
  and all 24 software Vulkan dispatches matched credited work.
  [Removing the ICD from slot 2](noicd.gz) denied admission before map
  one. [TLS membership and request tests](ci.gz) passed, including both deadline cases. Local [host tests](host.gz) ran separately. Exit status files
  accompany the transcripts.

## Reproduction

Use the [MPI setup](../cm5-mpi-output/) and [mixed guest environment](../cm5-fleet-vulkan/).
Use fresh private labs. Keep generated credentials and boot files local.
The recorded host tests used CPUs 16–23, the mixed runs 0–23. Adapt CPU
affinity to the host. The two faults in test-cm5-probe-mpi and the
focused ID tests alter expected identifiers in test builds only.

    umask 077
    export TMPDIR=/var/tmp VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export OMP_DYNAMIC=FALSE LP_NUM_THREADS=1
    make GUEST_OS=none test-cm5-probe-binding test-cm5-affinity CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none test-cm5-probe-mpi qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none test-cm5-members test-cm5-requests CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none qualification-cm5-fleet-vulkan CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none qualification-cm5-fleet-no-icd CM5_LAB="$(mktemp -d)"
    ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-probe-binding CM5_LAB="$(mktemp -d)" CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    make test-host BUILD_TMP_DIR="$(mktemp -d)"

For the initial failure use a separate checkout of base. Extract
before.c.gz as tools/cm5-pool/test_probe_binding.c and run the following
in Bash with the same environment.

    lab=$(mktemp -d)
    spirv-as --target-env vulkan1.1 tools/cm5-pool/affine.spvasm -o "$lab/affine.spv"
    gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -DCM5_POOL_TEST tools/cm5-pool/{launch,compute,test_probe_binding}.c -lvulkan -o "$lab/test-binding"
    timeout -k 2 45 "$lab/test-binding" "$lab/affine.spv"
