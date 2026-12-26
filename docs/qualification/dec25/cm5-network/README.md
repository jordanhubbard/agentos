# Supervisor loss during a distributed compute map

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Plan](criteria.txt) · [Operator instructions](../../../../tools/cm5-pool/README.md) ·
[Versions and hashes](versions.txt) · [Full run](test3.log.gz)

The [previous MPI experiment](../cm5-scheduler/README.md) required
each supervisor to stay alive. This test uses an independent coordinator
and six worker processes on one Linux host. It uses TCP loopback with
mutual TLS, real OpenMP work, Mesa software Vulkan and the same
[application](../../../../tools/cm5-pool/check.c). Each accepted map
preserves input order. The application compares every word with a
sequential calculation. Timing and throughput on six CM5s remain unknown.

## Results

|Scenario|Expected behavior and observed evidence|
|---|---|
|[Ordinary](ordinary-root.log)|The build without fault hooks completed nine maps with all six workers and zero retries.|
|[Coordinator identity](wrong-server-root.log)|A trusted worker certificate presented as coordinator failed the [client handshake](wrong-server-0.log). No worker joined.|
|[Admission and rejoin](rejoin-root.log)|Refused a wrong slot, duplicate live identity, different shader and untrusted certificate. A replacement with slot 1's credential joined after map 5 and completed work in every remaining map.|
|[Continued absence](degraded-root.log)|The five survivors finished the interrupted map and all four following maps. No replacement was launched.|
|[Stale completion](stale-root.log)|A prior map number aborted processing at the header comparison. Only four earlier maps verified.|
|[Paused supervisor](pause-root.log)|The other 23 tiles completed before the 30-second deadline expired. The missing tile ran elsewhere and all nine maps verified.|

The [test harness](../../../../tools/cm5-pool/test_network.c) requires
a real SIGKILL exit for the lost supervisor in rejoin and continued
absence. Both deaths occurred after the supervisor deliberately changed
the first result word and sent [half the payload](rejoin-1.log).
The coordinator discarded 16,406 bytes including the receipt. Offset
8193 of map 5 was retried once. A separate SIGSTOP kept that connection
open during the pause test. The harness killed the stopped supervisor
after the coordinator finished. These cases do not establish fencing
for jobs with side effects. A lost machine might still be computing.

## Regression and reproduction

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-pool
    make test-host

Use a fresh CM5_LAB directory for each retained run. The test runner
generates temporary Ed25519 credentials for the loopback test only.
No private key is part of these receipts. The [MPI regression](mpi.log.gz)
passed after [fixing the missing launcher object](first-link.log.gz).
The [initial network verifier](test1.log.gz) expected six tiles in
map 7, but the [actual map](first-rejoin.log) contains 24. The final
verifier checks the total and every worker's participation across
all nine maps. [Host regression](host.log.gz) passed with optional
RemoteOS SDL skipped because its binary was unavailable.

The scheduler, launcher and test application are shared by both
transports. These tests cover a trusted Linux compute service only.
They do not provide isolated GPU assignment, native seL4 enrollment,
arbitrary membership expansion, physical host failure, credential
revocation during a job or coordinator recovery.

The [first sanitizer build](global-flags.log.gz) set CC globally.
This instrumented native dependencies of xtask and failed to link before
any scenario ran. Limiting instrumentation to the pool executables
[passed all six scenarios](sanitized.log.gz) with no UBSan reports.

    make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
