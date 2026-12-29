# Hosted CM5 pool execution deadline

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions)

The [previous change](../cm5-command-clock/) bounded partial frames.
A valid frame arriving near the end of the 30-second budget still
allowed another 15 seconds of child execution. The worker withheld
late output but could keep CPU or device resources occupied.

The [TLS worker](../../../../tools/cm5-pool/network.c) now passes its
own absolute command deadline to the [launcher](../../../../tools/cm5-pool/launch.c).
After staging input, the supervisor refuses an expired launch and
sets the pidfd watchdog to the earlier of the command deadline and
15 seconds from the pre-fork check. The child checks the same limit
before exec. MPI tiles and readiness probes have the 15-second cap.
Elapsed time through reap uses the actual start timestamp. No wire or
shared work page change. Rebuild workers and update executable pins.

## Real worker experiment

Six local Linux workers used mutual TLS over loopback and the software
Vulkan profile. The test used CPU tiles. The [coordinator](../../../../tools/cm5-pool/test_requests.h)
sent one header byte to slot 1 and a complete header to slot 2. After
24 seconds it completed the header and sent slot 2 its input. Both
disposable children stopped themselves after dispatch. The coordinator
verified results from slots 0, 3, 4 and 5 while the children were
stopped. These scenarios use the fault-enabled workers. The earlier
partial-frame scenarios continue to use ordinary workers.

| Run | Slot 1 close observed | Slot 2 close observed | Child start through reap |
| --- | ---: | ---: | ---: |
| [Original](before.txt) | 39,016 ms | 39,016 ms | 15,015 ms each |
| [Fixed](after.txt) | 30,007 ms | 30,007 ms | 6,006 ms each |
| [Final](final.txt) | 30,009 ms | 30,010 ms | 6,006 ms each |

The [baseline](before.gz) failed the 35-second upper bound. The
[first fix](after.gz) passed. The [final run](final.gz) also rejects
a close observed before 30 seconds. The two close observations are
sequential, measured from the coordinator's first send. The worker
counts from its own first plaintext read. The test requires no reply,
a recorded stop and reap in each worker and worker exit 2. The
transfer failure in each worker log is expected.

The grace interval accommodates scheduling and cleanup. This is no
hard guarantee of termination by 30 seconds. A paused supervisor
cannot run its watchdog and kernel or device operations can outlive
a process. Device reset, DMA fencing and physical VideoCore operation
remain untested.

## Regression and reproduction

The [affinity suite](affinity.gz) passed. The new expiry fixture
[initially failed](budget.gz) because the test transform requires a
single CPU for software mode. It now saves and restores affinity
around that control. The [final fixture](budget-final.gz) confirms
an expired owner exits without an adopted child, a live tile receives
the exact five-second limit and unbounded callers retain 15 seconds.
[Late and stopped workers](timeouts.gz), [three paused process tests](deadlines.gz),
[36 network scenarios](network.jsonl), [six MPI ranks](mpi.gz) and
[host tests and policy](host.gz) passed.
Each .rc file is the top-level exit status. Logs abbreviate local paths.

Use a Linux checkout with the [pool dependencies](../../../../tools/cm5-pool/README.md),
SPIRV-Tools on PATH, MPICH 4.3.2 and Mesa lavapipe. The run used
extracted MPICH packages as in the [claim procedure](../../dec26/cm5-claim/).
Adjust the CPU mask to your host. Use a new private directory per run.

```sh
set -eu
umask 077
d=$(mktemp -d)
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
for suite in test-cm5-requests test-cm5-affinity test-cm5-timeouts test-cm5-deadlines qualification-cm5-network qualification-cm5-pool; do
    timeout -k 10 400 taskset -c 0-23 make GUEST_OS=none "$suite" CM5_LAB="$d/$suite"
done
timeout -k 10 570 make GUEST_OS=none test-host policy-check BUILD_TMP_DIR="$d/host"
```

To reproduce the original failure in a separate disposable checkout
of 1fade7863, copy only test_network.c and test_requests.h from this
change into tools/cm5-pool and repeat test-cm5-requests. The added
lower bound in the final test does not change the original overrun.
