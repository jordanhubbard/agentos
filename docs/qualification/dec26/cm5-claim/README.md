# One hardware worker across independent Linux jobs

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Thread placement](../cm5-pinning/) ·
[Admission contract](../../../../tools/cm5-pool/README.md#worker-admission)

## Failure and acceptance

Two separately listening TLS coordinators [admitted slot 0](before/exclusive-root.log)
and [admitted slot 1](before/exclusive-other.log) from the same Linux boot.
The first supervisor was stopped with SIGSTOP while retaining its connection.
The [new test against the original worker](before/build.log) failed.
Neither coordinator saw a duplicate within its own roster.

Require refusal before a rival connects, including when the first
supervisor is stopped. Permit readmission after the final holder exits.
If the supervisor dies during spawn, require exclusion through child
exit and rejection of work by that orphan. Keep coordinator duplicate
detection, software oversubscription and the six-board workload.

## Implementation and recovery

[launch.c](../../../../tools/cm5-pool/launch.c) takes a Linux abstract
Unix stream socket name before the disposable resource probe in
worker_ready. This is the shared MPI and TLS path. Binding is atomic
and the socket never listens. The scope is one Linux network namespace.
The name is constant across job credentials, applications and slots.
There is no coordinator override in production.

The supervisor retains the descriptor across tiles and idle periods.
It places the claim above both fixed descriptors before arranging spawn.
The hardware child receives its private work page on descriptor 3 and
its claim on 4. Software children receive only the work descriptor above
standard I/O. [compute.c](../../../../tools/cm5-pool/compute.c) sets
close-on-exec on the inherited claim before transforms. When the final
copy closes the kernel releases the name. A failed probe stops the job.
Wait for supervisor and child exit before retrying with a fresh process.
A timeout or network disconnect alone cannot release this claim.

Use only updated, cooperating workers in one namespace per board.
A peer can lie about boot identity. Another namespace, an uncooperative
local process or a software job can still run on the same machine.
Any local process able to bind the name first can block admission.
This rule provides no CPU-time guarantee, GPU reset, DMA containment,
quorum storage fence or seL4 device authority.

## Results and reproduction

The orphan observation below predates [pre-exec cleanup](../cm5-supervisor/).
The updated test holds the pipe open through automatic child termination.

On one Linux x86-64 host use the [CM5 prerequisites](../cm5-pinning/)
with four available logical CPUs for admission and fresh private
CM5_LAB directories per suite. Run hardware-profile tests sequentially
within a namespace. The coordinator tests use disposable Ed25519
credentials and loopback. No physical accelerator is needed.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 8,10,12,14 make test-cm5-same-boot test-cm5-affinity
    taskset -c 8,10,12,14 make test-cm5-affinity CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'

* [Production network test](after.log.gz) stopped the [accepted worker](after/exclusive-root.log).
  The [rival](after/exclusive-busy.log) failed locally despite an injected
  environment setting. Only after SIGKILL and reap did the
  [second coordinator](after/exclusive-other.log) admit its replacement.
  No maps ran in this two-coordinator test.
* The separate fault binary binds a different test name on request
  to exercise the second layer. The [coordinator](after/same-boot-root.log)
  refused the same boot ID over authenticated TLS. No real namespace
  split or network partition was involved.
* [test_affinity.c](../../../../tools/cm5-pool/test_affinity.c) holds a
  real spawned child on a pipe before the parent-death check. A subreaper
  kills the supervisor, observes its orphan still running, and cannot
  acquire another claim. Releasing the pipe causes the parent check to
  fail with exit 3. After reap a new probe succeeds. That case and all
  seven placement tests also [passed under ASan and UBSan](san.log.gz).
* [Seven Arm QEMU boots](arm/) ran the [capacity suite](arm.log.gz)
  with six independent Linux workers. Each rejected three CPUs first,
  then joined with four. The CPU-only v3dv profile verified six stencil
  steps. See the [cross build command](../cm5-pinning/#reproduce).
  No shader ran in this test.
* [MPICH 4.3.2](mpi.log.gz) passed nine verified maps, the CPU-only
  contract, four expected rejections and nine fault cases. Co-located
  ranks hit the [existing MPI domain check](mpi-duplicate.log) before
  local readiness. This did not exercise two physical MPI jobs.
  [Host regressions](host.log.gz) passed with the live SDL helper,
  548 main xtask tests passing and 22 ignored.

For distribution-installed MPICH use the Make defaults. In this run
MP contained the extracted package's usr prefix with bin on PATH
and lib/x86_64-linux-gnu on LD_LIBRARY_PATH.

    taskset -c 0-15 timeout -k 15 300 make qualification-cm5-pool CM5_CC=gcc CM5_CFLAGS="-I$MP/include/x86_64-linux-gnu/mpich -L$MP/lib/x86_64-linux-gnu" CM5_LIBS="-lmpich -lvulkan"
    taskset -c 16-23 make qualification-cm5-network
    make test-host

All 32 [TLS scenarios](network.log.gz) passed on the final build.
The [missing accelerator](missing-gpu.log) was rejected during physical
device selection. Software Vulkan ran on Mesa lavapipe. No physical
GPU or performance claim follows.
