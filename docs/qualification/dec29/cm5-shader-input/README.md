# Shader file admission on Linux

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Base](base) · [Criteria](criteria.txt) · [Build](config.txt) ·
[Operator contract](../../../../tools/cm5-pool/README.md)

A local FIFO supplied as the shader path stalled network setup before
socket creation. MPI rank zero could also strand the group before
broadcasting the shader size. The path comes from the operator. Remote
workers cannot select it.

The first network [baseline](baseline.gz) failed its exit assertion.
After adding signal reporting and separating the shader case from pin
tests, the [repeat](before.gz) recorded signal 14 on the coordinator
after the five-second alarm. The original six-rank [MPI run](mpi-before.gz)
hit its eight-second [timeout](mpi-before-fifo.status). To repeat on base
apply only the test_network.c and mk/qualification.mk changes. Run the
network command below and substitute test-cm5-mpi-input with
`CM5_MPI="/usr/bin/timeout -k 3 8 mpiexec.hydra"` for the MPI run.

Both backends open once with nonblocking, no-follow and no controlling
terminal flags. They check the regular file type on the open descriptor
and read through that descriptor. MPI keeps group abort semantics.
Network setup shares the worker digest reader. Deploy regular files
directly on each host. A final symlink to a valid shader now fails.
CPU-only dash selection and the SPIR-V size and format checks are unchanged.
These checks do not authenticate shaders or bound stalls on a filesystem.
The operator, directory, file contents and GPU stack remain trusted.

## Reproduce

Use the [local MPI and cross build settings](../cm5-completion/README.md)
and [pinned mixed kernels](../cm5-worker-pins/README.md). Set
CM5_X86_KERNEL to the pinned Ubuntu 7.0.0-14 generic image. Give each
invocation a fresh directory. The suites ran concurrently in part.

    taskset -c 16-23 make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 16-23 make GUEST_OS=none qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    taskset -c 16-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 0-23 make -j6 test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_LAB="$(mktemp -d)"
    taskset -c 0-23 make -j6 test-cm5-arm CM5_ARM_CASE=mixed-vulkan-loss CM5_LAB="$(mktemp -d)"

## Results

[Network diagnostics](denials.txt) show the coordinator (0) and worker
(1) each rejecting a FIFO (0), symlink (1) and directory (2). The harness
requires exit 2 and no listener announcement. MPI also requires exit 2
and no published map. [Final host tests](host-final.gz) passed with 657
xtask passes and 135 ignored. See host.gz for the earlier network-only
change. Each command log has a sibling rc.

[Network](network.gz) passed 37 scenarios on loopback. [Six local MPICH
ranks](mpi.gz) rejected all three invalid inputs, verified nine ordinary
maps and passed the publication, buffer and tile fault regressions.

Each mixed run booted seven Linux QEMU instances on one host. The
[CPU coordinator](mixed/6.log.gz) discarded 2,752 bytes from worker 1
during map five, retried once and verified all six steps. The
[software Vulkan coordinator](vk/6.log.gz) discarded 16,404 bytes from
the same slot in map two. With one retry it verified 196,608 pixels with
zero errors. The [dispatch check](vk.gz) matched 25 dispatches to 24
credited tiles. Files 0 through 5 contain the worker consoles.
These are Linux software tests. Physical CM5 execution, VideoCore, local
seL4 authority and DMA isolation remain open. No OS gate was run.
