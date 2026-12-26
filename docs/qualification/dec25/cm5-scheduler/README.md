# Work redistribution and tile retry

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Plan](criteria.txt) · [Reproduction](../../../../tools/cm5-pool/README.md) ·
[Make log](final.log.gz) · [Reference environment](../cm5-pool/versions.txt)

One shared Linux x86-64 host, MPICH 4.3.2, six supervisors, four OpenMP
threads per active tile, Mesa llvmpipe. No network peers or hardware GPU.
The [earlier static map](../cm5-pool/README.md) used one range per rank.
The new scheduler issued 6 tiles per 24-element map and 24 per larger
map. That gives 162 successful tiles across nine checks, including 108
software Vulkan dispatches in the ordinary run. The unchanged application
compared each output with its serial oracle. No throughput claim.

## Results

Map 5 used 196613 input words and both stages. Cells report accepted
tiles by rank. Which rank gets the next assignment can vary.

|Run|0|1|2|3|4|5|Retries|Result|
|---|---:|---:|---:|---:|---:|---:|---:|---|
|[Ordinary](pass.jsonl)|4|4|4|4|4|4|0|9 verified|
|[Delay rank 0 child two seconds](slow.out)|1|5|4|4|5|5|0|9 verified|
|[Kill rank 0 child](once.out)|0|5|4|5|5|5|1|9 verified|
|[Kill rank 1 child](remote.out)|5|0|5|5|4|5|1|9 verified|

The test executable signals itself after writing the entire transformed
tile. [Rank 0](once.log) and [rank 1](remote.log) both reported SIGKILL
as 137. Reusing the modified buffer as input would apply the transform
twice. The failed rank took no further tiles for that map. All ranks
participated again on the next map.

The [second kill](twice.log) took place on rank 1 after rank 0 failed
at offset zero. Both it and [stale generation](stale.log) terminated
the job with status 2. [Missing worker](missing.log), [duplicate
hardware domain](duplicate.log) and [incorrect result](corrupt.log)
remained rejected. [Host regressions](host.log.gz) passed with the
optional RemoteOS SDL binary unavailable.

## Additional transport check

The [TCP rerun](tcp.log.gz) used the same host with six UCX TCP tag
configurations, no MPI shared-memory shortcuts requested, and the
rank 1 compute child kill. All nine results verified. Use a local
bridge interface appropriate to the lab for this software-only run.
Do not override MPI locality for hardware admission.

    export UCX_TLS=tcp,self UCX_NET_DEVICES=br0 UCX_TCP_BRIDGE_ENABLE=y
    export UCX_LOG_LEVEL=info MPIR_CVAR_NOLOCAL=1 OMP_DYNAMIC=FALSE LP_NUM_THREADS=1
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    cd _build/tmp/cm5-pool
    CM5_TILE_FAULT=remote timeout -k 4 90 mpiexec.hydra -n 6 ./check-inject software affine.spv

This does not test MPI supervisor loss, late joins, failover between
physical machines, Gigabit performance or any seL4 isolation property.
