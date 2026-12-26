# Distributed Mandelbrot arithmetic on Linux

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Application](../../../../tools/cm5-pool/mandelbrot.c) ·
[Harness](../../../../tools/cm5-pool/test_network.c)

The acceptance criteria required both maps to use all six authenticated
workers and match all 196,608 scalar values. A uniformly incorrect shader
had to fail application verification even though all peers agreed on its
digest. The [existing fault scenarios](../cm5-network/) remained enabled.

On one Ubuntu 26.04.1 x86-64 host, one coordinator and six independent
processes used loopback TCP with TLS, four OpenMP threads per worker,
Mesa 26.2.4 software Vulkan, GCC 15.2 and SPIRV-Tools 2026.1. Reproduce
after installing the [dependencies](../../../../tools/cm5-pool/README.md)
and selecting the local software ICD.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make qualification-cm5-network
    make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make test-host

The [field run](field-root.log) used 24 tiles per map. The CPU and
compute stages each matched every reference value, with 44,979 points
reaching the 128 iteration cap. The distributed CPU stage and reference
share the same C routine. The Vulkan stage independently implements the
fixed-point calculation with signed 32-bit integers. The reference uses
64-bit arithmetic. These results concern that grid and rounding rule.

The [wrong-program run](wrong-program-root.log) provisioned affine.spv
on all peers. The CPU check succeeded and all 196,608 compute values
failed. The coordinator returned status 1. Membership agreement alone
cannot establish the correctness of a workload.

This tests arithmetic and distribution. It gives no physical VideoCore,
Gigabit Ethernet, seL4 containment or speedup evidence. The coordinator
recomputes the full field for validation.

All eight scenarios passed in the [ordinary](render.log.gz) and
[UBSan](render-san.log.gz) builds. The [host regression](field-host.log.gz)
returned zero in a local build copy. Its optional RemoteOS SDL check
skipped because the external binary was absent.
