# Admission before application execution

For [issue 516](https://github.com/jordanhubbard/agentos/issues/516),
require the configured CPU team and Vulkan pipeline to be available before
a worker joins. Initial registration requires six slots. An existing pool
can continue with five after losing a supervisor. The earlier profile
comparison alone allowed matching binaries and shaders on a host that
could not execute them.

## Negative controls

The [network harness](../../../../tools/cm5-pool/test_network.c) gives
three successive processes valid credentials for worker 5. Each uses
the ordinary worker executable and must exit 2 locally.

| Local condition | Required failure |
| --- | --- |
| [Vulkan manifest points to /dev/null](missing-no-icd.log) | Instance creation |
| [V3DV requested with only llvmpipe visible](missing-gpu.log) | No matching device |
| [OMP_THREAD_LIMIT=1](missing-one-thread.log) | Incomplete thread team |

The [coordinator](missing-root.log) must record only the other five
workers, expire its 30-second initial registration deadline and exit 2
without starting a map. All five workers must observe connection loss.
The harness timeout is an error. The rejoin test also tries a worker
without a shader or working ICD. Its CPU check must succeed and the
coordinator must reject the incompatible program profile.

In [MPI](resources.log), constrain only rank five to one thread.
Require exactly one local thread failure, a collective refusal with exit
2 and no verified results. All other ranks use normal settings.

## Reproduction

One x86-64 Ubuntu host, MPICH Hydra or TCP loopback with TLS 1.3, six
worker processes, GCC 15.2, Mesa llvmpipe 26.2.4. Follow the
[dependency instructions](../../../../tools/cm5-pool/README.md).

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make qualification-cm5-pool
    make qualification-cm5-network
    make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make test-host

The checks concern cooperating Linux processes. Device identity is a local
driver report. Physical CM5 compatibility, seL4 capability distribution,
DMA protection, resource reservations and peer attestation remain untested.

## Results

All nine [network](admit.log.gz) and [UBSan](admit-san.log.gz)
scenarios passed. Five initial connections failed closed with zero maps.
After complete registration, [five survivors](degraded-root.log) finished
nine verified maps and a [rejoining worker](rejoin-root.log) completed
new work in a separate run. [MPI](mpi-admit.log.gz) passed with a single
constrained remote rank rejected before application entry. The
[host suite](admit-host.log.gz) returned zero in a local build copy.
Its optional RemoteOS SDL binary was absent and that check skipped.
