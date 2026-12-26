# Six-worker ordered compute test

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Build and API](../../../../tools/cm5-pool/README.md) ·
[Criteria](criteria.txt) · [Versions](versions.txt)

One x86-64 Linux host, six MPICH processes, four OpenMP workers per
process. Each [verified map](pass.jsonl) compared all output words with
the serial reference. Three sizes, three stages per size, 36 total
software Vulkan dispatches. Neither distinct physical cores nor six
independent GPUs are established by these counts.

The [first run](initial.log.gz) passed the positive jobs but lost the
expected failure message on MPI_Abort. The revised admission checks
finalize collectively on the tested topology errors. [Rerun](first-pass.log.gz)
passed with [missing worker](missing.log), [duplicate shared domain](duplicate.log)
and [changed result](corrupt.log) all rejected. [Host regression](final-host.log.gz)
passed, optional RemoteOS SDL binary absent. No native OS change.

Packages were locally extracted with apt-get download and dpkg-deb -x.
The Make invocation used GCC, explicit MPICH include/library paths,
-lmpich -lvulkan, LP_NUM_THREADS=1 and UCX_TLS=self,sm,tcp. A normal
MPICH development install supplies the compiler wrapper.

For a separate same-host TCP exercise, the loopback attempt and the
default bridge selection both [failed](transport-failures.txt). Enabling
bridge selection in the UCX process worked. No interface changes.
The following environment applies only to the software run. Never
override locality for hardware admission.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json LP_NUM_THREADS=1
    export UCX_TLS=tcp,self UCX_NET_DEVICES=br0 UCX_TCP_BRIDGE_ENABLE=y
    export UCX_LOG_LEVEL=info MPIR_CVAR_NOLOCAL=1
    timeout -k 4 60 mpiexec.hydra -n 6 runs/check software runs/affine.spv

Here runs is the CM5_LAB build directory. The [first TCP run](net.log.gz)
passed all nine checks but reported a peer reset at shutdown. The
[repeat](net2.log.gz) recorded six TCP tag configurations and passed
all nine checks without that diagnostic. No external network throughput,
speedup, CM5, rendering, native GPU isolation or failover claim.
