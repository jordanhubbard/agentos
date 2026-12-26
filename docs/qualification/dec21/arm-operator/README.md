# Arm operator process loss

[Issue 454](https://github.com/jordanhubbard/agentos/issues/454) ·
[Acceptance](../../acceptance.md#arm-operator-process-death) ·
[Runbook](../../runbook.md#arm-cold-replacement-after-uart-loss) ·
[Trust](../../../TCB.md#qemu-arm-admission-port)

## Scope and ordering

The [custodian](../../../../xtask/src/qualification/arm/port.rs) holds
the QEMU child handle, QMP and the local three-voter store. It consumes a
dispatch permit and gives a separate operator the connected UART. The
operator has an empty environment. Its stdin is a private Unix socket
pair endpoint. Its stdout descriptor is the duplex UART. A two-byte
request carries worker 1 and the test phase. The operator verifies
initial status. In the active case it issues START once and checks
increasing progress. It writes an eight-byte little-endian count to the
control socket and waits without sending further board commands.

The custodian sends SIGKILL, checks the wait status and control EOF,
and requires QMP to report the board still running. It uses the
[existing exit protocol](../arm-repeat/README.md) with a full election
and a failed takeover while paused. The old serial log must agree with
the cut. Success requires clean replacement progress and retirement.
The count selects the injection point. Neither the count nor EOF
authorizes another execution.

The operator is trusted. The shared UID can bypass this separation.
The custodian remains alive, and losing that process still requires
the outer guardian to clean up. There is no claim of host fencing,
running-state migration or guest continuity.

## Trials

| Input and trace | Replies before kill | Recovery to progress µs |
|---|---:|---:|
| [Direct claimed](direct454-claimed.jsonl) | 0 | 1264472 |
| [Direct active](direct454-active.jsonl) | 4520 | 1306531 |
| [FAT claimed](fat454-claimed.jsonl) | 0 | 1682010 |
| [FAT active](fat454-active.jsonl) | 4512 | 2098290 |

Timing starts after the independent QMP liveness check and ends after
at least 4096 replies from the replacement. It excludes detection.
[Direct](direct454.json) and [FAT](fat454.json) each passed seven
cold replacements on a Linux x86-64 host with QEMU 10.2.1 TCG
Cortex-A57 and etcd 3.5.16. Use the [same commands](../arm-repeat/README.md)
with the updated runbook expectations. [Host checks](checks.txt)
include the separately selected SATA test. No target code changed.

## Portable regression

The private archive on madmax is
`_build/evidence/portable-vJSp6m/agentos-lab.tar.zst` (105260343 bytes).
Check [archive.sha256](archive.sha256) independently before extraction.
It is an emulator lab, separate from the admission diagnostics and
firmware tools. Follow the [kit build](../../runbook.md#expanded-portable-cluster-kit)
and [launch instructions](../../../../boards/qemu-aarch64/LAB.md)
using this archive digest. The source parent was 032efb262d.
The [selected overlay](lab.sha256) was checked in two local build trees
on scratch base 286709131b. Both builds produced byte-identical archives.
Narrative documentation followed testing.

The [first trial delta](first-delta.sha256) predates the descriptor
checks. [Direct and FAT tests](final-delta.sha256) used the final
code with earlier LAB.md prose. An initial packaging attempt retained
the earlier LAB.md when its overlay check failed. That archive was
excluded. Both counted builds used the updated instructions.

A new extraction passed internal hashes. The runtime PATH used the
[previous tool list](../portable-arm/runtime-path.txt), excluding
Git, cargo and compilers. Tests used local loopback. No external
network isolation is claimed. See [claimed](lab-claimed.jsonl) and
[active](lab-active.jsonl) alongside the subprocess records
[before START](operator-claimed.jsonl) and [under load](operator-active.jsonl).

All [eight base scenarios](results.jsonl) passed. The four Arm suites
exercised local authority, reconciliation, fencing and cleanup. The
four cluster scenarios covered nodes, gateways, guest I/O and cold
guest recovery with installed disks. Each scenario owned separate
processes. Some ran concurrently on this host. The additional guest
damage and supervisor-loss options in LAB.md were outside this run.
Neither guest scenario exercised migration.
