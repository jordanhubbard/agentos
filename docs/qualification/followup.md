# December 20 lab follow-up

Read with [acceptance](acceptance.md), [prior results](results.md) and the
[runbook](runbook.md). Local logs below are under
`_build/evidence/dec20-followup/`. Run receipts contain original private
build paths. A modified scratch tree records its base revision and the
changes in events.jsonl. These tests establish no new formal assurance.

## First machines

The proposed two-node lab is Raspberry Pi 5B plus HP All-in-One Desktop
24-cb1xxx. An SSH inventory of the running HP after host-key confirmation
found board 89DC, F.10 firmware dated 2022-06-16, AMI UEFI 2.70 x64,
Secure Boot disabled, AMD Ryzen 3 5425U (8 logical CPUs), 7465832 KiB
Linux MemTotal and Omarchy Linux 7.2.15-1. No software was installed.
Read DMI fields from /sys/class/dmi/id, `lscpu`, /proc/cpuinfo,
`bootctl status`, /sys/firmware/acpi/tables, `lspci -nn`, /proc/consoles,
USB sysfs IDs and PCI iommu_group/reset_method. Omit machine identifiers.

|Boundary|Read-only evidence|Admission consequence|
|---|---|---|
|Virtualization|svm, npt, avic, nested kvm_amd enabled, /dev/kvm present|No VMX. The agentOS Intel guest profile is incompatible. No SVM VMM tested.|
|DMA|IVRS, AMD 1022:1631, 21 Linux groups. No DMAR observed.|Linux groups cannot establish isolation after reboot into seL4. No PCI assignment.|
|I/O|Realtek 10ec:8168 group 10 bus reset, 10ec:c821 wireless, KIOXIA 1e0f:000c group 12. Two 1022:1639 xHCI controllers in groups 16 and 17.|No drivers qualified. Leave both internal disks untouched. No Ethernet handoff.|
|Console|tty0, amdgpudrmfb, no SPCR, DBG2, PNP0500/1 or attached ttyUSB/ttyACM. USB sysfs showed keyboard, mouse, hub, camera and Bluetooth.|USB console unqualified. Require a post-kernel diagnostic channel before relying on physical evidence.|

