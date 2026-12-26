# Map buffer separation at admission and restart

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Hosted contract](../../../../tools/cm5-pool/pool.h) ·
[Range check](../../../../tools/cm5-pool/queue.h)

## Failure and decision

The hosted coordinators checked equality of the base pointers. A
24-word map with output starting one word after input therefore passed
the check. The [old MPI run](oldmpi.log.gz) dispatched work and then
rejected rank 1's result at offset 4. The [old TLS run](before.log.gz)
first completed six tiles using adjacent buffers. On restart the
[coordinator](before-tls.log) restored all six and overwrote input word
1. The job's independent check caught the corruption after pool_map
returned. The initial [test compile](compiler.log.gz) failed on a
signed comparison and was corrected before these runs.

Reject intersecting virtual byte ranges before MPI broadcast, generation
change, checkpoint restore or tile assignment. Keep NULL input for
generated work and allow adjacent slices in both orders. Reject a
wrapping last byte. Like the existing API, this trusts the application
to supply accessible arrays, keep them stable and avoid aliases through
different mappings. Workers can join before the application submits a
map. This check concerns coordinator data integrity. It grants no memory
protection against a hostile application.

## Tests

On Linux x86-64, six MPICH ranks and separately six authenticated TLS
workers ran on one host. Test shifts are in words for a 24-word map.

| Output shift | Required behavior |
|---|---|
| +24 | Accept and check every original input and output word |
| +1, -1, +23, -23, 0 | Fail with the range guard before any map report or TLS restore |
| -24 | Accept, verify both arrays and restore all six persisted TLS tiles |

[Seven MPI runs](mpi/) and [seven TLS runs](tls/) passed, including
[full restoration](tls/shift-24-root.log). See the [TLS harness](final.log.gz).
The [GCC](gcc.log.gz) and [Clang](clang.log.gz) ASan and UBSan checks
cover 393,187 legal lengths, both adjacency boundaries, one-word
overlaps, identical pointers, missing output and wrapping ranges. The
[host suite](host-current.log.gz) includes the range test. The synthetic
address cases exercise only integer checks. No invalid pointer is read.

## Reproduction

Use [pool prerequisites](../../../../tools/cm5-pool/README.md) with
MPICH, OpenSSL, SPIRV-Tools and software Vulkan. This lab used a local
MPICH install with GCC and explicit include, library and launcher paths.
Use a fresh CM5_LAB per integration command.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make GUEST_OS=none test-cm5-buffer-ranges
    make GUEST_OS=none test-cm5-buffers CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
    make test-host

For sanitizer runs add `CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all'`
or substitute clang on the first command. For the old behavior use a
disposable checkout with queue.h, pool.c and network.c in tools/cm5-pool
restored from d94bc389. Run test-cm5-buffers and expect failure on shift1.
To reproduce the MPI probe there, run

    dir=$(mktemp -d)
    make GUEST_OS=none build-cm5-pool CM5_CFLAGS=-DCM5_POOL_TEST CM5_LAB="$dir"
    CM5_BUFFER_SHIFT=1 timeout -k 5 90 mpiexec.hydra -n 6 "$dir/check" software -

The first affected tile can depend on completion order.

## Regression scope

The [MPI regression](qualification-cm5-pool.log.gz) and [32 network
scenarios](qualification-cm5-network.log.gz) passed on a single Linux
system with software Vulkan. The network suite covers coordinator crash,
changed inputs, corrupt storage, worker rejoin, stale results and missing
workers. It does not exercise a physical network or VideoCore.

The updated TLS coordinator also ran against six emulated Arm boards
using the unchanged [signed seL4 fixture](../cm5-padding/images.sha256).
The coordinator and gateways ran on Linux. Run the following with image
set to the directory containing loader.elf and agentos.img from that
build, or use the signed build from the [pool instructions](../../../../tools/cm5-pool/README.md#signed-ethernet-test).

    timeout -k 10 500 taskset -c 0-15 make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$image" CM5_LAB="$(mktemp -d)"

All [five signed scenarios](native.log.gz) passed with these
[image and program hashes](native.sha256). Normal, loss, unacknowledged
reply, malformed request and padding runs each credited 144 tiles.
The unacknowledged reply required 145 executions. This reran the
ordinary workloads on the new coordinator. The overlap injections
themselves ran on the Linux TLS and MPI backends above.
