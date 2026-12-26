# Dedicated disk runner for local QEMU

[Acceptance](../../acceptance.md#dedicated-portable-disk-runner) ·
[Runbook](../../runbook.md#disk-lab-without-a-checkout) ·
[Kit instructions](../../../../boards/qemu-aarch64/LAB.md)

## Inputs and decision

Use the trusted Linux x86-64 host and private temporary files described
in the runbook. The offline build base and source parent appear in
[versions.txt](versions.txt), parent first. The base received the
[overlay](final.sha256) on local NVMe. The two archived ARM virt
profiles remain fixed by [lab.sha256](../../../../boards/qemu-aarch64/lab.sha256).
The new compressed 8 GB desktop disk comes from
[kit jDGMGk](../arm-pressure/provision.json). Its GPT identity and
digest differ from the earlier XD1SPa disk. The Pi payload is excluded.

```sh
set -eu
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
make qualification-portable-kit
```

Set LAB_MEDIA_ROOT to the retained evidence directory when the media
are outside the build checkout. Verify the [archive](archive.sha256)
from an independent copy of its digest, extract and follow LAB.md.
This receipt applies to portable-475JjF. An independent rebuild may
have a different executable digest. Inspect [file hashes](files.sha256)
and compare the agentos-lab hash to every portable_runner_sha256 event.

The archive now ships a dedicated Cargo entry point. It does not use
the development CLI parser. The outer suite, guardian and inner scenario
must all select portable mode and supply the compiled desktop identity.
The controller and confined RPC helpers inherit their existing authority
checks, including their own input validation. The guest profile subprocess
only accepts the exact Buildroot capacity query used by the managed suite.
Helpers are directly reachable by the trusted local account. This code
adds no seL4 capabilities and does not sandbox the host operator.

## Controls

[Host checks](checks.txt) include integration tests of the actual lab
binary. The first policy run required module reordering. After correction
the host checks and the previously ignored SATA write test passed.
The final archive includes the voter port checks below.

For [refusals](refusals.txt) use the extracted kit after LAB.md setup.
On a private sparse copy of pc99.raw change byte 4096 to ASCII X. Supply
its actual digest and path through the two PC99 variables. Expect denial
before staging on all three suite entry points. Restore the approved
digest while retaining the changed copy. Expect a guardian failure for
cluster-nodes with installed desktop digest mismatch and no remaining
children. Earlier control attempts lacked the guest profiles and then
the survivor/display environment. Both stopped before disk verification.
The retained control used the extracted profiles and both variables.

## Fault found during the first package run

The [initial transport events](port-failure.jsonl) record API voters
0 and 1 both on port 36901 at different addresses. The [gateway
diagnostic](port-failure.txt) combines endpoint shape, distinct ports
and connect refusal into one error. Equal ports short-circuited the
check. There is no evidence of a successful unauthorized TCP connection.
The child exited before the planned supervisor cut. The initial
portable-CmEc1f package is superseded.

The Linux gateway restricts TCP connects by port number. The kernel
can allocate the same port to independent loopback addresses. The
[allocator](../../../../xtask/src/qualification/quorum/voter_ports.rs)
keeps candidate TCP sockets open until all six ports are distinct.
It fails on the 32nd collision and drops reservations on return.
The [persistence checks](../../../../xtask/src/qualification/quorum/persist.rs)
require distinct nonzero ports, TLS URL syntax and the original loopback
address order during verification and before reopen. Collision retries
only apply to fresh allocation. Operators must preserve the original
endpoint set during restart. A racing process can still take a port
between dropping the reservation and the etcd bind. Inspect startup
and transport evidence before admitting workloads. These controls rely
on a trusted and isolated lab host.

## Results for portable-475JjF

Each JSON file is a compact result. The matching JSON lines retain the
runner digest, transport records and selected boot, controller, recovery
and cleanup events from the qualification directory. Trials ran on one
Linux host with local etcd, QEMU and private regular files. Times include
setup and teardown under concurrent load. The desktop board is PC99.
The guest board is ARM virt. No physical cluster membership or live
migration follows from these tests.

| Test | Observation |
| --- | --- |
| [nodes](nodes.json) | Five boots, two restarts and a rejected clone |
| [gateways](gateways.json) | Two kills and two rotations, lost commands left unretried |
| [guest-io](guest-io.json) | Successful lifecycle and a separate lost create reply |
| [guest-recover](guest-recover.json) | Cold guest replacement with an inherited sector |
| [changed](changed.json) | Changed claim refused before retirement |
| [damage](damage.json) | Unexpected change to disk chunk 1023 |
| [desktop](desktop.json) | Installed desktop digest mismatch |
| [boot-disk](boot-disk.json) | ARM disk or firmware changed |
| [firmware](firmware.json) | ARM disk or firmware changed |

The five damage or claim substitutions above require nonzero exit.
The failing branch must occur after the supervised process dies.
The two ARM refusals use the same message. The selected fault is
determined by AOS_CLUSTER_GUEST_LOSS in the respective run. See
[loss.rs](../../../../xtask/src/qualification/quorum/membership/gateway/guest/loss.rs)
for the file selected and the condition for publication.

Both [claimed](claimed.json) and [written](written.json) returned
success with quarantine, seven reaped processes, no guest restart and
no slot release. [Restore](restore.json) took 105751 ms end to end.
The observer reaped seven processes and the second ARM boot ran a cold
replacement. This time includes the first boot and teardown. It cannot
be used as a recovery time objective or a migration pause.

All twelve final cases used the same executable digest, six distinct
startup ports and zero remaining children. No second ARM boot appears
in any of the five expected failures. The archived traces contain the
startup and rotation transport observations. Full commands, serial
captures and control logs remain under the private extracted kit's
_build/evidence directory on the test host.
