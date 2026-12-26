# Restarting a distributed pure computation

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Runtime](../../../../tools/cm5-pool/checkpoint.c) ·
[Harness](../../../../tools/cm5-pool/test_network.c) ·
[Operator procedure and trust assumptions](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)

One x86-64 Linux host runs six TLS worker processes and one coordinator.
Each attempt starts fresh processes using the same executable, boot,
credential set and job directory. The harness requires real exit statuses
and checks counts of worker completions and all output words. In the test
build only, a hook raises SIGKILL after the third durable tile in map five.

| Scenario | Required behavior and observed result on local ext4 |
|---|---|
| [Storage limit](storage-root.log) | A 4 KiB per-file limit allowed maps 1–3 to finish. The first larger write failed and map 4 never returned. |
| [Restart then crash](crash-root.log) | Restored 18 tiles across the first three maps. All 24 tiles of map 4 ran again. The harness observed SIGKILL during map 5. |
| [Second coordinator](crash-second.log) | A concurrent launch on the same job directory failed to acquire the lock before opening a listener. |
| [Changed input](changed-root.log) | Changing one input word rejected replay before the first map returned. |
| [Corrupt output](corrupt-root.log) | Flipping a stored byte rejected replay. The harness reversed the test flip before continuing. |
| [Resume](resume-root.log) | Restored 42 tiles from maps 1–4 and three from map 5. Workers completed the other 21 tiles of map 5 and all 96 tiles of maps 6–9. All nine outputs verified. |

This measures restart on a surviving Linux host. No power loss, failover,
network filesystem, physical CM5, seL4 isolation or VM migration claim
follows. The example must restart all workers and replay the application.
The harness explicitly cleans up surviving processes between attempts.

## Reproduction

Use GCC 15.2, OpenSSL 3.5.5, Mesa llvmpipe 26.2.4 and SPIRV-Tools
2026.1 as in the [admission tests](../cm5-admission/). TMPDIR selects
the filesystem used by the disposable checkpoint and certificate fixture.
Use an existing private scratch directory on local ext4 for SCRATCH.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    TMPDIR=/tmp make qualification-cm5-network
    TMPDIR="$SCRATCH" make qualification-cm5-network
    TMPDIR=/tmp make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make qualification-cm5-pool
    make test-host

All 14 scenarios passed on [tmpfs](recover2.log.gz), [ext4](recover-ext4.log.gz)
and [tmpfs with UBSan](recover-san.log.gz). [MPI](mpi-recover.log.gz)
and [host regressions](recover-host.log.gz) returned zero. The host run
used a local build copy and skipped the absent optional RemoteOS SDL binary.