Run `make qualification-pair`. [Receipt](dec20/pair-hvmS9m.json) and
[hashes](dec20/pair-hvmS9m.sha256) describe an earlier bundle. See the
[PC99 display trial](results.md#pc99-display-trial) for the newer media.
The older pair-dz8sRD predates the GRUB console change. The current
`pc99/events.jsonl` records successful Q35 optical, USB and GPT tests
and refusal of a modified nameserver. An initial cpu_out trace attempt
produced no bytes. The additional EPYC-Rome-v2 TCG test observes port
writes using isa-debugcon without a 16550. It reached five signed PD
starts and root fault wait in 4738 ms including QMP quit. See
[media.rs](../../xtask/src/qualification/media.rs) and keep its CPU
feature warnings. Firmware text alone cannot pass this test. The
[upstream hardware matrix](https://docs.sel4.systems/Hardware/) gives
no assurance for this particular AMD board. The Pi filesystem receipt
and AArch64 virt boots have the [previous limits](arm-checkpoint.md).
A separate [UEFI writer](runbook.md#usb-firmware-inventory-and-diagnostic-installation) now provisions diagnostic targets under QEMU. There is no physical qualification, membership service on these images or
cross-ISA migration. A future controller should schedule by ISA and
machine model, with same-model peers needed for migration.

## Evidence against the open ledger

|Scope|Observation and remaining risk|
|---|---|
|SDK and RISC-V|5d463adeec selects the published v0.7.0 archive. Fresh install, existing-cache preservation, vendor check and negative missing-file probes passed. Initial formatting gate failed. After correction gate2.log recorded 25 AArch64, 10 x86 and 10 RISC-V passes, including nine RISC-V PDs. That run used the earlier Make guards with all boards present.|
|Release evidence|8c75a01d5c. Reproduced refusal with gh 2.108.0. `make release-verify RELEASE_VERSION=0.7.0` passed on gh 2.46.0 and 2.108.0 against tag 6616cc8251 and all eight assets. ansi.log tests changed, stripped and truncated evidence. No release or receipt was modified.|
|Observer, lending, faults|cf26468dc0, 0f748fdf3b, 876c24c140, fff9ab125b and gate2.log. Root retains the badged probe endpoints for both T5 and T6. See the installer and fault handler in kernel/agentos-root-task/src/main.c. The parent still selects the child TCB. T7's Tauri consumer is absent and repository rules exclude adding it. An external consumer needs its own audit.|
|Planned media and cleanup|7c1e91c6ab and 5a1f42623d. Both planned acquisition tests passed in planned.log. An isolated clone passed `make test-build-layout test-vnet-host test-vnet-store`, then `make clean` removed its output tree. Preserve evidence elsewhere before using clean.|
|Network|b1dfc476e9, acdf31f609 and [VNET contracts](../VNET.md). acl.log and services.log cover actual CC graph replacement, overlap, lease renewal and DNS, restored routing, reboot, detach and guest recreation. The services run preceded the broadcast MAC adjustment. final-gate.log reached 44 board passes before a collision with the services run on an unused SSH port. The fixture now disables forwarding.|
|M5/M7|[Initial failure](dec20/cluster-WIEDCd.json) exposed different lease grant and remaining TTL field names in etcdctl 3.5.16. [Rerun](dec20/cluster-6IuXz9.json) passed. An owner CAS records an audit transition and creates an independent leased cooldown in the same transaction. Fresh etcdctl processes verified matching revision 6, 329 seconds remaining and refusal of a reverse CAS despite valid ownership. The durable store is disposable after each test. One controller and one workload only. The owner never expires with the cooldown. This does not test controller takeover, full TTL expiry, physical fencing or an externally protected audit store.|

The local refs.tsv inventory compares 284 remote refs, five local branches
and 20 worktree entries to main 5f075df625. Its columns give head, name,
classification and a merged PR containing that head where found. Of 187
unique heads, two were ancestors and 38 matched merged PR heads. Three-way
merge-tree trials found two empty results, this qualification branch, one
recovery archive and 143 conflicts. Of those conflicts 115 heads occur
in merged PR history. That fact alone cannot prove cumulative equivalence
after squash or subsequent changes. The remaining 28 need individual
conflict review. Leave preserved worktrees, PRs, bundles and stashes intact.
No remote main changes or task closures are implied.

## Local transfer experiments

Use the [checkpoint prerequisites](arm-checkpoint.md) and the
[cluster dependencies](runbook.md). Run one command at a time in an
isolated checkout. The three etcd 3.5.16 processes use mutual TLS and
temporary data directories. See the [upstream transaction and lease
semantics](https://etcd.io/docs/v3.5/dev-guide/interacting_v3/).

|Command|Result and observed interval in ms|
|---|---|
|`make qualification-checkpoint`|[Active TCP](dec20/checkpoint-nVe80x.json) 3053 from suspend to resume acknowledgement, 5986 for the challenge.|
|`make qualification-checkpoint-idle`|[3048](dec20/checkpoint-idle-Qd3I1j.json), [4054](dec20/checkpoint-idle-czpyuK.json), [3954](dec20/checkpoint-idle-jG1rZt.json), [3934](dec20/checkpoint-idle-QCJDgw.json) to acknowledgement while withholding the HTTP tail. Only the first completed unassisted. Challenges took 7632–8046.|
|`make qualification-checkpoint-abort`|[Before commit](dec20/checkpoint-abort-9bi6yA.json) the receiver was discarded. Source acknowledgement after 1393.|
|`make qualification-checkpoint-quorum`|[Commit](dec20/checkpoint-quorum-A7HZvv.json) with an independent disk copy, owner transaction after source exit and before target execution. 2319 stop to running, 3505 suspend to acknowledgement, 6948 for the challenge.|
|`make qualification-checkpoint-loss`|[After commit](dec20/checkpoint-loss-ipWk5E.json) killed the paused target, checked both processes exited, both disk hashes at the cut and rejected a stale rollback. Recorded owner target-2. Zero running writers. No automatic recovery.|

The HTTP connection, RAM token, guest uptime and read/write probes cover
one AArch64 guest on an emulated board. These timings include harness
work and differ from guest-visible network downtime. QEMU transfers
the complete virtual board over a local channel. The per-guest export
remains `restorable: false`. A process exit on one controller is a local
fence only. This does not establish exclusive writes on distributed
storage or resilience to a controller crash. Retain both disks and
isolate both nodes on ambiguous ownership in a future deployment.

The initial idle tests repeatedly lost the greeting. A saved PC of
0xffc00111d0 mapped to the instruction after WFI in the SDK release
kernel idle thread. That observation cannot identify the lost interrupt.
CC now acknowledges and rechecks the control ring before waiting while
disconnected. A bounded session handshake can retry before RESUME.
The harness never retries an ambiguous RESUME. For the idle case after
one second it also sends eight zero bytes to the emulated host PL011
through a private receiver socket, then closes it. Holding the socket
open stalled subsequent serial output in three earlier runs. Four
longer-timeout pulse trials passed with higher pause cost. See local
idle*, attach*, irq*, retry*, wake*, pulse* and latest-* logs.
Authentication remains mandatory. The wakeup requires emulator access.
Keep host register captures and raw guest data private.

## Service pressure and tracing

Run `make test-child-spawn QEMU_TEST_TIMEOUT=180`, `make test-log-rings`,
`make test-log-isolation` and `make test-serial-isolation`. All passed in
the AArch64 lab. The last three ran independently. In the [child
fixture](../../tests/child-spawn/parent_pd.c), the parent checks real serial
status with and without a ring append and an immediate notification.
Order alternates per generation while the child's untyped pool is exhausted.
The host requires 100 consecutive pairs and one matching collector line per
generation. Bounds use the 62.5 MHz virtual platform counter, including
scheduling and emulator effects. The final negative tests reject missing
origin labels, duplicates, out-of-order samples and hits at the deadline.

[Original direct timing](dec20/peer-costs.json) in recheck.log and child-spawn.serial
gave 30.25 versus 126.73 microseconds median and 99.65 versus 360.11
microseconds p99. All calls were below one second. **Cost failed** with
76.1% loss in reciprocal median rate and 261.4% higher p99. Earlier runs
in peer2.log and stalled.log also exceeded both limits. This measures a
synchronous notification path in one QEMU boot per run. It does not
measure 30 independent workloads or a standalone tenant's scheduling budget.

With notifications withheld the parent filled its own 4079 usable bytes.
The collector tail stayed unchanged through another successful service call.
The harness required a report of exactly 32 rejected writes and the next
message after drain resumed. A deliberately stalled producer notification
cannot demonstrate collector process restart. Labels and loss counts alone
cannot authenticate a hostile producer. Test authenticated readers, process
death and bounded asynchronous batching before closing M2/M3.
See the [separate batch trials](trace-batch.md) for ordered per-call outcomes.

## Final source checks

The [27 changed implementation files](dec20/followup-source.sha256)
from 334709281c to 6bf8e6a1c7 compared byte for byte with the final lab
checkout. Run `sha256sum -c docs/qualification/dec20/followup-source.sha256`
at repository root. `make policy-check`, `cargo test -p xtask` (176 + 2)
and `make test-host` passed. The negative helper compilation failure is
intentional. See policy-after.log and geometry.log. The optional
`cargo fmt --all --check` exposed pre-existing workspace differences and
the new peer test needed formatting. After formatting xtask its scoped
check passed. `cargo clippy -p xtask --tests -- -D warnings` still failed
with 40 errors. All 41 reported source locations trace to lines present
before this series (clippy.log and lint-attribution).

A second validation of the exported split rings checks readiness, index
and queue size bounds, alignment, entire regions including event fields
and overlap across all five queues. See [the implementation and negative
cases](../../xtask/src/qualification/handoff/checkpoint.rs). The [ordinary
transfer](dec20/checkpoint-8n3USD.json), [post-commit failure](dec20/checkpoint-loss-Qgw15V.json)
and [quorum transfer](dec20/checkpoint-quorum-hOX8Aq.json) passed with these
checks. The last test took 3557 ms to resume acknowledgement and 8063 ms
through the challenge. The [ordered events](dec20/quorum-order.jsonl)
show source exit, target ownership, replay denial, cooldown denial,
both processes gone and finally release. QEMU's internal downtime field
omits the surrounding suspension and storage work. The separate
[cluster run](dec20/cluster-3AteSS.json) exercised leader loss and lack
of a majority without an attached workload disk.

`make gate QEMU_TEST_TIMEOUT=300` exited zero in combined.log with
[25 AArch64, 10 generic x86 and 10 RISC-V board passes](dec20/followup-gate.txt).
The optional remoteos-sdl binary was absent. [Two real Buildroot guests](dec20/vnet-F2L3Yu.json)
completed 71 numbered VNET challenges through reboot and replacement.
This build included the new CC wait path, SDK guards and final network
implementation. Its checkout was modified relative to the receipt base.
The timing fixture and checkpoint extensions changed during this run and
were separately retested as described above. There was no second full
gate after these changes. GitHub-hosted CI and review remain pending.

A [further idle repeat](dec20/checkpoint-idle-JG6uSC.json) acknowledged
in 3143 ms before HTTP tail delivery, with first-attempt authentication
and no UART stimulus. A [further post-commit crash](dec20/checkpoint-loss-HEZbuh.json)
again left zero writers. Neither changes the limits on physical fencing
or unassisted idle wakeup.
The final [pre-commit interruption](dec20/checkpoint-abort-KIZK1e.json)
returned to the source in 1408 ms to acknowledgement. The local archive
has 185 checked entries. Run
`(cd _build/evidence/dec20-followup && sha256sum -c --quiet SHA256SUMS)`
before moving it or cleaning build outputs.

### HP display and disk inventory

Read-only inventory on the confirmed hostname showed one Ryzen 3 5425U
socket, four cores and eight logical CPUs, family 25 model 80. The eDP
panel lists 1920 by 1080 first and fb0 reported that resolution at
32 bpp. The 931.5 GiB SATA disk reports 512/4096 logical/physical
sectors and the 238.5 GiB NVMe disk 512/512. Neither is an authorized
installation target. [Rehearse in QEMU](runbook.md#full-hd-desktop-rehearsal)
before planning a removable-media trial. The PC profile assumes UEFI
and lacks a qualified Secure Boot chain. The ARM companion still
requires Pi firmware execution and hardware console evidence.
