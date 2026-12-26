# AArch64 Vulkan execution across six workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Initial criteria](criteria.txt) · [Application](../../../../tools/cm5-pool/mandelbrot.c) ·
[Harness](../../../../mk/qualification.mk)

Each scenario boots seven Ubuntu 26.04 Linux kernels under QEMU 10.2.1
TCG on a single x86-64 Linux host. Each Arm virt guest has four Cortex-A76
vCPUs, 1 GiB RAM and a private initramfs. Six independent virtio network
links carry TLS traffic to the coordinator. Worker zero attempts to join
without a shader and then with an incorrect slot. Require one profile
rejection, one identity rejection and six successful joins. Unchanged
admission checks require a four-thread OpenMP team and Vulkan 1.2 or
later with the Mesa llvmpipe driver ID on a CPU device. The only ICD
in the test archive is Ubuntu's AArch64 lavapipe.

The CPU pass and the Vulkan pass must each match the C reference at all
196,608 points including 44,979 capped at 128 iterations. Every worker
must execute at least one dispatch. Require one initial dispatch for
each of 24 ranges of length 8,192. The additional fault case must
discard the corrupted partial reply from slot one, complete the other
23 tiles and re-execute exactly the missing range on a survivor. No
trace of user buffer contents is required. The guest reports a range
after GPU API completion and host readback in the compute subprocess.
These logs come from trusted test processes.

## Reproduction

Follow the [AArch64 toolchain setup](../../dec25/cm5-arm/README.md#reproduce)
through extraction of the cross compiler and creation of the sysroot.
Use the same Bash session and empty package status file. The commands
below download the Arm packages to the private cache. The package set
includes Mesa 26.0.3 and LLVM 21. Install SPIRV-Tools on the build host.

    cd "$work"
    apt-get "${opts[@]}" --no-install-recommends --download-only -y install mesa-vulkan-drivers
    sha256sum -c "$repo/docs/qualification/dec26/cm5-arm-vulkan/packages.sha256"
    for f in cache/archives/*.deb; do dpkg-deb -x "$f" sysroot; done
    cd "$repo"
    LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu" make qualification-cm5-arm-vulkan \
      CM5_LAB="$work/results" CM5_ARM_SYSROOT="$work/sysroot" \
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"

Use the same command with qualification-cm5-arm to rerun CPU-only
guest tests. On the host, with llvmpipe available, run

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network
    make test-host

This is software Vulkan on emulated CPUs. Physical VideoCore VII,
device isolation, native seL4 admission, cross-host network effects,
rendering speedup and production resource limits remain unqualified.

## Results

[Both scenarios](vk3.log.gz) used the [same shader](images.sha256).
The [ordinary coordinator](vulkan/6.log.gz) verified both maps with zero
errors and the [worker logs](vulkan/dispatch.log) show 24 dispatches.
The [second coordinator](vulkan-loss/6.log.gz) discarded 16,404 bytes
including the header at the 30-second deadline after 23 other tiles
completed. [Worker 1](vulkan-loss/1.log.gz) powered down after sending
16,384 of 32,768 payload bytes with the first word deliberately changed.
[Worker 0](vulkan-loss/0.log.gz) repeated exactly the lost range at
offset 8,192. All 196,608 results still matched in each stage, with
[25 dispatches](vulkan-loss/dispatch.log) including the retry.
Kernel power-down timestamps for the two coordinators were 12.49 and
38.70 guest seconds including boot. These individual samples include
overlap with host builds and other emulators.

Both [CPU guest scenarios](vk-cpu.log.gz), all 14 [network tests](network.log.gz)
and the [host suite](vk-host-final.log.gz) passed. The host suite ran
in a local build copy and skipped its optional RemoteOS SDL check
because the external binary was absent.
