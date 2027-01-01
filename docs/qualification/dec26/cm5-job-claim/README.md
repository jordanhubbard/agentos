# Concurrent CM5 checkpoint copies

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Coordinator](../../../../tools/cm5-pool/checkpoint.c) ·
[Fault injection](../../../../tools/cm5-pool/test_job_claim.h) ·
[Recovery](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)

On Linux x86-64 the six local TLS workers used software Vulkan. The test
stops the coordinator after verifying the sixth reply, before accepting
it. It copies the roster and five saved records into independent files.
The directory lock still protects the original. At 5c623de0 the copy
[opened a second listener](before.log), failing the [new assertion](before.log.gz).

The updated coordinator binds a process-lifetime abstract socket after
generating a fresh job ID and before publishing the roster. On restart it
binds after verifying the saved roster and optional external ID, before
any revision update or TCP listen. The test requires all of these outcomes.

1. The [copy](job-seed-automatic.log) cannot start automatically while
   the [first coordinator](job-seed-root.log) is stopped.
2. After that coordinator finishes, [start the snapshot](job-owner-copy.log)
   without workers. The [original directory](job-owner-pinned.log) with
   the correct ID must now fail before opening a port.
3. A [different job](job-owner-independent.log) must still open a port.
   Kill both listeners with SIGKILL and reap them. [Restart the original](job-resume-root.log)
   and require the same ID, six restored tiles and zero dispatches.

[48 job and revocation scenarios](final.log.gz) and [host tests](host.log.gz)
passed. Reproduce with the dependencies in the [selection test](../cm5-job-selection/).

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 8-15 make test-cm5-jobs test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 8-15 make test-cm5-members test-cm5-buffers qualification-cm5-network GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 0-7 make test-host

The socket excludes cooperating processes only within one Linux network
namespace. It provides no durable ordering of snapshots. A local process
can squat on the name. Neither an external host fence nor protection
against sequential rollback follows from this test.

The [48 network regression cases](net.log.gz) and [mixed QEMU CPU runs](mixed.log.gz)
passed. Follow the [mixed reproduction procedure](../cm5-mixed/#reproduction)
through make qualification-cm5-mixed. Each run booted seven guests.
The [normal run](mixed-coordinator.log.gz) verified six maps. The
[worker loss run](mixed-loss-coordinator.log.gz) retried once on map five.
These two runs cover mixed-worker compatibility without checkpoints.
