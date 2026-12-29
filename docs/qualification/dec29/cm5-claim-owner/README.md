# CM5 supervisor ownership and fresh admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Launcher](../../../../tools/cm5-pool/launch.c) ·
[Regression](../../../../tools/cm5-pool/test_affinity.c) ·
[Trust boundary](../../../TCB.md)

## Reproduction of stale authority

The [original abstract socket claim](../../dec26/cm5-claim/) prevents
a second independent bind. The launcher cached a descriptor number
and treated any nonnegative value as an existing reservation. A fork
copies that number. A supervisor that closes the descriptor can also
reuse the number for another socket.

The [first run](before.gz) used real Linux supervisors on one host.
After a successful four-CPU probe, a forked process could probe again
and dispatch a CPU-only tile using the inherited claim. Replacing
the descriptor with a different Unix socket in the original process
also allowed both operations. Each unexpected success produced test
exit 3. This exercised the local launcher API. No remote path for
causing a fork or replacing an FD was established.

The [second challenge](reprobe-before.gz) followed the process and
socket fix. A successful hardware-mode probe followed by a failed probe
on one CPU or a successful software probe still permitted a hardware
CPU-only tile after restoring the original CPU mask. The GPU path had
already tracked probe ownership. CPU-only execution lacked this check.

## Enforcement

The supervisor records its PID and the Linux SO_COOKIE of its bound
socket. Any reuse checks both before probing or staging a hardware tile.
Each readiness attempt invalidates previous admission. Success records
the owner and mode even for CPU-only workers. A hardware tile requires
current admission in the same mode. A failed launch check ends the
supervisor before allocating the work page or forking a child.
The subreaper checks for orphaned children. Legitimate tiles still
inherit the socket across exec to hold the reservation until exit.

The [final tests](owner.gz) refused all six cases and verified the
original owner could still probe after a forked attempt. They also
tested replacement after supervisor death, deadline rejection,
four distinct CPUs, restricted and overlapping masks, and software
Vulkan device, driver and shader changes. Invalid affinity scenarios
probe first under a valid mask, restrict the tile and independently
check that readiness also fails under the restricted mask.
[ASan and UBSan](sanitizers.gz) passed with leak detection disabled.
The [first combined command](affinity.gz) lacked spirv-as. Adding
the existing private toolchain to PATH enabled the Vulkan checks.

[Six-worker TLS tests](network-final.gz) passed 22 scenarios including
exclusive ownership, duplicate boot ID, late tile, timeouts, job
conflict and restart. The [earlier regression](regress.gz) ran during
development. The [final host suite](host-all.gz) included 657 passing
xtask tests and 135 ignored. These are trusted Linux supervisor tests.
Hardware mode exercised real CPU-only execution. Vulkan used Mesa
software rendering. No physical GPU, DMA or seL4 claim follows.

## Reproduction

Use an isolated Linux namespace with four or more available CPUs.
Run sequentially without other users of the board claim. See
[MPI dependencies](../../dec28/cm5-mpi-output/). For the private
MPICH installation set MP to its usr directory and add its bin and
lib/x86_64-linux-gnu to PATH and LD_LIBRARY_PATH respectively.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export OMP_DYNAMIC=FALSE LP_NUM_THREADS=1
export CM5_CC=gcc CM5_LIBS="-lmpich -lvulkan"
export CM5_CFLAGS="-I$MP/include/x86_64-linux-gnu/mpich -L$MP/lib/x86_64-linux-gnu"
make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding CM5_LAB="$(mktemp -d)"
ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding CM5_LAB="$(mktemp -d)" CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
make GUEST_OS=none test-cm5-same-boot test-cm5-timeouts test-cm5-jobs CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-probe-mpi qualification-cm5-pool CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## MPI fault diagnostics

The [first MPI run](mpi.gz) timed out with [display errors](display.txt).
Six check-binding ranks and their Hydra proxy survived the timeout.
They were identified by executable and parent and stopped manually.
The [headless retry](headless.gz) passed with UCX_TLS=self,sm,tcp.
This does not establish the cause. Local MPI tests now exclude display
discovery and use the system timeout. A launcher hang can still require
checking for surviving ranks before reusing the lab.

Subsequent runs intermittently lost rejection diagnostics. The
[bad status run](mpi-final.gz) left [empty stderr](bad-status-stderr.txt)
and [partial output](bad-status-output.txt). The [device mismatch](isolated.gz)
retained only the [worker message](device-change.txt). Even the
[transport retry](transport.gz) missed the [retry verdict](twice.txt).
The exact point of loss during abort is unknown.

Fault binaries now append stderr directly to a freshly truncated per-case
file in the private local lab. Production builds ignore CM5_TEST_RANK_LOG.
The exit codes, rejection text and output assertions are unchanged.
[First run](rank-log.gz) and [repeat](repeat.gz) both passed the binding
and full pool targets, including [invalid status](restored-bad-status.txt)
and [retry exhaustion](restored-twice.txt). The [software run](mpi-results.jsonl)
verified nine maps on six local ranks with 24 CPU workers. This does
not measure performance across boards.
