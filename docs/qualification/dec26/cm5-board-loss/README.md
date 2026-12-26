# Loss of a running agentOS compute board

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Harness](../../../../mk/qualification.mk) ·
[Coordinator](../../../../tools/cm5-pool/network.c) ·
[Linux PID 1](../../../../tools/cm5-pool/arm_init.c)

## Reproduce

Use the [seL4 guest setup and mixed-suite args array](../cm5-sel4/)
with the standard GNU/Linux timeout command. Run from the repository root.

    make test-cm5-arm CM5_ARM_CASE=sel4-board-loss "${args[@]}"
    make qualification-cm5-sel4 "${args[@]}"
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

Use distinct CM5_LAB directories to preserve both standalone and suite
results. The target creates only disposable boards and private links.
A Killed message during the board-loss test is expected. Require the
JSON verdict and the following evidence together.

## Fault sequence

1. Slot 2 runs in a single-vCPU Linux guest managed by the Arm seL4
   VMM. It computes step 5, corrupts the first word of its own result,
   sends a header and half the payload and stops its supervisor. PID 1
   waits inside the running guest.
2. The coordinator observes 2,752 buffered bytes, including the 20-byte
   header. All other tiles must complete. The harness reads the live CC
   console and checks the range and stopped supervisor before signaling
   the exact child QEMU PID. It requires wait status 137 and rejects
   a normal VMM stop or PID 1 exit.
3. The coordinator discards that partial response. Worker 0 must report
   the only successful retry at offset 2,732 for 1,366 words. The five
   survivors finish the next step without another retry. All six
   results must match the sequential oracle.

The fault and synchronization hooks are compile-time test features.
The scheduler, TLS deadlines and retry policy are unchanged. The guest
supervisor is deliberately paused before SIGKILL. This demonstrates
recovery of a pure map from an incomplete response during loss of its
board. It does not establish how quickly an unannounced network failure
is detected, recovery of private guest RAM, exactly-once side effects,
or native device isolation.

## Results

The standalone run and the full suite used identical worker executable
digests and different boot IDs. Both interrupted the same tile. Each
discarded 2,752 bytes and reported one retry. All four runs verified
each of 32,771 outputs at each of six steps with final sum 4,031,247.

| Case | Coordinator at shutdown | Evidence |
| --- | ---: | --- |
| Standalone board loss | 45.71 s | [build](bl1.log.gz), [CC](standalone/2.log.gz), [signal](standalone/cut.json), [retry](standalone/0.log.gz), [results](standalone/6.log.gz) |
| Suite ordinary | 18.33 s | [results](sel4/6.log.gz) |
| Suite peer loss | 45.85 s | [results](sel4-loss/6.log.gz) |
| Suite board loss | 52.31 s | [CC](sel4-board-loss/2.log.gz), [signal](sel4-board-loss/cut.json), [retry](sel4-board-loss/0.log.gz), [results](sel4-board-loss/6.log.gz) |

The [suite build](blall.log.gz) used the same SDK and topology as
the original seL4 guest qualification. Times are Linux uptime in the
coordinator under QEMU TCG, including boot and computation. The
30-second tile timeout was unchanged. These figures do not measure
migration pause time or predict physical performance.

The [network](boardloss1.log.gz) and [UBSan](boardloss-san.log.gz)
runs passed 16 scenarios each. The [host suite](host.log.gz) passed
with the optional RemoteOS SDL binary absent and its check skipped.
The [OS regression gate](gate.log.gz) passed 47 board checks, including
27 AArch64, 10 x86-64 and 10 RISC-V. The gate ran in a separate local
build copy. The dedicated suite above exercises the new case directly.
