# Supervise stopped Linux compute children

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Sources](source.sha256) ·
[Runtime limits](../../../../tools/cm5-pool/README.md#scheduling-and-failures)

## Failure and correction

The old supervisor waited indefinitely in waitpid or repeatedly polled
with WNOHANG. The child's own alarm cannot run while stopped. To reproduce
on 622d1928, apply the decompressed [fault test patch](before.patch.gz)
in a disposable checkout and run test-cm5-timeouts. A real software
Vulkan [probe stopped](before-probe.log) after creating the pipeline.
After 2000 checks spaced ten milliseconds apart, the supervisor
[still had no exit status](before.log.gz). The harness cleaned up.

The [supervisor](../../../../tools/cm5-pool/launch.c) now uses a separate
Linux process file descriptor per child. Its absolute CLOCK_MONOTONIC
deadline survives poll interruptions and calls from MPI rank zero. On
expiry the supervisor sends SIGKILL by handle and checks exit status
before authorizing retry. A failed handle lookup terminates the supervisor
without signaling a numeric PID. The compute child sets a parent-death
signal and checks its expected parent before running the transform.
The final runs below follow removal of an earlier numeric fallback.

## Measured stopped-child results

| Path | Probe elapsed ms | Map 5 tile elapsed ms |
|---|---:|---:|
| [TLS](final-logs.tar.gz) | 15020 | 15028 |
| [TLS with ASan and UBSan](san-logs.tar.gz) | 15020 | 15027 |
| [MPI rank zero](mpi-logs.tar.gz) | No stop injected | 15007 |

Elapsed time runs from handle acquisition through reaping. The limit
for observing execution is 15000 ms, followed by a separate 2000 ms
exit observation limit. The test network worker cannot register after
a failed probe. Its replacement joins the same startup window. On
map 5, the injected child finishes the real dispatch, damages the last
word in its private tile, and stops before exit. The supervisor reaps
the killed child. Slot 1 completes zero tiles for that map. One retry
from original input yields a verified map. All slots contribute again
on map 6. MPI injects the equivalent fault at offset zero while rank
zero polls other work. Both paths verify nine complete maps.

The tests exercise cooperative supervisors and stoppable processes.
They do not simulate an uninterruptible kernel driver, prove a hard
real-time limit, or establish bare-metal GPU isolation. A supervisor
blocked in an unrelated MPI call cannot enforce its local deadline
until it resumes. Only hosted workers use this mechanism.

## Reproduce

Use GCC, Linux with pidfd support, MPICH, OpenSSL, OpenMP, SPIRV-Tools
and Mesa lavapipe. Use a distinct writable directory for each invocation.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 16-31 make test-cm5-timeouts qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 0-15 make test-cm5-timeouts qualification-cm5-network CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    make test-host test-cm5-affinity test-cm5-same-boot CM5_LAB="$(mktemp -d)" REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The [MPI transcript](mpi.log.gz) uses a private MPICH installation.
See the [Arm, signed gateway and SDL setup](../cm5-join/) and the
[mixed Arm and x86 instructions](../cm5-mixed/).

## Regression results on the final source

* [Regular](final.log.gz) and [ASan/UBSan](san.log.gz) runs each passed
  the stopped-child scenario and all 25 existing network cases. No
  sanitizer diagnostic appeared in the captured process logs.
* [MPI](mpi.log.gz) passed nine verified maps, four rejection checks
  and seven fault scenarios. [Host tests](host.log.gz) passed including
  affinity, 32 live SDL checks and [duplicate boot rejection](same-boot-root.log.gz).
* [Arm](armfinal.log.gz) and [mixed Arm/x86](mixed.log.gz) passed five
  and four QEMU cases respectively, including worker loss and software
  Vulkan. Each case directory contains serial captures and a JSON verdict.
* [Signed gateway](native.log.gz) passed [normal](native-normal.json)
  and [loss](native-loss.json) against the [same board binaries](images.sha256).
  Gateway work bypasses the Linux compute launcher. These runs cover
  protocol compatibility only.
