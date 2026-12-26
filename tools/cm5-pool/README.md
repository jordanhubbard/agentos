# One ordered map across six CM5 workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Public API](pool.h) · [Example](check.c) · [Scheduling and failure tests](../../docs/qualification/dec25/cm5-scheduler/)

The application supplies a pure transform and a single entry point. Only
the coordinator calls pool_main. The runtime distributes work and returns
results in input order. No worker address, rank, Vulkan device or MPI call
appears in application code.

    pool_map(CPU_ONLY, input, output, count);
    pool_map(CPU_THEN_COMPUTE, NULL, output, count);

NULL input generates work locally from the global index with zero input
value. The second form runs the CPU transform followed by a local compute
dispatch before gathering. The intermediate array stays on the worker.
The example shader reads and writes a storage buffer at set 0 binding 0,
one unsigned 32-bit word per invocation, local size one. Input and output
are disjoint. One call takes 24 to 393210 words. A pure callback must use
only its arguments and immutable code or data available on every worker.

## Architectural boundary

[ElixirSSI's scheduler](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/sched.ex)
maps a collection while hiding placement, reevaluating membership and
limiting outstanding items per node. It can retry failed work. Its
[Mandelbrot example](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/demo/mandelbrot.ex)
illustrates why irregular tiles benefit from dynamic scheduling.
This independent C experiment places tiles on available workers within a
fixed set of six MPI supervisors. It does not embed BEAM, provide
ElixirSSI filesystem or process services, or move running threads.

## Scheduling and failures

The [coordinator](pool.c) partitions each map into 6 to 24 contiguous
tiles with at least four elements each. Every supervisor starts with
one tile. The next available supervisor receives another until the
queue empties. Only one tile can be outstanding per supervisor.
The coordinator also runs tiles while polling remote completions.
It checks the sending rank, map sequence, offset, length, attempt
and received word count before accepting remote work. Completion order
does not change array order.

Each [compute process](compute.c) maps a fresh anonymous file containing
the tile and executes the trusted callback with four OpenMP threads.
A signaled process loses its output. The supervisor that ran it sits
out the rest of the map. The coordinator requeues the same range once
from original input. The application must preserve that input until
return. No worker may rely on previous process state or external side
effects. A rejected computation, stale receipt, exhausted retry or
unavailable pool aborts the job. Discard partial results. The per-tile
alarm is 20 seconds and the Vulkan fence timeout is 10 seconds.
The outer timeout also bounds MPI startup and communication.

This handles compute process failures while all supervisors are alive.
Loss of an MPI rank, host or coordinator still requires job restart.
The shared file and child process are trusted. Neither provides sandbox
isolation. Pure transforms may run twice. A clean exit alone cannot
detect a wrong answer, so the example checks each output independently.

Six [CM5s](https://www.raspberrypi.com/products/compute-module-5/) offer
24 Cortex-A76 cores and six local graphics engines. The intended interface
offers one service. Each module owns its RAM and an independent device.
The [Mesa V3DV path](https://docs.mesa3d.org/drivers/v3d.html) needs the
Linux DRM stack. This is an optional Linux qualification tool, outside
native agentOS. Trust all ranks, the operator-provided SPIR-V module,
MPI transport and the network. MPI membership is not authentication.
No tenant-supplied code, device passthrough or untrusted peers.
No changes to seL4, guest images, capability distribution or device TCB.

On Gigabit Ethernet each 1,000,000-byte transfer on one link takes at
least 8 ms before overhead. Prefer large independent tiles, generate
inputs locally where possible and return only needed results. The root
link and slowest tile can limit throughput. Each tile recreates Vulkan
objects. This is a correctness test. RAM size remains undecided. Choose
from the largest per-node working set including replicated inputs, OS
and driver memory, local scratch, output and coordinator headroom.

## Local Linux validation

Install GCC with OpenMP, MPICH and development headers, Vulkan loader and
headers, Mesa software Vulkan and SPIRV-Tools. MPICH supplies the Hydra
launcher. The Linux worker needs procfs, memfd and glibc support for
posix_spawn_file_actions_addclosefrom_np. On the tested x86-64 Ubuntu host run

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-pool

The loader manifest location varies by distribution. Use the local
llvmpipe manifest. The software test accepts only Mesa llvmpipe on a CPU
device. Inspect pass.jsonl and the per-scenario logs under
_build/tmp/cm5-pool. The tests require six MPI ranks, four participating
OpenMP threads per rank, ordered CPU results, two forms of CPU plus
compute, an uneven partition, and minimum and maximum inputs. Jobs run
under a timeout. Missing ranks, co-located hardware ranks and a corrupted
output must fail. A separate check-inject executable delays or kills
compute children and corrupts a completion header. A timeout is never
a passing denial. Keep fault injection out of hardware measurements.

## Physical validation remains open

On six dedicated Linux CM5s verify board identity, thermal stability,
driver version and GPU access locally. Build the same revision on each
using make build-cm5-pool and stage the executable at the same path.
With a trusted isolated MPI fabric and one address per line in hosts,
run from a directory containing the staged binaries and shader

    timeout -k 5 120 mpiexec.hydra -f hosts -ppn 1 -n 6 ./check v3dv affine.spv

The runtime requires one rank per MPI shared-memory domain in this mode
and selects only Mesa V3DV integrated GPUs. That check alone cannot
attest a physical board. Retain per-node evidence, CPU and GPU utilization,
link traffic, wall time and equivalent one-board results. Failure aborts
the job. Discard partial output. Before agentOS admission require
authenticated membership, fenced job ownership, per-tenant reservations,
DMA containment and authorized local GPU service access. The current
two-slot capacity store must not be relabeled as a six-node scheduler.
