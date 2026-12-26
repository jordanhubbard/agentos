# Checking the provisioned shader before worker admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Worker](../../../../tools/cm5-pool/compute.c) ·
[Application contract](../../../../tools/cm5-pool/pool.h) ·
[Process and serial logs](logs.tar.gz) · [Build hashes](images.sha256)

## Failure and correction

The coordinator and worker can agree on a digest for the wrong program.
With the worker from 00eae826 the [new negative case](before.log.gz)
failed. The coordinator recorded joined 0 after map 0 for a Mandelbrot
worker provisioned with valid affine SPIR-V. The run lacked the other
five workers and ended at the admission deadline.

The hosted worker now submits 65,535 invocations in its disposable child
and compares every returned word with a private reference after fence
completion. A linked callback supplies legal shader inputs and expected
outputs without accessing job data. It adds 262,140 bytes of reference
storage per probing child and one full dispatch per shader admission,
including rejoin. The existing 15 s execution limit still applies.
No shader callback runs in the supervisor. CPU-only builds may omit it.
There is no change to network messages or seL4 authority.

The [network suite](final.log.gz) passed 31 scenarios. Both the affine
mismatch and a flipped final readback word failed before joining.
The [bad pixel fixture](../../../../tools/cm5-pool/bad-pixel.patch)
passed the Mandelbrot probe covering 0 through 65,534. All six workers
joined and verified the CPU map. The coordinator then rejected the
tile starting at pixel 98,304 on map 2. The unmodified shader verified
both complete fields. An [earlier harness](net.log.gz) tried to inject
the tail fault into a production binary. Moving it to the fault build
made the test exercise the intended path. The final patch line-number
adjustment reproduced identical shader assembly by cmp.

## Separate regressions

* [MPICH](mpi2.log.gz) rejected a shader on all six stencil ranks without
  a probe. With Vulkan driver discovery disabled, the same binary
  completed all six CPU steps. The affine workload and fault tests passed.
* [Affinity](test-cm5-affinity.log.gz), [same boot](test-cm5-same-boot.log.gz),
  [timeouts](test-cm5-timeouts.log.gz) and [request validation](test-cm5-requests.log.gz)
  passed. The [host suite](host2.log.gz) passed with 545 xtask tests,
  18 ignored and 32 live SDL checks in a separate matching build copy.
* [Arm](qemu.log.gz) and [mixed Arm and x86](mixed.log.gz) passed normal
  and worker-loss scenarios, each with a coordinator and six Linux guests
  under QEMU 10.2.1 TCG. Each verified 196,608 pixels in both CPU and
  software Vulkan modes. Logs contain 24 work dispatches normally and
  25 after loss, counting the retry. Probe dispatches are excluded.
  The [first cross-build](arm.log.gz) lacked the extracted binutils
  library path. Adding that directory to LD_LIBRARY_PATH fixed it.

## Reproduction

Use the [Arm lab](../cm5-arm-vulkan/) and [mixed lab](../cm5-mixed/)
for the pinned kernels, cross compiler and sysroots. The host used
GCC 15.2, MPICH 4.3.2, SPIRV-Tools and Mesa 26.2.4 lavapipe.
Use separate fresh lab directories. For an extracted MPICH installation
set CM5_CC=gcc, CM5_CFLAGS to the MPI include and library search flags,
CM5_LIBS="-lmpich -lvulkan" and expose its binaries and libraries on
PATH and LD_LIBRARY_PATH.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for suite in qualification-cm5-network qualification-cm5-pool \
        test-cm5-affinity test-cm5-same-boot test-cm5-timeouts test-cm5-requests \
        qualification-cm5-arm-vulkan qualification-cm5-mixed-vulkan; do
        make "$suite" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"

These runs assume trusted host drivers and provisioned code. A worker
can lie about a self-test. Neither physical VideoCore operation nor
DMA isolation, remote attestation or native accelerator access was tested.
