# Architecture decisions and compatibility envelope

These decisions set the next qualification boundary. [Implementation evidence](results.md)
and the [audit](audit.md) govern present claims. The test requirements and
sequencing are in [acceptance](acceptance.md).

## ADR 1 · Retain native seL4 and minimize the initial authority

Keep the existing root and explicit PD descriptors. A conventional Linux
host plus containers would replace the capability boundary. A wholesale
Microkit rewrite would first have to reproduce dynamic retyping, child
revocation and VMM recreation. Use upstream SDK interfaces as far as the
platform allows and keep a small, reviewed root for bootstrap. Kernel
mechanisms enforce local object invocation, address spaces, IPC, interrupts
and scheduling. User policy must enforce attachment, object lifetimes,
quota, teardown and audit. Separate each tenant's supervisor from shared
muxes. Supervisors get non-overlapping untyped quotas, a bounded slot range
and capped scheduling parameters. Keep ASID and scheduler control in a
trusted allocator in production. The privileged child fixture is not safe
to hand to arbitrary tenants.

The installed release SDK is `2.3.1-agentos-e60776ac-cr2`. See
[manifest](../../tools/sdk/vendor.manifest), [candidate build](../../tools/sdk/candidate.mk)
and [kernel delta](../../tools/sdk/patches/sel4-e60776ac-cr2.patch).
The seL4 gitlink is `e60776acc31097ca063806c257f07a3ec05eacf8`
(described locally as 16.0.0 plus 21 commits), Microkit is
`ec86afdcd662b5976d11d4994acf1b11a2979882`. Record the actual SDK binary and
generated config hashes alongside the source pins. An offline gitlink check
cannot attest that a binary was built from those sources. The kernel delta
must be reviewed on every rebase. Retain upstream notices and sources.
Root LICENSE and workspace metadata specify BSD-2-Clause. Treat seL4 kernel
GPL-2.0, Microkit and libvmm component notices, GRUB GPLv3+, EDK II firmware,
QEMU GPL components, etcd Apache-2.0 and individual guest licenses separately.
The local images are test outputs. Public binary distribution needs a
component inventory, matching source, notices and firmware review.

|Installed release include/kernel/gen_config.h|Hardware contract|Approval|
|---|---|---|
|qemu_virt_aarch64|ARMv8-A, EL2 hypervisor, MCS, one kernel node, 62.5 MHz timer, GICv3 and SMMU disabled|First native and Buildroot lab target. QEMU virt-10.2, A57 TCG, one core, 2 GiB board, 512 MiB guest.|
|x86_64_generic|PC99, MCS, one node, IOMMU enabled, VTX absent|Q35 TCG max and EPYC-Rome-v2 port probe, 2 GiB, UEFI media only.|
|HP 24-cb1xxx|First intended x86 machine. Ryzen 3 5425U, AMD-V, no verified firmware serial console|[Read-only inventory](followup.md). Native boot unqualified. SVM, AMD IOMMU and USB console support absent from this profile.|
|x86_64_generic_vtx|PC99, MCS, one node, VTX and IOMMU enabled|Intel KVM nested VMX/EPT Q35 with 4 GiB. Opt-in reset, PCI and NixOS profile.|
|Intel PC99 physical|First reference class is a dedicated x86-64 Intel development PC with COM1 16550, 8 GiB or more, xAPIC, VT-x/EPT, VT-d with interrupt remapping, ACPI DMAR and removable UEFI boot|No unit assigned. Record exact model, stepping, firmware, MMIO map, clock, APIC and topology before admission. No qualified physical device.|
|Pi 5B physical|BCM2712, 2 GiB diagnostic profile, debug UART, removable SD|[Five-PD diagnostic media](arm-checkpoint.md). No physical result, networking, DMA qualification or cluster placement.|
|RISC-V|Nine-PD native probe with the four-board release SDK and separately with 2.1.0|No guest or migration claim. The initial three-board cache omits this target.|

