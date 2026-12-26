# AgentOS guest in a heterogeneous compute pool

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Make harness](../../../../mk/qualification.mk) ·
[Guest profile template](../../../../tools/cm5-pool/worker.toml.in)

## Reproduce

Use the [mixed suite setup](../cm5-mixed/README.md#reproduction) through
the Bash args array. Use a private checkout with the agentOS SDK, submodules,
Ubuntu 26.04 desktop Arm64 ISO and extracted kernel in the standard Ubuntu
profile cache. The test uses jq, xxd and Linux coreutils. Run from the
repository root. Allow space for two gigabytes of board RAM plus six
512 MiB QEMU machines and the build.

    make fetch-guest GUEST_OS=ubuntu
    make qualification-cm5-sel4 "${args[@]}"
    make qualification-cm5-mixed "${args[@]}"
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

These original cases write under CM5_LAB/arm/{sel4,sel4-loss}. The suite
also runs a [later board-loss case](../cm5-board-loss/). Each case stages
its own temporary profile and build directory. The guest kernel and
device tree have fixed SHA-256 pins. Padding the newc archive to 16 MiB
keeps the DTB end address at 0x51000000. The test hashes the archive
after adding the slot credential and issuance time. This detects
substitution during staging and depends on the build host. No test
keys belong in published receipts. After an uncatchable interruption,
treat surviving temporary images as sensitive and retire the test CA.

## Boundary

The QEMU Arm virt board runs the release seL4 MCS kernel on one
Cortex-A57 under TCG. The VMM starts Ubuntu on one vCPU with 512 MiB.
Four OpenMP threads share that vCPU. The guest sends through libvmm,
net_virt and net_pd to MMIO bus 16. No direct mapping of that device
into the guest is needed. The guest's hvc0 output reaches serial_virt
and the host reads it via CC after the VMM reports guest stop. The
coordinator and remaining workers use the mixed suite's direct Linux
boot. The loss case powers off x86 worker 1 during a partial reply.
The CPU test uses an explicit two-second settling delay before the
nested worker connects. It retains the existing TLS and tile deadlines.

## Development failures

The first DTB check rejected the stock Ubuntu digest after the initrd
size and boot arguments changed. The generated test DTB was inspected
and pinned independently. Early attempts saw TLS authentication failures
during startup. A prototype Make condition also expanded shell variables
as Make variables and fell through to direct Linux boot. Those passes
are invalid. The harness now independently requires a board PID, VMM
and network markers, CC console output and a clean guest stop.

The [first integrated run](diagnostics/sc2-2.log.gz) timed out
connecting. The next [guest log](diagnostics/sc3-2.log.gz) and
[coordinator log](diagnostics/sc3-6.log.gz) show a handshake failure.
The board now listens on its private link first. The coordinator starts
when the VMM starts Linux. Issuing the coordinator certificate after
embedding the worker timestamp could put it outside the validity window
during a cold build. Slot 2 now packages last and OpenSSL checks both
leaves at that timestamp before building the board.

## Results

Both cases passed in the [suite log](sc4.log.gz). The
[normal coordinator](sel4/6.log.gz) and [loss coordinator](sel4-loss/6.log.gz)
each verified six steps of 32,771 points and final sum 4,031,247.
Slot 2 completed one tile per step in both cases. The [loss run](sel4-loss/1.log.gz)
cut slot 1 on step 5 at offset 1,366. The coordinator discarded 2,752
partial bytes, retried one tile and finished step 6 without a retry.
Guest-reported coordinator uptime at shutdown was 16.63 s and 48.68 s
respectively. These are single TCG observations, unsuitable for capacity
or migration estimates.

| Evidence | Ordinary | Interrupted |
| --- | --- | --- |
| Board and device paths | [serial](sel4/sel4.log.gz) | [serial](sel4-loss/sel4.log.gz) |
| Worker transcript | [CC](sel4/2.log.gz) | [CC](sel4-loss/2.log.gz) |
| Resolved profile | [TOML](sel4/worker.toml) | [TOML](sel4-loss/worker.toml) |
| Verdict | [JSON](sel4/result.json) | [JSON](sel4-loss/result.json) |

The [direct mixed CPU regression](sc4reg.log.gz) passed both cases.
The [host suite](host.log.gz) passed with the optional RemoteOS SDL
check skipped because its executable was unavailable.

The [OS gate](gate.log.gz) passed 47 board checks in a separate local
build copy of the pre-fixture OS baseline (27 AArch64, 10 x86-64 and
10 RISC-V). That run started before the Make fixture changes. It does
not exercise the new target. The dedicated runs above exercise the
changed harness and PID 1. No kernel, driver or VMM source changed.
