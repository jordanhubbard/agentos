# A delayed Arm control response · #468

[Criteria](criteria.md) · [Base](base) · [Helper](../../../../tools/management/node.c) · [Injection](../../../../xtask/tests/management/reboot.rs) · [Recovery](../../runbook.md#ssh-during-installation-and-after-boot)

After both workers retired on the second Arm virt boot, the lab stopped
the owned target QEMU process with SIGSTOP and confirmed the stop via
waitpid. The independent Linux manager continued serving pinned root
SSH. Its helper timed out waiting for STATUS 14. After SIGCONT the
lab attempted the same read-only request again. This is deliberate
fault injection at the end of the test. Never replay a command to
resolve uncertainty in operation.

On the [original helper](before.log.gz) the [second invocation](before.json)
returned success after the first died from SIGALRM (142). The private
[protocol](../../../../kernel/agentos-root-task/include/contracts/arm_port.h)
allows only one outstanding request. A granted STATUS consumes its
sequence. A duplicate must receive WRONG_SEQUENCE. The helper could
accept a delayed response and leave the channel out of sync.

Under the existing exclusive lock the helper now sets its file length
to one before the first write. It clears the marker only after validating
the reply and flushing local output, including valid policy refusals.
This can conservatively block a command that never reached the target.
The lock file belongs to one volatile manager. Root can bypass it and
SSH output may still be lost after local success. Follow the
[operator instructions](../../runbook.md) even if no marker remains.
No seL4 or physical platform behavior change is claimed.

## Reproduction

Use the [restart setup](../managed-reboot/) with fresh absolute output
directories and the pinned compact inputs. To reproduce the baseline
in a separate checkout, use the helper and C test from the recorded
base with this revision's Rust test. Expect the installed run to fail
at the second invocation. For the corrected runs use this entire tree.

    make GUEST_OS=none test-management-node
    MGMT_PROFILE=compact MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-arm-installed
    MGMT_PROFILE=compact MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-management
    make GUEST_OS=none qualification-management-reboot-replay
    cargo test --locked --offline -p xtask --test management --bin agentos-console
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Evidence

| Arm run | Last STATUS 13 | Second invocation after timeout | Delayed response |
|---|---|---|---|
| Prior installed | [12880,1,12883,3](before-last.json) | [exit 0](before.json) | Consumed |
| Corrected installed | [17977,1,17980,3](installed-last.json) | [exit 1](installed.json) | [39 bytes](installed.bin) |
| Corrected four-role | [9122,1,9126,3](full-last.json) | [exit 1](full.json) | [39 bytes](full.bin) |

Both corrected invocations produced no stdout. Only the test's
independent root read of the abandoned link collected the delayed
frame. The live test requires version 1, sequence 14, GRANTED, idle,
epoch 3, both workers retired and valid XOR. The subsequent
[offline test](final.log.gz) reconstructs every byte from the last
snapshot on that link and checks the original false success too.
Recorded bytes alone cannot prove process liveness.

[Component checks](component.log.gz) covered pre-open failure,
contention, clean reuse, short input, bad checksum, failed local
flush and a sentinel proving the helper left the next request region
untouched. The [installed test](installed.log.gz) passed in 71.36 s
and retained [disk identity](installed-result.json). [Host](host.log.gz)
passed 667 focused tests with 153 ignored. The [initial replay and
components](regress.log.gz) preceded the archive check. The final
run passed six console and eight management tests. Three live tests
are separately selected by the two Make qualification commands.

The [four-role run](full.log.gz) passed both live tests in 154.98 s
with [compact disk and writer pins](full-result.json). The [final host
rerun](host-final.log.gz) retained 667 passes and 153 ignored after
adding the offline check. The live tests used the same helper and
injection code. No physical devices were written.