[seL4 hardware list](https://docs.sel4.systems/Hardware/),
[PC99 platform](https://docs.sel4.systems/Hardware/X64.html),
[Microkit manual](https://docs.sel4.systems/projects/microkit/manual/latest/)
and [MCS tutorial](https://docs.sel4.systems/Tutorials/mcs.html) inform port
selection. The current manual is a reference, not a declaration of installed
SDK compatibility. Compare against the [verified configurations](https://docs.sel4.systems/projects/sel4/verified-configurations.html).
No proof correspondence is established for these MCS builds, the vendor
patch, bootstrap, C compiler output, PD code, device translation, VMM,
firmware, debug paths or cluster. Assume correct hardware, isolation of
DMA before first bus mastering and protected signing keys for future
production claims. These assumptions have not been discharged.

## ADR 2 · Use explicit interfaces and bounded observation

Use typed badged IPC for admission, delegation, revoke and exceptional
control, SPSC pages with ownership transfer for bytes, notifications for
wakeups. A shared high-authority request broker would centralize confused
deputy risk. Resolve caller identity from the installed endpoint. Reject
unexpected message lengths, transferred caps, handles outside the current
generation, queue aliases and invalid ranges before any mutation. Bound work
per wake, reserve recovery CPU and memory, return a retryable busy status
on saturation, and reject new tenants if worst-case CPU plus driver and
interference reserves exceed capacity. Quiesce in-flight operations before
reusing objects. Shared LLC, memory bus, time and interrupts remain channels.

Keep per-PD loss-tolerant diagnostics separate from mandatory supervisor
audit. A future event carries version, node boot ID, workload + generation,
issuer, operation ID, capability class and rights delta, outcome, per-source
sequence, monotonic tick and loss count. Include scheduling consumption at
budget boundaries. Default to no payload. Grant readers a tenant-filtered
endpoint, never combined pages. Correlate remote events by ID and causality.
Require encrypted collection, integrity-protected checkpoints and an approved
retention period before production. If audit storage fails, block authority
increases and keep revocation possible. Only an offline, separately authorized
debug composition may export unrestricted state.

## ADR 3 · Preserve the guest ABI

Keep libvmm and agentOS adapters. Moving to an external type-2 VMM would
change device ownership and trust. Pin CPU features, vCPU topology, endianness,
RAM map, interrupt and timer models, firmware, queue layout and driver ABI
per machine version. Use one vCPU first. Version changes require cold
requalification. No passthrough, shared GPU, VFIO, live SMP move, encrypted
VM, Windows, SMM, untrusted hotplug or cross-ISA move.

|Guest profile|Exposed devices and storage|Qualification boundary|
|---|---|---|
|buildroot.toml|virtio MMIO net and console, volatile initramfs, no host disk in handoff|One Linux test guest. Pinned upstream artifacts and generated DTB.|
|ubuntu-e2e.toml|arm64 Ubuntu 26.04 kernel with generated initramfs, net, block and console|Functional fixture, no stock desktop claim.|
|freebsd.toml|15.0 RELEASE arm64, read-only DVD root, transient writable paths, host-backed net and block|No durable root or live migration.|
|nixos-amd64-media.toml|NixOS 26.05.16147.048a61b1bf7f Linux 6.18.68, EFI stub, ISO as read-only vda, virtio net and hvc0|VMX media test only. [NixOS](https://nixos.org/download/) kernel and initrd extracted without modification.|
|nixos-amd64-pci.toml|Same NixOS media and baseline CPU, three virtual PCI functions|Restricted network and read-only ISO, no installed disk.|
|rocky-amd64-media.toml|[Rocky Linux](https://rockylinux.org/download) 9.9 minimal installer, ISO and extracted stock kernel/initrd|[Explicit CPU model](rocky.md) reaches initrd systemd. The [PCI probe](pci.md) then reaches Anaconda. No RHEL result.|
|Windows|26H2 x64 requested. Only 24H2 inventoried. No Windows firmware and device profile or confirmed installation license|Unsupported.|

## ADR 4 · Consent and ownership before movement

Prefer a three-voter etcd quorum over primary-local files or gossip-based
ownership. The experiment uses 3.5.16, isolated client and peer trust,
one controller and fixed logical slots. Its private CA material and WAL are
temporary. See [transport security](https://etcd.io/docs/v3.5/op-guide/security/)
and [API guarantees](https://etcd.io/docs/v3.5/learning/api_guarantees/).
Use a maintained and pinned release, separate hosts, rotated per-node mTLS
identities, least-privilege roles, off-host backups and restore drills before
deploying. A privileged controller must not be a tenant API.

Target protocol for remote calls is v1 over mutually authenticated TLS.
The controller persists a grant identified by a random opaque ID binding
issuer, subject certificate identity, audience node, workload UUID, incarnation,
rights subset, parent grant, policy revision, expiry and owner epoch.
The node validates these fields against a linearizable read on every new
operation and rechecks at commit. Reject unknown time or clock error beyond
policy, expired ancestors, revoked revisions and lost quorum. Revoke by
epoch increment plus local teardown and fence acknowledgment. Never serialize
a kernel cap. Compare request ID and canonical payload hash to the durable
operation record. Duplicates can return the known result. After a timeout
reconcile by ID and fence state before retrying. Cancellation ends at commit.
No total order outside a workload or exactly-once execution promise.

For placement, first check signed configuration, compatible devices,
tenant affinity, queue and IRQ capacity, CPU, memory, storage, migration
reserve and telemetry freshness. Then select the lowest projected peak.
The current policy uses only configured RAM on two logical slots, observations
200 ms to 2 s apart, three samples, a 25 point gap, projected improvement
and a 300 s in-process cooldown. No host memory enforcement or fleet telemetry
is implied. Persist cooldown and reservations with the epoch for real hosts.

## ADR 5 · Stop and copy, then decide whether to pursue pre-copy

```text
admitted source -> reserve target -> paused source and nonrunning receiver
     | delivery failure + receiver fenced -> resume old source only
     + complete -> fence source -> commit new epoch -> enable target
                         | no receipt or quorum -> hold, reconcile
                         + later crash -> fence target -> cold restart
```

[QEMU migration](https://www.qemu.org/docs/master/devel/migration/main.html)
and [QMP](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html) guide
the outer-board laboratory path. QMP `quit` followed by reaping fences only
the local process. The volatile receipt, TCP gateway and same-host Unix
stream do not implement remote durability. Target M6 needs VMM-owned export
and import of registers, vCPU state, RAM and dirty bitmap, interrupt pending
and active state, timer deadlines and offsets, firmware variables, virtio
features, queue positions, RNG policy and backend state. Rebuild all local
capabilities. Authenticate the manifest and encrypt transfers. Reject
unknown versions, devices and partial streams.

Use a synchronously replicated volume with exclusive epoch-checked writes
instead of independent disk copies. Freeze input, drain and flush outstanding
requests, commit a storage barrier and record a consistent snapshot ID.
Fence CPU, storage and network before promoting. A missed heartbeat or
expired lease alone cannot establish isolation. Retain the source paused
only while rollback is safe. After source fencing or uncertain commit,
require reconciliation and external power or storage proof. Crash recovery
boots the last durable version and loses uncommitted RAM. Fault tolerance
would require replicated execution and output commit, outside this design.

Transparent means unchanged guest software and stable machine ABI. Time
may advance or appear paused, timers can fire late, TCP may retransmit,
and packets can drop or reorder. Preserve MAC/IP and switch the overlay
port, update neighbor caches and move NAT state or keep a stable gateway.
Measure active connection survival, application response gap, clock drift
and storage digests separately. Reject live mode until stop-and-copy passes.
If future dirty rate exceeds link throughput for three rounds or pause
projection exceeds budget, cancel before fencing or obtain explicit
permission for an extended stop. Never quietly degrade to crash recovery.

## ADR 6 · Upgrade in bounded steps

Use signed immutable images, separate known-good and candidate media, a
versioned compatibility manifest and backward-readable state. Verify offline
then run one drained canary. Prevent incompatible mixed log v2/v3 images and
incompatible machine versions. Upgrade quorum members singly with quorum
checks and backup validation. Block irreversible state conversion until the
rollback window closes. Restore prior binaries only against compatible state,
preserve epochs and revoke old grants. See [runbook](runbook.md).

## ADR · Guest PCI on the Intel firmware machine

Adopt a [private modern PCI frontend](pci.md) for stock kernels with PCI
and no virtio MMIO driver. Keep MMIO as the default. Injecting a driver
would change Rocky's verified initrd. Exposing host PCI would cross the
driver boundary. The pinned BSD-2-Clause [libvmm PCI code](../../libvmm/src/virtio/pci.c)
depends on AArch64 fault handling. Reuse its device backends, split-ring
translation and register logic through a small x86 adapter. Maintain
config-cycle decoding, ACPI and negative tests locally until upstream
can serve these x86 exits directly. Follow the modern layout in
[OASIS Virtio 1.2 §4.1](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html).
The implemented subset has no conformance certification. Select the
original profile to roll back NixOS. Reverting Rocky restores the
documented MMIO boot failure.

## Reserving replacement capacity before a planned cut

A [two-slot retry](writer.md#concurrent-copy-evidence) spent 3891 ms
preparing a replacement after the first receiver was lost. Keep that
path for the smaller inventory. Offer a [third slot experiment](standby.md#a-third-slot-for-staged-receiver-loss)
when another 2 GiB board and a private 64 MiB volume are available.
Reserve capacity through the existing mTLS etcd transaction, boot the
spare before suspension and charge the slot until the active target exits.
Booting both costs preparation time even when there is no failure.
Sharing one writable disk between standby processes would complicate
fencing. Give each a distinct volume and copy from the same frozen digest
only after its predecessor exits. Revert to the two-slot trial when
extra capacity is unavailable. Never switch plans after ambiguous commit.

The stopped receiver previously wrote the exported QMP extents to a
second concatenated RAM file before reading them again. Feed the ordered
dumps directly into the digest and token check. Retain the source file
for import and publication. Reading the original write buffer could hide
an incorrect mapping, so retain an independent QMP fetch of every frame.
No seL4 or VMM wire format changes are involved.

### Retain local custody across supervisor failure

Use a Linux subreaper outside the QMP supervisor for the [crash
experiment](supervisor.md). A lease expiry cannot prove loss of disk or
network access. Requiring child exit status, disk locks and a matching
store revision sacrifices availability if the custodian dies. Keep that
failure closed until independent host and storage fencing is available.

### Retain admission for cold recovery

Use an explicit fenced owner for [local restart](supervisor.md#cold-restart-after-supervisor-loss).
Deleting ownership and then acquiring it again would leave a placement
window for another controller. The custodian instead keeps the existing
admission while it verifies and copies the post-crash disk. It cannot
safely revert to the source cut once the destination has acknowledged
writes. A failed recovery leaves the reservation unavailable. A new
network and fresh kernel make connection loss visible to the caller.

### Record custody independently of the QMP process tree

For [process replacement](custody.md), store the inventory in private
scratch and its digest in a conditional quorum record. Do not send disk
contents, credentials or process paths through etcd. Reconstructing
custody from a controller timeout or a scan of live PIDs alone loses
the identities and status of already reaped children. The persisted
record retains these facts from a trusted witness. A replacement
requires a single successful transaction before boot or release.
Ambiguous takeover deliberately costs availability. The private
inventory has no value after host loss without independent storage
and machine fencing.

### Fence publication before changing readers

In the [etcd authorization trials](roles.md), an established watch
received an old-key update after its reader role was withdrawn. A role
removal is insufficient to end streaming access. Fence stale publishers
and move future data to a disjoint prefix with different identities.
Keep raw watches out of tenant access. A broker must enforce any
downstream disconnect and sequence boundary.

### Close reader sessions at a durable generation change

The direct store [watch observation](roles.md#revoking-a-reader)
precludes relying on role removal to cancel an existing stream. For
the [single-workload broker](notifications.md) serialize publication
and revocation in one process and persist their order on quorum. Limit
subscriber credit to one event. Prefer an explicit missing interval to
an unbounded queue or payload history. Use a separate notification store
so that its reader, publisher and broker do not need placement credentials.
The observer can lag the placement decision. It cannot be used as a fence.
Overlapping brokers require additional leadership and fencing controls.

### Separate process cleanup from authority to reuse a volume

A stopped local quorum preserves intent across controller restart.
A controller can die after claiming a pending volume and before
publishing a guest launch. Retrying every consumed claim would allow
a second writer after a lost dispatch reply. Permanent quarantine
avoids that risk at the cost of refusing even a known pre-dispatch cut.

For the [Linux guardian experiment](volume.md#recover-a-witnessed-controller-loss),
allow one conditional recovery only at a controlled pre-dispatch
stop. Keep the original operator pins independent of the guardian
receipt. The guardian can establish process ancestry and cleanup.
The fresh controller verifies the quorum history, journal and disk
before advancing the transaction. No individual lease or receipt
authorizes execution. Missing or inconsistent observations retain
quarantine. The cost is one more election, a full disk and voter
inventory check and a cold guest start.

A real cluster needs an independent failure domain for witness
records and a fence enforced at both compute and storage. A stale
owner with an outstanding device or network write can outlive its
process. An HP and a Pi on a shared network cannot establish those
properties by agreeing on a term alone.

### Fence operations at the storage provider

Closing an admission endpoint cannot withdraw a raw file descriptor
already held by a writer. For [the Linux storage trial](volume.md#exercise-storage-side-revocation)
choose a userspace NBD provider with per-operation validation. Reuse
QEMU's block client and nbdkit's protocol implementation. Avoid a host
kernel NBD device and privileged host mounts. The cost is an extra
process, serialization, per-request owner lookup and synchronous writes.
The provider, controller and host credential store join the lab trust
boundary. Production placement still needs a quorum-bound storage
grant, inaccessible backing storage, a rollback-resistant owner record
and tested fencing at every writable path.

### Order storage rotation and cold replacement admission

The [active guest trial](volume.md#revoke-an-active-guest-storage-grant)
makes changing the storage owner and admitting the new board separate
operations. A quorum intent binds the predecessor manifest, disk digest,
workload and new credential before revocation. Only a fresh readback
through the successor export and a verified source exit allow staging
the new disk generation. The final launch comparison requires the
committed owner, fence, intent, storage receipt and unused activation.

This order trades availability for exclusive admission. A failure
between rotation and launch can strand an otherwise consistent disk.
The disposable trial never reverts an uncertain change. A distributed
controller still needs durable recovery of the transaction and an
independent storage principal. A local NBD readback by a trusted
helper does not cover an untrusted host or a second storage path.

### Bind a source storage fence to the ARM v7 cut

Use the existing pause, independent export, private disk copy and
receiver readback. A cold generation advances the disk but discards
execution state. A board stream would move unrelated services.
[The fenced move](volume.md#arm-v7-fenced-move) keeps the older raw
and cold paths as controls. A distinct source fence encoding prevents
an ordinary promotion compare from matching a storage-constrained cut.
The controller records the provider result. It remains trusted to
observe actual revocation and to guard the new private file and QMP.
Until an independent storage service controls both hosts, prohibit
automated takeover after controller loss in this configuration.

### Separate destination read access from write authority

Keep standby boot and the independent file checks. Use a second
provider so a paused receiver can have the real export attached
throughout import without gaining early write permission. Switching
drives on resume would invalidate the checked attachment. The
[local writer grant](volume.md#destination-provider-and-fault-cuts)
adds a live process check to the private credential and a one-use
decision in quorum. A trusted controller bridges the two operations.
Loss between them aborts the isolated run. Durable cross-host recovery
requires independently witnessed storage authority and reconciliation.

### Distinguish a busy disk from an invalid source snapshot

Use word 511 of the existing private export page for a source
diagnostic. The [contract](../../kernel/agentos-root-task/include/contracts/guest_export.h)
keeps the published v5–v7 layouts unchanged. An old reader continues
to refuse a busy disk because valid is zero. An unrecognized reason
cannot authorize a retry or a transfer. Do not clear a pending request,
reset the backend or construct a disk image from a rejected export.
The VMM can observe outstanding block work before touching the FP bank.
The single source still holds its disk grant and can resume to drain
that work. Use the existing bounded retry count. This avoids waiting
inside a VMM event loop which must itself service completion messages.
Register, device-state and interrupt failures remain terminal in the
lab. The diagnostic is private to the trusted controller.

### Release rejected volume locks before returning

Linux flock applies to the open file description. A duplicated descriptor
can keep that description alive after a failed call returns. When the
pending marker is present or inaccessible, explicitly unlock the newly
acquired directory before returning the admission failure. An actual
contention failure never owns the lock and cannot unlock it. Preserve
close-on-last-reference behavior for successfully issued stores, since
their lifetime can span multiple descriptors. A regression uses real
descriptor duplication and nonblocking locks for both paths.

### Source RAM transport in the fenced lab

Keep anonymous QEMU RAM and pmemsave as the default. In an opt-in
experiment compare a shared file mapping with a separate monitor
sweep before trying the mapping alone. The full source mapping belongs
inside the existing privileged host boundary. File mode adds scratch
pressure and potential persistence of host board data. Never expose
the file, frame list or handle to a guest. A different physical map
requires a separate implementation and evidence.

The controller hashes only guest frames and writes them into a new
artifact. A single bounded channel carries completed lengths to one
reader. A worker failure, missing instance token, wrong digest, short
file or failed sync aborts before staging. This permits the output
digest to overlap the copy. It does not assume an fsync proves media
survival or that a successful hash authorizes dispatch. The receiver
still uses QMP for its entire independent RAM readback.

### ARM destination dispatch and controller loss

For the two-provider ARM lab, reserve a single activation record in
the same etcd quorum that owns the guest. Require the current owner,
the PID and cut recorded by the writer transaction, an unused dispatch
key and no retirement record. Do this before linking the guest or
making its first runnable transition. A lost response can waste a
valid migration. Allowing a second activation after an ambiguous
response risks diverging volatile state and repeated external effects.

The Linux storage supervisor keeps the voters and a copy of the
sealed checkpoint outside the lifetime of the killed controller.
It accepts a previously committed receiver only after local process
custody, storage revocation, a matching provider receipt sequence
and an atomic retirement transaction. Retirement checks the original
owner and slot revisions, source fences, prior writer decision and
absence of activation. Retirement and activation guard against each
other. If activation was recorded, retain the committed owner and
refuse a volatile retry even if the receiver never ran.

On the permitted path, verify the seal and every component, import
into a new paused receiver and check full readback before changing
ownership to recovered-3. The new writer and dispatch are separately
single use. Reconnection replaces the old private HTTP connection.
This experiment trusts the single host, controllers, scratch, etcd
credentials, kernel process accounting and provider. Controlled loss
of one controller leaves those dependencies intact. It cannot prove
safety under host loss, external storage partitions, privileged host
tampering or a malicious controller.

### Quorum decisions after an unannounced controller exit

A surviving Linux subreaper can observe a private, sealed cut and
register pidfds before ownership commit. The worker does not stop
itself in the race scenarios. The supervisor pins the stable process
set, checks the provider's open disk and verifies staged ownership
and the slot in one read-only quorum transaction. It refuses recovery
if the registration window is missed. Short-lived auxiliary processes
can arrive after registration. Reap them without signalling numeric
PIDs, then check that the only survivors are the two original live
voters. No local PID or pidfd grants remote authority.

A successful writer decision can precede local publication. The
absence of a writer file cannot disprove that decision. Conversely,
a dispatch decision can outlive every trace of the receiver. Read
both keys through linearizable queries after fencing and validate
their values against the registered receiver and cut. The reads
classify the attempt. The retirement CAS compares the decisions
again with the original fences, slot and ownership. A late writer
transaction and a late activation each require absence of retirement.
Failure of the retirement CAS prevents replacement.

A missing worker acknowledgment can mean the client never saw the
response, or that the worker died before recording it. The reply
experiments establish which records survived. They cannot establish
what had already reached a CPU register. This protocol trusts the
custodian, quorum clients, host kernel and private scratch. Loss of
that custodian or of the host still requires another recovery design.

### Surviving a second process failure in the ARM storage lab

Keep the Linux subreaper and two remaining mTLS voters outside both
killed processes. The observer retains the digest and an open volume
descriptor, pins each receiver tree and rotates local NBD authority.
A short-lived custodian takes over the actual retirement transaction,
staging, admission and execution. This separates recovery decisions
from the controller's lifetime without giving a guest access to etcd.

Rechecking a receipt alone would miss a committed transaction whose
response was lost. Use linearizable reads for classification and a
transaction comparing the full decision before authorizing recovery
or sealing the failed generation. The third slot is single use. Once
admitted, keep it reserved and retire its writer, even if execution
is still unconfirmed. A fourth generation would need separate capacity,
fresh admission and a replay policy for external effects.

The observer, custodian and controller still share trusted host privileges
and controller credentials. This test models sequential fail-stop loss.
It does not contain a malicious replacement, survive observer failure
or demonstrate remote fencing.

### Separate ARM recovery identities and mediate replacement admission

The dual-loss profile now supersedes the shared-client arrangement
above. The parent holds the provisioning client, voter material and an
observer client. Issue separate one-day client certificates and use
[etcd 3.5 roles](https://etcd.io/docs/v3.5/op-guide/authentication/rbac/)
with exact worker keys. Bootstrap and leader-loss admission still run
inside the trusted parent before enabling authorization. Keep both
delegates inactive until needed. Require role revocation and fresh
client denial after reaping each process.

The custodian needs to atomically update owner and recovery audit.
A readwrite etcd role would also authorize an arbitrary put. Instead,
the observer accepts a local stream from the pinned custodian, verifies
Linux peer credentials and applies the existing guarded transaction.
The custodian checks the server PID and UID too. The 80-byte request
is the 64 ASCII bytes of the pinned cut followed by two big-endian
u64 revisions for owner and slot. Reply bytes 0 and 1 mean denial
and confirmed grant. The qualification sequence sends stale, current
and duplicate requests over one connection. A dropped response never
authorizes dispatch. Reconciliation reads the quorum state.

Use [Linux Landlock](https://docs.kernel.org/userspace-api/landlock.html)
ABI 3 filesystem rights on workers and descendants. This leaves PID
numbers stable for pidfd and NBD peer checks. Fail closed on overlapping
secret roots. Probe private files before any workload launch. The
controller still has direct write authority on owner and the spare
slot during initial placement. Both delegates can mutate their own
writable records outside the intended protocol. They remain trusted.
Repository writes, broad build input reads, host networking, shared
UID and signals remain additional attack surfaces. No general host
sandbox, active-session cancellation or cross-host guarantee follows.

### Move initial placement and builds to the observer

The dual-loss profile removes direct writes from fp-initial. It can
read owner and slots/3. An observer executes fixed reservation, staging,
promotion and writer operations. A grant to put the same keys directly
would permit bypassing the compare conditions. Only the observer now
builds boot images. This keeps the worker from replacing code or media
the observer will subsequently use.

A private Unix stream binds both ends to the expected PID and UID. A
70-byte request contains a one-byte operation (1 for execution, 2 for
status), one-byte step (1 to 4), 64 lowercase ASCII hex digits for the
cut and a big-endian u32 writer PID. Reserve uses a zero cut. Only
Writer has a nonzero PID. The observer fixes the step and peer, checks
the initial staging digest against the worker fence receipt and then
binds it to the independently staged sealed components. It accepts no
paths, arbitrary commands or etcd operations over this interface.

For qualification each step starts with an invalid operation, followed
by a valid request. The observer closes the socket after committing
without sending a response. The client reconnects, sends a stale query,
requests status and attempts replay. Replies are single bytes, 0 for
denial and 1 for a confirmed status. One read-only transaction compares
owner, slot, audit, applicable fences, cooldown and writer state. A
disagreement aborts the run. The protocol assumes a surviving observer
and does not recover arbitrary disconnections or promise exactly-once
execution across machines.

[Landlock](https://docs.kernel.org/userspace-api/landlock.html) ABI 6
scopes signals and abstract Unix sockets. The
[seccomp filter](https://docs.kernel.org/userspace-api/seccomp_filter.html)
checks the native syscall architecture, rejects x32, denies unshare,
setns and namespace flags on clone, and returns ENOSYS for clone3 so
the C library can use clone. The filter targets little-endian 64-bit
x86 and AArch64 Linux hosts. Only x86-64 was exercised. These controls
leave ordinary host networking, some metadata operations and system
directories accessible. Worker receipts are supplied by trusted
instrumentation. No adversarial host isolation or seL4 verification
result follows from these host-side checks.

### Restrict recovery to peer-bound decisions

The two sequential-loss workers now have identical read permissions
on owner and slots/3 with different client identities and grant
lifetimes. Removing write access prevents a client from skipping
transaction comparisons through a plain put. The observer retains
the recovery keys. It exposes no caller-selected path or transaction.
Admission still uses its separate revision-bound protocol.

The [recovery service](../../xtask/src/qualification/quorum/supervisor/linux/storage/decisions.rs)
uses the initial placement frame with steps 5 (retire), 6 (replacement
writer) and 7 (activate). Retire carries a zero PID. The last two
require the observer's registered replacement PID. The observer checks
the sealed cut, original writer, slot revision, source and storage
fences and retirement state. For replacement decisions it compares
the owner revision to the recovery audit revision. Activation also
requires the published local writer and matching durable grant.

With a surviving custodian, the observer drops the first response
and verifies committed state on a new authenticated connection before
returning confirmation. On an injected lost-reply crash it holds the
socket open through SIGKILL so the worker cannot observe EOF and query
status before death. The observer then reconciles from the durable
decision, disk and process evidence. An activation decision remains
terminal even if the custodian never received its permit. No restart
of an admitted epoch, remote ownership transfer or observer failover
is implied. Local QEMU control and honest workload instrumentation
remain trusted.

The only branch before Stage is Cancel (step 8) followed by Release
(step 9). Neither carries a cut or PID. Both use zero placeholders
and the registered controller connection. Cancellation retains the
reservation until the observer checks source exit and storage
revocation. See [the cancellation trial](volume.md#cancellation-before-the-source-fence).

### Reuse the signed PC99 client loader in a bounded boot experiment

The [survivor test](results.md#pc99-survivor-and-portable-media)
suspended a client but left its objects allocated. Repeating that
test on a fresh board would hide residual authority. Deleting a CNode
alone would leave root-held objects and copies in other domains.
Use a private child untyped and an exclusive range of root slots for
PD 5. Keep signed loading, scheduling, service minting and fault handling
in the existing path. Re-enter only this descriptor. Revoke the whole
child, check aliases outside it, and force a full-size retype before
reuse. An external endpoint derivative requires explicit deletion.
[The results](results.md#pc99-bounded-client-recreation-and-port-isolation)
apply only to this descriptor. A general allocator cannot safely
switch global pools under concurrent load.

A production supervisor needs a separately bounded authority tree,
per-request admission, partial launch rollback, a timer for unresponsive
clients and current grant accounting. The boot experiment deliberately
withholds the success signal on any failed transition. A caller cannot
request arbitrary reboots or recoveries. The new profile has an
intentional port fault, so provisioning excludes it. Existing portable
media keep their previous acceptance policy.

### Online source reads for the fenced v7 experiment

Use the existing private QEMU backing file as an optional source during
pre-copy. Keep anonymous QMP as the control. Repeated monitor dumps
require intermediate files and can interrupt the running machine.
A host read can tear across writes, so the running hashes cover the
bytes actually sent. Never admit either online image. Pin both layouts,
check the previous receiver digest before each delta, and feed one
completed frame offset at a time through a one-entry channel for
ordered receiver readback. Stop and fence before the final scan.
Keep the full destination monitor check before activation. Validate
against a separate frozen source dump in compare mode. This approach
avoids adding a dirty tracking API but still spends work proportional
to guest size even when only a single page changes. No durable RAM
artifact or network transport is introduced.

### Preserve a v7 pre-copy cut before promotion

The direct RAM path has no ordinary source dump. On explicit retention
reconstruct guest RAM from the final, isolated receiver while the
source is reaped and both writers are fenced. Reuse the ordered backing
reader and the existing private package format. This adds a full pass
to the measured pause. Retaining the entire board file would disclose
other domains. Waiting for dispatch would race the guest's first writes.
Concurrent mirroring would require independent validation of every
partially applied delta and cleanup of sensitive intermediate files.

Verify the same staged owner, source fence with its NBD prefix, storage
acknowledgement and absence of a target audit record together in a
read-only quorum transaction. Publish by rename, then use the original
receiver import and ownership transition. The transaction is a check
at one instant. The archive carries no execution lease. The normal
commit still compares the cut with the current owner and storage fence.

### Supervisor recovery from a pre-copied receiver

Use the existing storage custodian and independent epoch-3 admission
for a direct pre-copy worker. The transport choice changes how the
worker builds the private seal. It does not change who may run a guest.
The current worker must have a real attached storage supervisor.
Environment flags alone cannot enable this path. Accept the ordinary
copy budget and file-backed RAM. Reject operator retention, staging
overrides and insufficient spare capacity
before starting voters.

The receiver cannot be the only copy after controller death. Assemble
its verified guest frames into supervisor scratch after source removal
and before epoch-2 promotion. Check the storage and source fences and
the inactive target audit record before publishing the seal. Keep the
operator archive separate. Require the pass transcript in addition to
the existing sealed manifest, process custody, storage retirement and
current quorum evidence. If dispatch intent might already have taken
effect, leave the original decision in force even on a lost reply.
The alternative of booting from a valid manifest alone would permit
rollback to a stale guest after externally visible execution.

### Retain separate placement authority during online copy

Extend the observer's fixed placement protocol with a read-only
seal check. Giving the worker additional etcd rights would expose
records beyond the staged cut. Reusing a Stage acknowledgement would
miss a changed decision. Compare the cut again in a fresh transaction
and require a second check of the private package and worker transcript
at Commit. The transaction establishes a point-in-time observation.
It grants no lease. Promotion still depends on the guarded ownership
transition. Busy cancellation may release the reservation before staging.

### Keep the network endpoint outside the failing controller

Offer separate network failure domains in the Linux recovery experiment.
The default controller owns its switch and the replacement makes a fresh
request. In the retained profile the observer owns a per-instance switch
and checks a bounded first exchange with the worker. Retaining that
process and its open socket lets us exercise restored guest TCP state.
Replaying an HTTP request would hide a broken connection. Transferring
the whole QEMU board would also transfer unrelated tenants. Only permit
the profile at pre-admission recovery points and fail a lost gateway.
The observer now has to survive for the full duration of the flow.

### Use the reserved third slot for blank recovery capacity

Booting a standby after controller loss consumed 6668 ms of the
9894 ms dispatch interval in the [grant trial](dec21/gateway.jsonl)
named strictgrant. An optional observer-owned spare moves that boot
into the running source interval. It costs one additional live board
and provider. Keeping the disk blank and NIC disconnected avoids an
extra mutable replica and keeps admission dependent on the sealed cut.
Reusing the failed controller's receiver would undermine the process
death checks. Reserve capacity before starting the spare. Reject any
profile that could populate the third slot twice.

### Restore sealed guest RAM once into an isolated spare

In the file-based dual path both custodian teardown and subsequent
restore staged 512 MiB RAM copies after the first loss. The direct
option uses the verified manifest and paused board from the first
of those operations. This removes the extra recovery files while
keeping the worker seal and independent pre-commit verification.
Earlier population adds a risk of a stale or corrupted spare. Bind
its frame map and manifest pin, recheck the CPU and storage contracts,
and independently hash receiver memory before submission. A failure
discards the private board. A frame digest grants no writer authority.

### Separate guest workload priority from recovery budgets

The download can finish long before the callback reaches the relay.
Host CPU counters cannot identify which guest process was running.
Use the background shell's own procfs view at three boundaries and
record waited-child ticks. A separate sampling daemon would add a
runnable task during the interval. Keep a control without procfs
sampling because the shell probes themselves take time. Vary only
the FP witness priority in the guest. Preserve default priority for
qualification because the unsampled comparison shows no consistent
benefit and a lower priority changes contention in the stress test.

### Balance peak RAM reservation across equal logical hosts

The original single-board test always favored the larger empty slot.
Keep it for regression coverage. Use a second real board to supply
load on one of two equally sized hosts. Compare peak allocation
before and after a proposed move, checking sums for overflow and
rejecting overcommit on either side. A full quarter of a host must
be freed at the peak. Reset the streak when reservations change,
including an ineligible observation inside the sampling interval.
Recheck both QMP endpoints immediately before requesting the store
reservation. A single controller owns the immutable resident topology
in this test. A distributed allocator would need versioned host
inventory and capacity reservations in the same transaction as the
move. Polling alone cannot serialize independent allocators.

### Serialize resident capacity with mobile ownership

The fixed pair uses one unleased RAM vector in the private quorum.
An independent counter per host would require an atomic read of both
counters to evaluate the peak. One vector makes both the source charge
and destination charge visible at one revision. The controller binds
the observed start state to the admitted owner and a new audit entry.
Each later transaction compares the pinned owner and vector revisions
and values before publishing the new charge, ownership and audit. The
target transition also creates the cooldown. A value-only comparison
could miss a writer restoring the same reservation.

Keep the source charged through the local process fence and charge
the destination before its launch. On stale release prefer a retained
reservation to erroneous reuse. A lost decision reply requires a fresh
quorum read before any future activation. This experiment stops on an
ambiguous result. It has no automated reconciliation or inventory reuse
across runs. One global vector would serialize unrelated host pairs in
a fleet. A larger deployment needs independent versioned host records
and transactions over all affected hosts.

### Reclaim the paired reservation only after proven exit

Do not clear a retained charge on timeout or blindly retry the old
release. Keep the QEMU process handles under the supervisor. Record
their successful retirement under a new per-instance fence key after
checking both the current owner revision and the retained reservation.
The release process reads the record back from quorum after restart.
The release transaction requires the same owner, charge, target audit,
cooldown and immutable exit record, and the absence of a release audit.
Write the zero charge and audit with owner deletion. A subsequent
process can observe the committed audit even if the first caller lost
its response. Denial alone cannot identify a prior successful release.

A durable local PID list cannot establish remote retirement or exclude
PID reuse. A competing inventory write after certification invalidates
this release even if the values match. The lab conservatively retains
the charge in that case. Supervisor loss before certification still
requires independent evidence of retirement.

### Separate balancing cooldown from safe release

The first recovery controller required the original leased key. That
could strand an otherwise releasable reservation after expiry. Read
the key once and compare that condition again at the release write.
A present key must be leased and retain the committed value and
revision. An absent key must still have version zero at the write.
Fail closed on replacement or a change during the decision. The exit
fence and durable revisions remain mandatory for either path.

Voter restart accepts nine records and zero leases only in the
fixed-pair case with an absent cooldown. An expiry crossing the
snapshot and restart comparison can still fail that comparison.
This conservatively stops the lab. No ownership or RAM charge is
released by a store restart.

### Publish the two raw boot diagnostics together

Keep the compressed kit as the portable artifact. A user preparing
a removable disk may need a raw file with the original GPT geometry.
Decompressing a single archive by hand would bypass the paired
receipt checks and the firmware rehearsal. Reuse the existing checks,
stage both sparse files in the evidence filesystem and publish by a
single directory rename. Require a separately retained manifest digest
for export. Rehearsal alone remains available without it. Leave
physical write authorization and target identity outside the exporter.

### Keep QMP in the supervisor

Passing an already-connected monitor through exec gave every gateway
full control of its QEMU instance despite the one-byte command filter.
Filtering QMP strings in a proxy would require parsing a second
general-purpose protocol. Instead keep all monitor operations in
the existing supervisor and use the gateway only for the scoped permit
check. Compare the active incarnation,
issued operation and permit together before creating a durable consume
record. A revoked grant cannot pass that comparison. Once consumed,
a lost pause confirmation requires retirement, even if the action
might never have executed. Removal after consumption is too late to
cancel that decision. There is no exactly-once execution guarantee.

### Retain ARM operator authority alongside QMP

CC can create and destroy guests and run commands as guest root.
A fixed guest profile in the gateway cannot constrain callers that
already hold this stream. Keep CC in the trusted supervisor until a
target service enforces narrower authority. Launch the guest HTTP
client in the background and serve its request before collecting
the first witness. This preserves the split transfer without giving
another process the console. The gateway can withhold a response
but cannot choose a handle, profile or command. Consumption commits
the whole fixed lifecycle. Failure after that point requires fencing.
The supervisor now knows the result even when the gateway dies.
This fault tests missing gateway confirmation, not supervisor loss.

### Recover a consumed guest grant after controller death

Use a nested Linux subreaper to preserve the existing cleanup guardian's
independence. Deferring voter discovery until after ordinary cleanup
loses the disposable WAL and private disk. Reissuing on a missing
gateway reply risks a second create. Reopen only after local child
exit, match every voter identity, revoke both stale client roles and
hold the slot. Keep the claimed-only case quarantined even if the
injection reports a pre-create cut. For the one deterministic Buildroot
write pattern, allow an explicit cold restart from a verified copy.
A general guest needs its own storage consistency contract. The local
lab trusts the previous supervisor to leave intact voter data. A
second observer failure, power loss or compromised host requires
separate recovery evidence.

### Renew trust before recovery

The previous process fence ended old sessions but left copied client
keys usable after restart. Replace both transport and client trust
before starting any member. Keeping the existing voter state preserves
the admission and consumption records. Issuing a fresh certificate
alone leaves the old one usable if the listener still trusts it, so
check both the file inventory and actual listener behavior.

Use separate, short-lived etcd role grants for retirement and disk
publication. Neither needs write access to the consume record. A
single recovery writer would combine both operations. Granting
permissions on exact keys constrains affected records but cannot
require a particular comparison or value. The observer remains
trusted to construct each transaction, fence locally and protect the
root credential. This procedure assumes a full stop of all three
voters and cannot rotate a live remote quorum.

### Constrain each temporary etcd client

Selecting a role certificate in a command line left the entire key
directory accessible to the process. Use the existing gateway filters
and an exact credential copy instead. Re-execute a trusted launcher
before applying process restrictions so the observer can retain its
administrative connections. The child execs etcdctl in place and has
no long-lived management channel. This costs one launch per request
and tests fresh requests only. Independently compare publication on
quorum because transaction output from the restricted process alone
is insufficient evidence to start either board.

### Desktop USB with two internal disks

Use a separate signed-bundle survivor build with a staged GRUB mode
preference. Retain the preceding partition digests for regression.
The FAT hash identifies the display profile during automatic rehearsal.
The explicit 1080p selector rejects a legacy partition. Keeping one
unconditional firmware mode would either lose fallback on older
displays or allow a lower-resolution run to masquerade as full HD.

Use the observed HP panel size and thread topology in q35 with
EPYC-Milan-v2 under TCG. The 8 GiB configuration is nominal. The HP
reported 7465832 KiB usable. TCG warns about unsupported CPU features.
This CPU is a proxy for the Ryzen 3 5425U. Neither the HP graphics
controller nor its firmware, SVM, IOMMU or USB serial path is modeled.

OVMF probes blank patterned SATA and NVMe devices before xHCI.
Require evidence of reads, writable attachments, no recorded writes
or unmaps and a full content check. Read-only internals would mask
successful writes. A hash alone misses an identical rewrite. Use
[QEMU block device statistics](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html)
at the guest-facing device, with a separate SeaBIOS exercise of the
same SATA geometry. Counters cover the observed device path and interval.

### Separate disk-busy waits from other cut refusals

Keep the original default. A shorter initial wait can spend more time
in suspend and resume IPC and reduce the time the source has to drain
its queue. Expose the bounded io schedule only for direct v7 pre-copy
with an injected busy write. Keep the spare profile and non-storage
delays independent. The clock starts before the hold. Do not subtract
failed stops or move the timing origin. The existing VMM
[quiescence probe](../../platform/blk-virt/vmm_virtio_blk.c) still
decides whether the disk can be exported. Backend completion alone
cannot certify that the VMM has consumed all outstanding replies.
See the [test procedure](receiver.md#retry-after-an-in-flight-block-write).

### Give the source storage path more frequent refills in the lab

Keep normal scheduling unchanged. Reuse the receiver's block service
selection on the v7 source under a separate opt-in build flag. Each
of the three services keeps one percent nominal utilization with one
tenth the burst and period. This lets the VMM consume replies sooner
if a service was out of budget. Other causes of delay remain possible.
Increasing utilization would change admission limits. Faster retries
alone increased the observed median in the preceding experiment.
Retain the normal retry schedule and every export and ownership check.
The [paired runs](receiver.md#source-storage-scheduling) measure
refusals and application timing. They cannot identify the exact kernel
refill that let a particular request complete.

### Overlap disk population and final seed readback

Keep disk operations on the controller thread because they use QMP
and validate the open device identity. A scoped worker can reread
the inactive pre-copy frames while this happens. Its file descriptor
is a clone of the receiver memory handle. The worker is trusted host
code and has no separate privilege boundary. It receives no quorum
or monitor client. Keep serial mode for reproducibility. The
[experiment](receiver.md#stage-a-disk-while-rereading-a-seeded-receiver)
does not assume a fast readback alone proves a guest can be released.
Both jobs have to finish before any register import. The final QMP
digest comparison remains independent.

### Decide RAM convergence before stopping the source

An absolute write cap and a convergence target answer different
questions. The first bounds changed pages applied during one running
refresh. The second can reject three consecutive full refreshes even
when each fits the cap. Keep both optional. Recheck the previous
receiver digest, board state and frame layout at each pass. A third
running pass cannot authorize the frozen import. The final pass must
start on a paused board. The [guest pressure trial](receiver.md#repeated-ram-refresh-under-guest-writes)
changes process memory through normal Linux execution. The host's
tag count provides test evidence only. Ignore tags for page copying,
ownership and scheduling. Shorter scans with a hardware dirty log
remain an alternative for qualified hardware.

### Keep the replica on its controller version

The Linux qualification controller directly starts its replica with
/proc/self/exe. Resolving the path and reopening it can launch another
binary after a rebuild or fail with a deleted pathname. The controller
still trusts its executable, procfs and local launcher. This decision
covers the block receiver only. Other helper processes and any
simultaneous rebuild of the OS images require separate review. Use
independent build outputs for concurrent qualification runs.

### Exercise stock guest processes on the same direct transfer

Keep the register-pattern executable for targeted FP corruption tests.
For application-level qualification, use BusyBox processes already in
the guest and omit the package forward. A CPU counter alone does not
check that a sleeping application retained its input and file
descriptors. A second process consumes a FIFO across the transfer.
The host verifies its result separately from the receiver's FP and
RAM readback. Neither process participates in the migration protocol.
Both are test workloads started by a trusted console controller. The
[procedure](receiver.md#stock-application-stream-across-a-direct-cut)
uses the unchanged storage handoff, cancellation and timing gates.

### Sample monotonic time in the migrated process

Retain the uptime and host callback checks. A pair of shell commands
can miss backward steps between observations. Use cumulative syscall
statistics from the existing FP test process, with one stable snapshot
on either side. This avoids a live host memory reader and extra VMM
authority. Sampling adds syscall load and changes the instruction mix,
so isolate these trials from plain, dirty-page and stock workloads.

### Overlap read-only RAM verification with quorum staging

A complete frozen RAM pass already populates and checks the inactive
receiver. The subsequent independent CPU import check used to hash the
seed only after quorum staging. Move that read into the staging interval
for the [opt-in trial](receiver.md#concurrent-quorum-staging-and-paused-ram-verification).
Leave disk staging, CPU import and activation ordered behind both
results. A staged record can survive failed verification, so no failure
may infer a released slot or permission to restart the previous owner.
Keep the original path available by omitting AOS_FP_STAGE.

### Retry FP-context refusals sooner without relaxing capture

In fQgqr9 the controller waited 2055 ms across six FP-context
refusals before accepting an aligned EL0 cut. Reuse the spare
trial's shorter initial waits and then increase the interval to the
existing ceiling. Limit this option to direct transfer with concurrent
fence readback. Avoid changing the busy-storage and timer schedules.
A rejected context is never sufficient evidence to activate or
transfer the guest. See the [replay and cancellation procedure](receiver.md#bounded-early-fp-context-retry).

### Read the second RAM image during source stop

The third sweep previously repeated the complete receiver hash
after source disk revocation. The second image already exists on
an isolated, paused board at cut acceptance. A read-only operation
on that board can overlap console disconnect and storage revocation.
Use a scoped worker and bind success to that seed and its open file.
Keep the complete digest check ahead of the first frozen write.
Checking only changed pages would miss damage to the old image.
The [opt-in profile](receiver.md#read-the-previous-ram-pass-during-source-stop)
retains the default serial path by omission of AOS_FP_STAGE.

### Replace the complete damaged pre-copy image while source RAM survives

At stop-read failure the source disk is already revoked, although
the paused source board and its RAM are still present. Restarting
that writer would require a separate authorized ownership transition.
Instead keep the fence and rebuild from the live paused source under
the [stop-reseed option](receiver.md#rebuild-a-damaged-ram-image-from-the-fenced-source).
Discard all previous page contents by overwriting every guest frame.
Check the new image against a separate frozen QMP read and the normal
pre-commit receiver export. Parallel disk copying stays private until
the complete RAM operation succeeds. This deliberately trades longer
downtime for a chance to finish the same move. Keep strict stop-read
available without automatic repair.

### Retain independent RAM verification after source process death

The failed rebuild confirmation previously left a fully copied
receiver and an incomplete QMP read. Linux keeps the unlinked source
memory alive while its controller descriptor remains open. Use a
separate stopped QEMU reader to check that mapping end to end. Keep
the live prefix as an additional check. Require a reaped source,
a previously accepted frozen snapshot and successful storage denial
before using the [new option](receiver.md#source-emulator-loss-with-retained-host-memory).
Reject early or ambiguous loss. Continue to require the independent
receiver export and existing ownership transitions.

A disposable read-only virt machine probe exited with SIGSEGV.
A none machine read the sentinel at offset zero while in prelaunch.
Use that minimal reader and check its actual mapping twice. It has
access to the full board memory file and belongs in the trusted
lab boundary. Do not attach controller-owned storage or networking.

### Lock the retained source before independent verification

A private read-only QEMU mapping constrains one reader. A second
descriptor could still modify the backing file. Use an opt-in Linux
memfd with fixed length and irreversible write protection once the
original process has exited. A full extra RAM copy would still need
a stable original during the copy. A pathname permission change would
leave existing writers intact. Keep the original comparison and
witness paths available for regression tests. Fail closed on missing
seal support, outstanding writable mappings or unverifiable flags.
This changes the host memory and swap requirements and adds no new
seL4 authority. See the [procedure](receiver.md#kernel-seals-for-retained-board-memory).

### Restrict the Pi payload to the intended board

The previous loader authenticated the payload against its compiled
digest and then jumped on a Pi 4B model. That image targets BCM2712.
Keep one rpi_arm64 U-Boot build and add an explicit model check
after hash verification and immediately before go. The pinned
[U-Boot 2024.07 board code](https://github.com/u-boot/u-boot/blob/v2024.07/board/raspberrypi/rpi/rpi.c)
uses the firmware mailbox revision and publishes board_rev_scheme
and board_rev with CONFIG_ENV_VARS_UBOOT_RUNTIME_CONFIG. Require
scheme 1 and type 0x17. Fail on unknown or absent values. Avoid
using the FAT filename or the supplied DTB as board identity.
The check assumes honest firmware and loader and a trusted console.
A user at the U-Boot prompt can change the environment. This is an
accidental boot safeguard. It provides no secure boot or attestation.

Use [QEMU raspi4b](https://www.qemu.org/docs/master/system/arm/raspi.html)
to test rejection through the real MMC boot command alongside the
positive virtio test on virt. The emulator has no Pi 5 machine.
Requalify the physical model, serial mapping, memory size and firmware
before enabling any physical workload.

### Boot the native ARM member from a separate virt disk

The older membership test injects the ARM loader and signed image with
QEMU's generic loader. Keep that fast path for regression and add a
[disk path](../../boards/qemu-aarch64/native.mk) for admission and
rotation. A Pi firmware or kernel substitution would test a different
machine. Use the [U-Boot 2024.07 ARM recipe](https://docs.u-boot.org/en/v2024.07/board/emulation/qemu-arm.html)
on [QEMU virt](https://www.qemu.org/docs/master/system/arm/virt.html).
The pinned source is shared with the Pi diagnostic. Preserve its licensing
and corresponding source obligations for any future distribution.

    trusted host -> private GPT copy -> OVMF + snapshot -> PC99 survivor
                 -> pinned U-Boot + read-only FAT -> ELF -> native seL4
    host supervisor -> QMP for both, optional CC for ARM -> node gateways
    host credentials -> local three-voter mTLS store -> admission decisions

U-Boot reads at most one byte above each exact size. It checks lengths
and SHA-256 before bootelf uses the program headers. The OS still
verifies its own manifest. Changes to toolchain, firmware, image layout
or signed payload require review and new hashes. The PC disk hash comes
from an independent build receipt because GPT identifiers can change.
The approved desktop ESP is also checked independently. A trusted host
owns the console, firmware, QMP and private storage throughout. The
prompt after rejection permits manual override by that host. No secure
boot, physical fencing or proof extension follows from this test.

### Separate boot storage from the managed guest volume

For the I/O and recovery tests, keep the firmware disk on read-only PCI
and the 64 MiB guest backing store on virtio MMIO bus 8. In this profile
U-Boot must have CONFIG_VIRTIO_MMIO unset. This removes dependence on
probe order and keeps the guest volume out of the firmware's boot search.
The runtime block driver and virtualizer still serve the Buildroot guest.
This is a QEMU configuration constraint. It does not establish hardware
DMA isolation or defend against arbitrary host access.

Use the locally built managed loader and image, with per-build hashes
and lengths, in place of the empty-registry companion. Bound the loader
to 1 MiB at 0x50000000 and image to 88 MiB at 0x48000000. Leave room for
the length probe, FAT overhead and both files. The first implementation
used one host's sizes, which rejected other builds. Pin both private
copies before generating the command and retain the config, firmware,
disk and their measured hashes for replay. The build host and toolchain
are trusted. This gives no independent provenance for the local guest.

### Keep disk custody outside the supervisor under test

A path and digest recovered solely from a dead process would let that
process select the replacement boot media. Keep both with the existing
subreaper, whose lifetime already spans both generations. Refuse any
inconsistent crash report and quarantine the slot on verification
failure. This design depends on survival of one Linux host.

Support a second input mode for reproducing a reviewed emulator build
without a compiler. Accept fixed file lengths and SHA-256 values per
profile in the runner. Never invoke the supplied recipe during replay.
Keep compilation available for testing new sources. Rejecting every
other release requires updating pins and repeating the tests on each
upgrade. The benefit is that changing a manifest beside a disk cannot
silently add a new ARM image to the runner. For rollback use a complete
prior kit in a fresh directory with separate voter data.

### Provision removable devices before seL4 boot

Use the [UEFI 2.11 fallback filenames](https://uefi.org/specs/UEFI/2.11/03_Boot_Manager.html),
[device paths](https://uefi.org/specs/UEFI/2.11/10_Protocols_Device_Path_Protocol.html)
and [Block I/O protocol](https://uefi.org/specs/UEFI/2.11/13_Protocols_Media_Access.html)
on a separate provisioning host. Firmware supplies the storage drivers.
This avoids granting an installer PD raw disk authority on the running
cluster. Keep Linux file export for independent recovery and verification.
A live Linux installer would add a kernel, initramfs and drivers to the
boot media. A native agentOS installer first needs board storage stacks
and DMA containment. Firmware installation depends on the firmware
actually exposing every intended drive.

The [builder](../../xtask/src/qualification/provision/efi.rs) embeds only
nonzero pages from the diagnostic boot region and backup GPT area. It
uses exact-length disks, freshly generated GPT metadata for a resize,
and a distinct first-page enrollment string tied to the disk digest.
An omitted nonzero byte anywhere fails the external whole-disk comparison.
The writer flushes the body, checks enrollment again and writes the first
page last. A torn header or auto-recovery from backup GPT remains possible.
There is no atomic install guarantee. Switch releases by replacing the
complete image and verifying new outputs. Old enrollment is invalid
when the target content digest changes.

Use GNU-EFI 4.0.0 headers only. Preserve the upstream inc notices,
licenses/LICENSE.efilib, licenses/LICENSE.edk2 and architecture-specific
terms including the Linaro notice with any redistribution. The project
keeps the full upstream source archive in the private build cache.
OVMF and AAVMF remain test-host dependencies. The installer embeds
third-party boot software with its own licensing and source obligations.
The local artifacts have no external distribution clearance.

### Overlap the direct RAM scan within the lab controller

Keep one patching thread, one ordered source digest and a separate
receiver digest. A second read of the source could see a later version
during the running passes. A copied frame queue would also grow with
the producer's lead. Instead, move ownership of two 2 MiB buffers
through a one-slot channel. The hashing worker returns each buffer
only after processing it. The receiver worker reads from destination
offsets independently. Both workers join before a pass can succeed.

This costs one extra thread and one extra source frame relative to
the sequential source digest. In-place token matching keeps only
the boundary window. Keep full readback and the original stop,
fence and activation sequence. Revert the host optimization if CPU
contention dominates on another host. No image format change or
guest update is required.

### Keep paced context retries experimental

The [paced profile](receiver.md#paced-fp-context-export-retries)
holds the middle FP-context waits at 69 ms. Its purpose is to
limit time spent waiting during repeated refusals without changing
the VMM's decision about a safe guest cut. Retain the original
context option and the existing default. Shorter waits also reduce
time for the source to drain interrupts and can increase cumulative
suspension if more attempts are required. Preserve the twelfth
refusal cancellation path. Neither schedule guarantees convergence.

A separate upper and lower bound for rejected suspensions makes
this tradeoff measurable. Reducing the retry budget cannot resolve
a missed deadline on a first-attempt success. Measure the quorum
transactions, receiver activation and post-dispatch network path
with the same workload before changing defaults.

### Wait for the transaction child to exit on Linux

Use a pidfd on a fresh, unreaped controller child where supported.
This avoids repeatedly sampling exit status and sleeping up to 80 ms
on slower transactions. Continue checking the exact child's exit
status and the returned transaction result. A timeout, unexpected
readiness or failed child must not grant ownership. An interrupted
poll recomputes the remaining time. When opening a pidfd is unavailable,
keep the existing bounded polling path. No new process can signal
another controller's children through this change.

The [observed ranges](dec21/exit-wait/README.md) overlap. The decision
rests on waiting for a specific event with a bounded deadline. There
is no demonstrated end-to-end speedup. Keep the per-command authenticated
client and separate durable transaction checks. A persistent client
would need equivalent identity, cancellation and ambiguous-reply tests.

### Guest callback scheduling diagnostics

Extend the direct clock test with the same shell counters as the
retained spare workload. The additional diagnostic permission is
limited to the test job reading its own guest process statistics.
The controller already has console and RAM access in this private
lab. No extra PD, cross-guest inspection path or kernel change is
needed. Do not use guest-provided counters to grant ownership or
compute host downtime. Changing the witness priority alters the
workload. Neither sampled priority replaces the unsampled baseline.

### ARM diagnostic service handoff

Keep the SDK's static domains and use separate protected-call channels.
A generation counter alone would let the old client predict the next
token. Bind each operation to the caller channel, protocol phase and
epoch. A failed or unexpected fault leaves the service unavailable.
Use a separate successor page to test the old worker's missing mapping.
Actual reuse needs a trusted allocator, endpoint revocation and frame
scrubbing in the native runtime. Adding those to a board probe would
give the diagnostic privileges absent from its current threat model.
Keep both [media profiles](../../xtask/src/qualification/provision.rs)
for offline rollback, with exact disk, partition, firmware reader and
payload pairs. A newly built archive has its own GPT identities and
must be reviewed before admission to the fixed installer test.

### Bind the portable lab to one desktop release

Use a separate Cargo binary with a fixed list of suites and child roles.
The full development CLI remains the source-build interface. A renamed
xtask binary allowed callers to omit the portable environment or dispatch
other commands. A shell wrapper would leave that interface in the kit.
The dedicated binary shares the existing qualification library and the
guardian. Its release-specific desktop pin adds rebuild work for each
new GPT identity. The ARM inputs retain the existing managed and empty
profile pins. This decision does not change native service or kernel
authority. See the [trial record](dec21/disk-runner/README.md).

### Confirm an interrupted stop while the observer retains custody

A lost stop reply can describe either a still-reserved guest or a
committed release. Retrying a delete against a reused owner risks
retiring another incarnation. Reading the owner alone misses a wrong
volume pin. Keep the verified guest disk locked outside the client
process. After client death and revocation, compare start, stop and
absence of ownership and spare allocation in a single read-only
transaction. Only write a local admission decision for a matching
permanent receipt. Leave mismatches quarantined. This keeps store
credentials outside the cleanup guardian and requires a surviving
observer and quorum until decision publication.
See [the protocol](custody.md#lost-cold-stop-transaction-reply).

### Reconcile release before granting another publisher

For [installed disk recovery](dec21/release-cut/README.md), persist
the job identity, original issue and claim revisions, and verified
disk digest before sending release. After the supervisor dies,
authenticate the reopened voters and rotate credentials. A candidate
read selects the transaction. Only the subsequent comparisons authorize
the transition. A missing release with a matching reservation permits
quarantine and conditional publication. A matching committed pair
permits retirement of the surviving PC generation without rewriting
the disk or delegating publication. Reject mixed records. Compare
again before admitting a child.

Blind retry would obscure whether a previous publication succeeded.
Trusting the client exit code would treat an unsuccessful comparison
as success. This protocol relies on the observer retaining a private
local filesystem, adopting every remaining process and fencing both
boards. It covers the two tested cuts. A power failure, independent
observer death, remote device ownership and a competing storage writer
require additional evidence.

### Observe a release request before killing the supervisor

A completed client process with discarded output cannot establish
that a request was outstanding at failure. In the private Linux lab,
select the leader by current three-member status. Block replication
by stopping each directly owned follower and waiting for the kernel
stop notification. Record the client PID in the synced intent before
writing to its input pipe. Measure started and handled KV Txns plus
the pending proposal gauge via the authenticated leader endpoint.
The counters are endpoint-wide. They require a dedicated idle cluster
and cannot attribute requests in a shared deployment.

The observation selects a fault window. The durable decision comes
from the reopened quorum. A proposal pending at the observed instant
can appear in the elected history or be absent. The [three trials](dec21/inflight/README.md)
showed both outcomes. Always condition any retry on the original
claim and exact slot, then verify the disk and release together.
The observer, local storage, process control, authenticated metrics
reader and controller credentials remain trusted. No remote client,
physical power or host failure is inferred.

### Limit diagnostic writer admission to USB

The HP inventory includes SATA and NVMe storage. Previous firmware
tests showed that unmarked internal devices stayed unchanged. A copied
enrollment page on a matching blank disk could satisfy the same checks
as an intended target. The exported UEFI loader now also checks the
whole disk's firmware device path before admitting a marked target.
Refuse the entire operation on an unsupported marked path, even if
another drive could qualify. Keep unique enrollment, exact geometry,
empty media, readback and error handling independent of transport.

The accepted form is an optional standard ACPI root, one or more PCI
nodes, one or more USB nodes, optionally one logical unit, and a single
end node. Reject missing paths, incorrect node sizes, unsupported node
types, instance boundaries and paths longer than 64 nodes including
the end. Firmware supplies the path buffer and is trusted. An internal
USB connection remains possible. This is a transport restriction only.

USB firmware did not propagate backend flushes in earlier QEMU tests.
A [separate fixture](dec21/usb-target/README.md) uses the same data
and writer routines with a PCI-only path predicate so the virtio-blk
flush and error tests still exercise both firmware architectures. It
lives in private scratch. Only the USB image is exported. Different
transport paths can have different failure behavior. No hardware
deployment or physical persistence claim follows.
