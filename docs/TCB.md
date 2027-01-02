# agentOS Trusted Computing Base

**This page is binding.** If a component is not listed here, it is not trusted
and must not own a device frame, an IRQ, or guest RAM. QEMU is a hardware
emulator for prototyping. On a board, the same PDs own the real devices.

The authoritative current architecture is [DESIGN.md](../DESIGN.md), reviewed
for v0.11.0. This document supplies the binding resource ownership details and
revision-specific qualification boundaries that the design summarizes.
The [qualification audit](qualification/audit.md) adds a test-only external
trust boundary. A QMP controller can read or replace an entire emulated
machine, including every PD and guest. Its gateway, quorum members, keys,
temp directories and host require isolation from tenants. These tools add
no hardware-owning PD or runtime grant to the default descriptor.
The [voter transport experiment](qualification/roles.md#voter-transport-separation)
separates peer, API and client credentials. The Linux harness retains
access to all keys, including retired material during negative tests.
The combined host trust boundary remains unchanged.
The [lab guardian](qualification/runbook.md#linux-lab-cleanup) trusts the host kernel, procfs, local scratch filesystem, launcher and other processes with the same UID. Its subreaper has process control over the test tree and access to all lab secrets. The directory check detects replacement before removal. It cannot prevent concurrent tampering by a trusted host user.
The [export lab](qualification/arm-checkpoint.md) trusts root, the primary
VMM, developer CC operator, debug UART reader, QMP controller and private
scratch storage with all workload data. Only the test build gives the VMM
two writable diagnostic pages for the boot frame map, registers and
software interrupt state. The [receiver](qualification/receiver.md) also
trusts the host controller with write access to its full emulated RAM.
The optional final receiver scan relies on the paused QEMU machine and
Linux shared backing referring to the same memory throughout import.
A hostile host can falsify both observations. The private damage test
writes only to an isolated disposable receiver before activation.
Protected trials also entrust the private scratch filesystem with a
full copy of guest RAM. The original frozen digest and staged ownership
remain authoritative. The lab guardian removes the copy on exit. There
is no secure erasure guarantee or service for opening it from a tenant.
The replacement test requires exclusive controller custody of both
receivers and providers. Local process exit and a private NBD endpoint
are meaningful only inside this lab. The original controller and quorum
must stay alive and trusted throughout.
In the v7 export test the VMM publishes a local block queue generation
on the source diagnostic page. Only the existing trusted controller
reads it through file-backed RAM. It discloses queue timing and must
remain private. It grants no device access or export authority. Even a
valid signal can race new I/O. The suspended preflight remains mandatory.
Only its own initial frame map determines the destination offsets. The
ordinary import build detaches the guest SC and accepts no activation request.
The separate [execution experiment](qualification/execution.md) trusts
the disposable controller to fence the original process, replace all
RAM and request dispatch. A fixed EL1 stub runs in the new guest address
space before import to initialise its existing virtual GIC CPU interface.
It gains no additional IRQ, device frame or host capability. The guest
and lab network hold only test data. The privileged emulator process can
bypass all of these controls. No production image may enable the test.
The [prepared receiver](qualification/standby.md) also trusts the local
controller to hold the open raw disk inode, populate it only under QMP
pause after source exit, and attach the private socket relay only after
commit. Concurrent emulators consume separate RAM and disk space. The
controller can bypass this sequencing and observe all lab traffic.
The optional spare shares this trust boundary. The same controller has
authority over all three emulators, both HTTP endpoints and the slot key.
The capacity transaction does not constrain a malicious controller or
enforce host memory limits. The receipt digest is visible to that host.
The [supervisor crash experiment](qualification/supervisor.md) adds a trusted Linux subreaper and local reconciliation processes with controller credentials. They can inspect guest disks and release reservations. Their custody evidence is local to one trusted host. In recovery mode the subreaper also controls replacement boot media, QMP and the new switch.
The [replacement process](qualification/custody.md) inherits the same authority through private lab credentials. It trusts the prior custodian’s exit evidence and the harness that retains local storage and owns etcd. The one-use transaction cannot constrain a malicious holder of those credentials.
The [role experiment](qualification/roles.md) trusts the bootstrap administrator and decision broker. It isolates requests by presented certificate at etcd. Processes still share host file authority, and an old watch can outlive its reader grant.
The [notification lab](qualification/notifications.md) trusts its single broker, observer thread, TLS credentials and separate quorum with lifecycle metadata. It adds no access to device frames, IPC endpoints or guest memory.
The [active writer recovery trial](qualification/writer.md#recovery-from-loss-of-a-running-destination)
also trusts the host to retain the original loader and signed boot image,
reap the crashed target, keep its backing files private and change quorum
ownership before cold boot. The guest reports its synchronized prefix.
Independent host checks validate disk contents for this deterministic
workload. They cannot authenticate arbitrary guest reports, exclude a
malicious host writer or attest to physical media durability.
The [cancelled dispatch test](qualification/dec24/intent-cancel/README.md)
also requires the original sole QMP controller to hold the receiver
paused through process exit. It trusts that controller to attest that it
never sent resume. A durable PID, grant or intent cannot replace this
observation. Never authorize cold takeover by a replacement on this basis.
The [controller replacement trials](qualification/controller.md) delegate
the promotion and activation claim to separate xtask processes with
the lab controller's etcd client credentials. These processes share the
supervisor's UID and can exercise the full client authority. The
supervisor still owns QMP, fds for private media, the network relay and
the only tested dispatch path. The transaction protocol assumes all
clients follow it. It does not constrain a malicious store administrator
or isolate processes on the builder.
The [v7 and reuse experiments](qualification/receiver.md#address-independent-el0-handoff)
add no PD or kernel patch. The managed Buildroot test alone can overwrite
registers on a retiring TCB after the DESTROY transition. Its active
probe runs in guest RAM before revocation. Keep the image and test
operator trusted. A test crash at this point requires board disposal.
Do not use this diagnostic to destroy untrusted workloads.
The [live FP diagnostic](qualification/receiver.md#live-fp-state) trusts
the single Buildroot lab workload, exclusive guest RAM and QEMU TCG.
The VMM temporarily replaces 1 KiB at guest GPA 0x40000000 and runs a
fixed EL1 routine on the same TCB using the existing scheduling context.
No kernel memory, new caps or guest-visible mappings are granted.
A compromised guest or DMA writer could invalidate scratch contents.
Exclude tenants, physical caches, passthrough, SMP and hardware deployment.
The [v5 checks](qualification/queue-cut.md) trust the controller to keep
guest RAM immutable during validation and apply. The local queue checks
cannot fence another host or prevent a resumed guest rewriting descriptors.
Never run it with untrusted operators, tenant workloads or recycled RAM. The standalone Pi
diagnostic trusts firmware, U-Boot, the debug kernel and Microkit monitor.
Its worker and observer own no device frames, guest memory or IRQs.

On the PL011 path the trusted driver checks the opening endpoint badge on
every client-slot call and rejects requests of the wrong size. Arm root
allocates a 4 KiB page per allowlisted PD and reserves badge zero for its
own page. The driver can access all pages. Root supplies a read-only policy
for its sparse page bank, input and baud changes. Protect descriptor names
and minting of endpoint caps. Delegating the same badge would share identity.
The [decimal port label](qualification/dec26/serial-labels/) is caller-selected.
Two clients may select the same number. Raw writes can imitate any banner.
Only the endpoint badge binds the slot to its owner.
Ordinary diagnostic clients may write but cannot subscribe to UART input
or reconfigure the port. The IRQ test parent gets input and the contract
runner gets both operations in their respective test images.
All slots can observe the [shared line rate](qualification/dec25/serial-baud/README.md)
through STATUS. Only an authorized port-zero slot can change it. This
reveals configuration changes to other clients. Flags and counters remain
local to the slot.
Root designates the collector's badge in that policy. The [OPEN limit](qualification/dec24/serial-quota/README.md)
is two slots per badge across ports. Preserve two slots for root and
one for the collector. Several clients can still consume ordinary
capacity or interfere with timing. Output has no authenticated origin.
Do not grant this interface to arbitrary agents.
See [operation tests](qualification/dec24/serial-authority/README.md).
See [full-width request validation](qualification/dec24/serial-header/README.md) for the PL011 label and register checks.
Input work is [bounded per poll](qualification/dec24/serial-overflow/README.md). Continuous IRQ arrivals can still delay RPCs. A software loss flag requires resynchronization.
The [repeated burst test](qualification/dec25/trace-irq-window/README.md) uses the authorized RX test slot during serial pressure. Its finite input and sticky loss checks establish no bound for a continuous IRQ source.
The x86 driver and the separate virtio serial queues have distinct contracts.
The [v0.8.0 release](https://github.com/jordanhubbard/agentos/releases/tag/v0.8.0)
at `619652b34fa9458338fd69514773a86a167ce992` qualifies VNET routing and CRUD
with two Linux initramfs guests and, separately, Debian/FreeBSD multi-user
functional sessions. It does not requalify every historical hardware or
graphics result below. Review both documents for each release.

September 22 qualification checkpoint: the [release evidence index](evidence/2026-09-22-release/README.md)
adds final-SDK 2 GiB reclamation, concurrent guest recreation and paired native
GUI results. Revision-specific paragraphs below preserve their original
qualification boundaries; later evidence supersedes only the named tests,
not their physical-hardware or broader security limitations.

This page describes two things and keeps them apart: what **boots today**
(verifiable against `kernel/agentos-root-task/agentos.toml`) and the **target
shape**. A claim that belongs to the target column is not an OS claim until the
manifest and the gate agree with it.

The private x86 RTC now accepts both divider-reset encodings used while
setting its calendar. Reset freezes calendar progression, UIP and new polled
status flags; restoring the normal divider starts a fresh modeled second.
Linux's SET/reset/write/release sequence is covered by host tests, including
peer-clock independence and rejection without mutation. Interrupt enables,
host RTC access and persistent time remain outside this model. Native Arch
installation and a fresh boot from its persistent root passed; the
[installation receipt](evidence/2026-09-26-release/arch-install.json) retains
the exact source and qualification boundaries.

The optional `GUEST_INPUT` AArch64 variant adds `input_virt`, a bounded input
queue virtualizer. It owns no hardware frame, IRQ, or guest execution cap.
Root maps one event page per VMM and a separate CC frontend page; only the
virtualizer maps all three. CC resolves public guest handles before submitting
input batches. VMMs consume only their own keyboard/pointer queues and emulate
two faulting virtio-input devices. Input notifications confer send-only wakeup
authority, never access to another client's queues. Target enumeration and
delivery, including held/disconnected-input release across managed Debian
recreation, passed in the [two retained ARM runs](evidence/2026-09-19-spark/graphics-recreation-repeat.json).
Those receipts do not establish target peer-input mapping isolation.

## Privilege

FreeBSD's AArch64 release profile requests normal multi-user startup, without
the single-user `-s` argument. Its functional SSH session additionally checks
that `RB_SINGLE` is absent from `debug.boothowto` and that `who` records the
root console login on `ttyu0`; a rescue-shell prompt fails qualification.
An SSH daemon alone, or PID 1's command line alone, is not a multi-user proof.
The DVD root and bounded RAM-backed writable mounts still provide ephemeral
live userspace, not a persistent FreeBSD installation. The focused target
proof is `make e2e-freebsd15`; release integration also requires
`make demo-test`. The [local qualification](evidence/2026-12-04-multiuser/README.md)
retains both successful functional sessions and their revision boundaries;
final release claims require the prepared revision's checked receipt.
The paired Debian scenario also requires systemd as PID 1 and an active
`multi-user.target`, rather than treating an SSH listener as sufficient.

`fault_handler` now receives a private fault-ring region. Root allocates one
2 MiB frame and maps it into that PD's VSpace at `AOS_FAULT_RING_VA`
(`platform/include/platform/fault_ring.h`) before starting its thread, and
refuses the boot if the mapping fails. No other domain maps that frame, and it
conveys no device, IRQ or guest authority; reading the ring remains an IPC
operation on `fault_handler`'s own endpoint. The grant is recorded in the
capability ledger, so the published authority page reports `fault_handler` with
two frames — its IPC buffer and the ring — rather than silently omitting it.
Until this existed the PD's `fault_ring_vaddr` symbol was never assigned on any
architecture, so it stored its ring header through NULL and died at its first
instruction after entry while every boot test still passed; `serial_pd` owned
the UART by then, so the kernel's fault report never reached the console. It
did reach the console on riscv64, where the root task keeps the UART — that is
how `make test-riscv64` came to assert one known fault, and why it now asserts
none.
`make test-fault-handler` now requires the PD to reach its IPC loop and to
round-trip writes at ring offset 0, at the last entry slot, and at the final
byte of the 256 KiB ring. That is a liveness and usable-storage proof only: no
domain is made to fault in that test, so fault delivery into the ring and the
restart-policy path remain unqualified.

VM manager now binds the guest ID returned by a successful coordinator CREATE
reply to that dedicated slot and endpoint. Later lifecycle, input and console
requests use that binding, rather than assuming guest ID zero. A malformed
CREATE reply prevents BOOT; failed creation and successful teardown clear the
binding. This does not change public handle allocation or grant new authority.

The opt-in `X86_DUAL_GUEST=1` managed Linux composition now adds a secondary
coordinator and a separate bootstrap/AP runner pair. Root provisions them
through the existing per-owner guest RAM, EPT, TCB and queue paths. The
secondary coordinator and adapters are compiled in their own build directory,
with a distinct verified manifest and client/media one. VM manager and queue
virtualizers are compiled with both routes enabled; only driver PDs receive
hardware mappings. In the dual composition, root receives diagnostic reports
from either coordinator on a root-owned endpoint. Each coordinator gets only
send authority with its immutable service identity as a badge; neither can
receive reports or transfer capabilities through it. The first report names
its coordinator. This is not a combined two-guest success reporter. Later
[concurrent reboot](evidence/2026-09-19-spark/intel-current-dual-reboots.json)
and [same-LBA storage](evidence/2026-09-19-spark/intel-current-same-lba.json)
receipts qualify their recorded Intel compositions; the report mechanism
alone does not prove those outcomes.

The x86 coordinator now selects runner ownership and queue revocation pools
by its root-assigned slot. A separately compiled secondary coordinator uses
client/media one for canonical device attachment and reconstruction; its
manifest must match that build identity. The default descriptor still spawns
only the primary guest and its runner pair. Secondary compilation and profile
admission tests do not establish concurrent guest provisioning or storage
isolation; those remain v0.4 acceptance requirements.

The host block driver accepts a bounded PCI media set in shared DMA metadata
version 3, retaining support for the earlier MMIO and single-PCI versions.
Root maps each disk's registers at a distinct driver-only address range;
the existing per-media DMA and queue areas stay separate. An opt-in
`X86_SECONDARY_BLOCK=1` build expects a second modern virtio-blk function at
00:08.0 and refuses startup if its discovery or mapping fails. This extends
the existing block-driver authority, not VMM hardware access. Host layout and
firmware compile checks do not establish native two-disk or concurrent guest
acceptance.

`make gate-x86_64-smp` now requires two online Linux CPUs and overlapping
CPU-affined x87/SSE workers in both managed lifecycle generations. The
freestanding C/Assembly payload runs only inside the guest, over the existing
pinned SSH qualification path, and adds no target authority. Its result and
errors are retained per generation. See [x86 SMP qualification](x86-smp.md).
Host compilation and tests pass. The approved CR2 dependency candidate passed
both native workload generations at `de1458c`; its
[receipt](evidence/2026-09-19-spark/cr2-intel-smp.json) does not establish default
SDK adoption or final release qualification.

The firmware coordinator now retains a separate native runner sequence,
entry/exit snapshot, timer-initialization state and LAPIC/startup record for
each of its two provisioned CPU contexts. VMCS and register operations use
the selected context's VCPU capability. Selection rejects an outstanding
runner call, and control transitions require both runners to be quiescent.
Destroy retires both contexts' saved guest state; reconstruction initializes
fresh startup state while preserving the persistent executors' IPC sequences.
The second-runner target qualification uses this same selection and entry
path and checks bootstrap-context preservation and AP snapshot retirement.
At `b69a7a7`, the full Spark gate, Intel teardown, and two managed single-CPU
Debian generations passed; the [context receipt](evidence/2026-09-18-spark/x86-context.json)
retains exact commands and artifacts.
The coordinator now applies guest INIT by replacing the selected CPU's VCPU
through its private child pool, then applies the first SIPI before marking
that CPU runnable. Round-robin selection skips CPUs awaiting reset or startup.
Every entry arms a bounded VMX timer, including the first AP entry. If no CPU
is runnable, the coordinator continues servicing lifecycle IPC. Shared device
handling remains serialized between entries, and I/O APIC routes address all
admitted runnable contexts. Host and target profile binding admit one or two
provisioned CPUs; the explicit `debian-amd64-2cpu` profile selects two with
matching ACPI and CPUID identities and I/O APIC ID 15. The new scheduling path
still requires Intel multi-CPU qualification; profile admission is not proof
of Linux SMP or workload isolation.

The first two-CPU Debian attempt at `073f890` reached Linux AP startup and
failed on CMOS shutdown-status write `0x0a` to index `0x0f`. The config model
now retains cold/warm CPU-start values zero and `0x0a` in guest-private state,
reset to zero on reconstruction. Other shutdown codes remain rejected.
This matches Linux's warm-reset marker around INIT/SIPI and does not grant
host RTC, reset, persistent CMOS or sleep authority. Native continuation
past this point still requires qualification.

The x86 ACPI bundle builder now derives MADT/SSDT lengths, root-table
relocations and fw_cfg file sizes from an explicitly supplied topology.
The firmware CPU-count fields use that same bundle. CPUID now has a bounded
topology interface for one package with one thread per core and contiguous
APIC IDs; the coordinator supplies its current LAPIC identity and ACPI count.
Host tests relocate every supported ACPI count at three guest addresses,
check CPU identities and checksums, and reject invalid configurations without
mutation. CPUID tests decode unique core/package identities for every supported
count and check termination leaves. These interfaces can describe up to 32
CPUs; they do not allocate them. Default admission and the installed default
bundle remain one CPU, preserving its original guest-visible bytes. The full
Spark gate and Intel teardown regression passed at `e91cfba`; the
[topology receipt](evidence/2026-09-18-spark/x86-topology.json) records the
commands and retained artifacts. Native multi-CPU startup and workload
acceptance remain outstanding.

The x86 firmware composition now reserves two private execution runners.
Each has its own native TCB, VSpace, IPC buffer, scheduling context and
16 KiB VCPU child pool. Their endpoint grants are coordinator-only; both
VCPUs use the guest's shared EPT. Whole-guest reconstruction binds both fresh
VCPUs, while per-CPU reconstruction can revoke either child independently.
The default profile still admits one guest CPU. The Intel teardown
qualification passed a real-mode HLT through the second runner in
each reconstruction pass and checked that the bootstrap RIP was unchanged.
The full Spark gate also passed at `1951d52`. The
[second-runner receipt](evidence/2026-09-18-spark/x86-second-runner.json)
records retained images, logs and hashes. Linux AP startup,
matching topology and multi-CPU workload acceptance remain unfinished.

LAPIC state now carries an immutable physical APIC ID and bootstrap flag.
APIC ID reads, physical interrupt routing, self-IPIs and the APIC-base MSR
use that context rather than assuming CPU zero. Host tests cover all usable
xAPIC IDs, broadcast-ID rejection and isolation between destination contexts.
The second native execution context is provisioned and separately qualified
above; guest-driven INIT/SIPI and multi-CPU lifecycle acceptance remain pending.
These LAPIC host checks do
not establish multi-CPU guest execution.

The private x86 execution runner is a VMM component with a
versioned IPC contract in `contracts/x86_runner.h`. Its server executes one
VMEnter per accepted sequence, snapshots the returned registers before reply
IPC, rejects duplicate commands, and latches ambiguous execution failures.
The firmware manifests now start `x86_runner.elf` before the coordinator.
Root binds the existing bootstrap VCPU and EPT to this runner's native TCB,
and grants only the coordinator a send/grant-reply endpoint cap with a fixed
owner badge. The runner has its own native TCB, VSpace and IPC buffer, with
no device frames, IRQs or guest RAM aliases. The coordinator retains the
runner TCB capability for EPT/VCPU reconstruction. It makes synchronous entry
calls and handles devices and lifecycle changes after their replies; runner
sequence state persists across guest recreation. Additional CPUs and AP startup
remain pending. At `c9100fc`, the full Spark gate and Intel Linux userspace
teardown qualification passed through runner IPC. Two managed Debian login,
pinned SSH, console-input and destroy/recreate generations also passed, with
stale handles rejected. The [runner receipt](evidence/2026-09-18-spark/x86-runner.json)
records exact commands and artifact hashes. This qualifies the private runner
for the existing bootstrap CPU; it does not establish multi-vCPU execution.

The bootstrap VCPU is now allocated below a private 16 KiB child untyped at
cap slot 507, itself below the guest execution pool. Revoking the child can
remove that CPU and all its aliases without revoking EPT or sibling objects.
The coordinator must exclude VM entry and retire the old exit snapshot before
reconstruction, then bind and initialize the replacement before it is runnable.
Whole-guest teardown still revokes the parent pool and therefore removes the
child as well. At `19c611f`, the full Spark gate and Intel teardown gate
passed. The native check invalidated the old CPU alias, rebound a fresh CPU
to the retained EPT, and verified that the sibling VCPU's startup state
remained intact. The [CPU pool receipt](evidence/2026-09-18-spark/x86-cpu-pool.json)
records these bounded checks; executing multiple CPUs remains unqualified.

The bounded `x86_smp` controller helper handles fixed edge IPIs, INIT and
SIPI across up to 32 already-admitted contexts. It resolves physical, flat
logical, cluster logical and shorthand destinations before mutation; invalid
commands or topology leave all contexts unchanged. INIT records native reset
work, and the first accepted SIPI records startup work without executing it.
The coordinator must apply that work to the native VCPU before marking it
runnable. This helper is host-tested but not yet connected to firmware ICR
handling. INIT/reset behavior follows Intel SDM Volume 3A sections 10.4 and
12.4.7; no runtime CPU creation or multi-CPU execution is established here.

Firmware reset and SIPI setup now accept an explicit admitted VCPU capability.
SIPI setup requires a fresh, stopped VCPU, installs its real-mode startup page
and publishes entry inputs only after checked VMCS writes succeed. The Intel
teardown qualification additionally allocates a separate second VCPU from
the private execution pool, checks startup vectors 0, 8 and 255, checks that
bootstrap state is unchanged, rejects vector 256, and verifies revocation.
This additional vCPU is not bound or entered by that test. At `92879a3`, these
checks passed on Intel, along with the full Spark gate. The
[AP startup receipt](evidence/2026-09-18-spark/x86-ap-startup.json) records the
commands and artifact hashes. Normal guest admission remains one CPU.

The [Rocky experiment](qualification/rocky.md) adds an explicit x86-64-v2
plus 64-byte CLFLUSH model on a single Intel guest vCPU. It requires
matching host feature bits and line size. The existing CPUID baseline
remains the default. CPU exposure and cache operations do not provide
side-channel isolation or a migration contract.

The [installed EFI storage trial](qualification/dec24/efi-fence/README.md) trusts the Linux controller, account, file system, QEMU and nbdkit provider. Its local grant checks apply to NBD clients. A raw file descriptor in the hands of an administrator bypasses them. No new seL4 device grant is involved.

The Arm PL011 driver recognizes IRQ 33 by its sole reserved notification badge 1. Serial endpoint callers have zero low badge bits. Preserve this separation when adding grants. [Input evidence](qualification/dec24/trace-donate/README.md) covers QEMU. All open diagnostic clients on port zero can receive that input.

In the AArch64 [collector fault test](qualification/trace-batch.md#collector-fault-and-console-contention),
root gives the existing log_drain TCB its own fault badge. CC can saturate
only its existing producer slot. It uses the independent serial service
for evidence while the collector remains faulted. No test client gains
access to another ring. The inspection page describes boot state only.

The [opt-in guest PCI transport](qualification/pci.md) extends the trusted
Intel VMM parser with PCI configuration cycles, BAR faults, INTx masking
and queue state. The guest cannot use it to configure host PCI devices.
Root still assigns host frames and IRQs only to existing driver PDs.
Guest ring metadata is checked against private RAM and other ready rings
before mapping. Payload validation, queue lifetimes, virtualizers and the
host drivers remain in the I/O trust boundary. Guest console output is
untrusted test evidence. A guest can fabricate replies and induce denial
of service. No PCI snapshot ABI or formal assurance is claimed.

The x86 firmware profile binder enforces CPU-feature requests against the
synthetic CPUID model before VM entry. Its fixed baseline exposes x87 (FP)
and SSE/SSE2 (SIMD); crypto (AES/PCLMUL), RNG (RDRAND/RDSEED), AVX-family
vectors and nested virtualization are not advertised. For baseline profiles, requirements outside
that baseline and prohibitions of FP/SIMD are rejected by both host tooling
and target binding. The pinned Debian profile declares this policy explicitly.
This is CPUID exposure admission, not instruction trapping or a configurable
CPU implementation. Host tests exhaust the feature masks and compare them
with generated CPUID. At `42833d5`, the full Spark gate and two managed Intel
Debian login/SSH/input/destroy cycles passed. Pinned SSH reported FPU/SSE/SSE2
and none of the prohibited feature flags. The
[CPU profile receipt](evidence/2026-09-18-spark/x86-cpu-profile.json) retains
commands, hashes and the guest-visible witness. Multi-vCPU execution and final
release acceptance remain pending.

The x86 firmware VMM now polls its service endpoint between VM entries and
uses the shared guest lifecycle state machine. SUSPEND keeps the native VMM
thread in its IPC loop; RESUME permits VM entry again with the saved exit
state. DESTROY drains/detaches devices and revokes private resources, with
failed cleanup remaining non-resumable. The virtual clock continues during
suspension. The default firmware composition auto-boots through the lifecycle
handler. The managed variant instead waits for CREATE/BOOT before its first
VM entry, retaining reset-entry inputs in native memory across startup IPC.
Its ordinary `vm_manager` PD receives only the VMM service endpoint, with no
device, IRQ, guest-memory or execution capability. It rejects RAM requests
above the provisioned capacity and reports the actual VMM alias and guest
physical base. The qualification client exercises this manager before allowing
Linux to run. External CC/GUI integration and managed recreation are qualified
separately below.
The [managed-start receipt](evidence/2026-09-18-spark/x86-managed-start.json)
records Intel manager/lifecycle qualification and the full Spark gate at
`8ebb8ed`, plus the default Debian boot/SSH regression at `d563b67` after
correcting an automatic-start-only variable declaration collision.

The opt-in `X86_CC_PCI` composition assigns the modern VirtIO console function
at PCI 00:07.0 to CC, extending its existing host-console device ownership to
x86. Root orders its device-page reservations with block/network reservations
and rejects pages shared across device classes. CC receives three private DMA
pages and a read-only startup record; bus mastering is enabled only after all
mappings succeed. CC replaces the COM2 frontend driver in this composition
and owns the serial virtualizer's frontend page. Guests retain only their own
serial queues. The [initial socket receipt](evidence/2026-09-18-spark/x86-cc-inventory.json)
records successful empty-inventory and boot-inspection requests through the
Intel PCI transport, plus the full Spark gate. The subsequent
[external lifecycle receipt](evidence/2026-09-18-spark/x86-cc-lifecycle.json)
records CREATE/status/suspend/resume/destroy of the firmware guest and correct
boot-reserved RAM reporting. CC mode defaults to 256 MiB and uses caller-controlled
lifetime; native qualification retains its 65536-exit bound. The
[external Linux receipt](evidence/2026-09-18-spark/x86-cc-linux.json) qualifies
explicit CC creation, Debian login and terminal input echo, pinned SSH,
destruction and stale-handle rejection. An early manager call during the
initial block read now receives `GUEST_ERR_NOT_READY` without changing guest
state; the caller retries after initialization. This uses existing endpoint
and notification authority. The native external GUI subsequently qualified
creation, Debian login and terminal input echo, suspend/resume with fresh echo,
and destruction on Intel at `3fcdf58`; the
[GUI receipt](https://github.com/jordanhubbard/agentos_gui/blob/dab03f466ce6d879781a04b7f1fd87aa5f2c7bab/docs/evidence/2026-09-18-intel-console.json)
records exact binaries and screenshots. `MSG_CC_LOG_STREAM` mode one addresses
active public guest handles directly, avoiding the legacy slot-number ambiguity.
It uses the same frontend queues and guest registry, with no new capabilities.
Legacy slot mode remains supported. The managed recreation qualification below
extends this single-guest lifecycle path. Concurrent native GUI streams and
graphical Intel GUI acceptance remain pending.

Managed x86 CREATE after complete DESTROY now reconstructs private execution,
RAM/ROM and service queues, clears retained device/serial/clock state, restores
firmware CPU state and uses a fresh VM entry. Root delegates authority only at
boot. A reconstruction error latches the slot DEAD; cleanup requires validated
backend detach replies before revoking partial resources. Ambiguous REBIND
failures do not permit guessing a generation for automatic retry. At `8d1c319`,
the binary CC gate passed two pinned Debian login/SSH/input/destroy cycles in
one seL4 boot with distinct public handles and stale-handle rejection; full
Spark and host gates also passed. The
[managed recreation receipt](evidence/2026-09-18-spark/x86-managed-recreation.json)
records the test-harness failure and correction. The production reconstruction
coordinator now has sanitizer-backed host failure injection at all eleven
construction stages, three detach boundaries and five resource-release
boundaries. It retains ambiguous REBIND ownership and resumes partial cleanup
at the failed release without publishing readiness. At `3ea3554`, the full
host/Spark gates and managed Intel two-boot regression passed again; see the
[transaction receipt](evidence/2026-09-18-spark/x86-recreation-transaction.json).
The native external GUI at `93c4723`, running on Spark through SSH Unix-socket
forwarding to the same Intel runtime, also completed two create/login-prompt/
input-echo/destroy cycles in one seL4 boot. Handles 1 and 2 had fresh console
output and distinct input markers; destruction returned empty inventory each
time. The [native GUI recreation receipt](evidence/2026-09-18-spark/x86-native-gui-recreation.json)
retains binary hashes, screenshots and observed launch rough edges, including
the separately tracked RAM-field editing defect. This proves the external
console/lifecycle path, not graphical guest display or dynamic RAM allocation.
Native transport fault injection is not claimed. A replay of the earlier
one-shot serial qualification reproduced a validated `BUSY` detach reply
(detail `0x0c83`, first reconstruction cycle). The corrected caller retries
only this contracted transient response and still requires successful detach
before revocation. Three consecutive Intel runs of the corrected revision
passed; the [race receipt](evidence/2026-09-18-spark/serial-detach-race.json)
retains the failing replay, correction and successful regressions. Older coarse
failure records remain retained without claiming an exact retroactive diagnosis.
Canonical integration and remaining roadmap acceptance are still pending;
this is not v0.4 release acceptance.

The x86 firmware VMM receives a dedicated ASID pool for its EPT namespace at
boot, retained outside the revocable VCPU/EPT object pool. Root assigns the
initial EPT through that private pool and moves its capability to the VMM;
the system-wide ASID controller remains with root. The bounded reconstruction
helper can retype stopped VCPU/EPT objects and map their intermediate tables.
Its caller must revoke partial objects before retrying. It does not bind a
TCB, map guest RAM or start execution. The terminal qualification now exercises
two reconstruction/revocation cycles; the
[stopped-object receipt](evidence/2026-09-18-spark/x86-stopped-object-rebuild.json)
records passing Intel qualification and the full Spark gate at `8714bd3`.
Those stopped checks alone did not establish guest recreation.
Root also grants the firmware VMM a capability to its own native TCB in a
separate retained slot. This grants no root or peer thread capability. The
VMM can attach a rebuilt EPT and VCPU to that thread while execution remains
stopped; the native thread is outside the guest object pool's revocation tree.
Both binding failures propagate without starting execution. The managed
integration above adds firmware initialization and second-boot qualification.

The memory reconstruction helper accepts only the configured RAM reservation
and a complete retained firmware image outside the guest aliases. It retypes
private RAM/ROM pools, restores firmware through a temporary writable native
mapping, removes that mapping, then publishes read-only ROM aliases and EPT
entries. GPA translation stays disabled until device initialization. The
qualification VMM embeds the checksummed firmware in native read-only data so
the source survives guest-ROM revocation. Failed restoration leaves the guest
stopped and requires pool revocation before retry. The
[memory restoration receipt](evidence/2026-09-18-spark/x86-memory-rebuild.json)
records passing host failure tests, full Spark gate and two Intel restoration
cycles at `4748a19`. That receipt covers stopped resources only; the managed
recreation qualification above separately establishes the second guest boot.

Serial queue reconstruction uses capability IPC with a monotonically increasing
generation. After terminal detach and VMM pool revocation, `serial_virt` receives
the VMM's private untyped, retypes one large queue frame, maps it into its own
VSpace and returns a frame capability to the VMM. Root supplies only the service's
own CNode/VSpace management caps at boot. The commit step requires a closed,
idle frontend gate and a fresh empty guest queue, clears old frontend input and
output, then reopens admission. Foreign, replayed, skipped and wrapped generations
are rejected. The
[serial replacement receipt](evidence/2026-09-18-spark/serial-queue-rebuild.json)
records host service tests, full Spark gate, and two real Intel capability-transfer,
service-consumption and revocation cycles at `2a0948f`. That receipt covers
serial queues only; the managed integration above adds block/network queues
and a second guest boot.

The userspace qualification adds `x86_lifecycle_probe`, an ordinary client
with its VMM service endpoint and a send-only failure-report cap. Root rejects
that cap's nonzero badge on the success path. It receives no device, IRQ, guest memory
or execution caps. The VMM receives its rendezvous endpoint at slot 473.
The client suspends/resumes during early boot, requires Linux to reach the
ring-3 checkpoint, then destroys and verifies terminal-state rejection.
Only after its completion acknowledgement does the VMM check stale caps and
zeroed pool reuse. Two Intel runs without tracing and the full Spark gate
passed at `b6207de`; [the receipt](evidence/2026-09-18-spark/x86-lifecycle-control.json)
records the scope. Qualification also routes native VMM faults to root's
active evidence receiver so a fault cannot silently stall the test.

The native lifecycle path uses general registers only. Intel SDK 2.3
qualification exposed a native exception 7 on compiler-generated SSE while
packing the reply after VCPU revocation. Diagnostic IPC could hide the fault
by changing scheduling. The general-register build passes without that IPC;
it adds no hardware authority or kernel change and does not claim to repair
kernel FPU state. Optional phase traces and private-memory debugger witnesses
are disabled in the acceptance runs.

The x86 firmware composition now allocates its VCPU and five EPT paging
objects from a dedicated 64 KiB non-device child untyped. The additional
directory covers guest RAM from 1 to 2 GiB; the separate high directory covers
firmware ROM. A 2 GiB reservation uses the existing maximum 1024 private RAM
pools. Its native RAM aliases span `0x80000000..0x100000000`, with ROM mapped
at `0x100000000` in non-default RAM configurations. Address arithmetic uses
64-bit constants so the end of that RAM window cannot wrap to zero. The
`debian-amd64-2g` profile selects this bound; the Intel QEMU test board reserves
4 GiB for the guest and native PDs. At `db6d53e`, the full Spark gate and Intel
2 GiB Linux fixture passed, including canonical block/network I/O, lifecycle,
terminal teardown and zeroed pool reuse. The
[capacity receipt](evidence/2026-09-18-spark/x86-two-gib.json) retains the
earlier PCI grant failure and correction: root now keeps every BootInfo device
descriptor and advances sparse ranges with aligned child device untypeds.
Skipped ranges remain unmapped, with capabilities retained only by root.
At `a882bc4`, the [managed capacity receipt](evidence/2026-09-18-spark/x86-two-gib-managed.json)
records two Debian login/SSH/input/destroy cycles with distinct handles in one
agentOS boot. The recreated guest reported 2017468 KiB total memory and one
online CPU over pinned SSH. This does not establish multi-vCPU support or
dynamic resource allocation. Root moves the
sole pool capability to the owning VMM after boot configuration, in the
architecture-exclusive slot defined by `contracts/x86_guest_object_caps.h`.
The VMM's own TCB is outside this pool: x86 VMEnter executes the VCPU bound
to that thread, unlike ARM's separate guest TCB. Revocation must occur
outside VMEnter after guest I/O is quiescent. Guest RAM, ROM, their VMM
aliases and the ASID namespace remain separate resources. This establishes
allocation authority only; the terminal teardown proof is described below.
At that revision, lifecycle control and reconstruction remained pending. Host tests check the allocation
source, destination slots and every retype failure. Intel Debian VMX/SSH and
the full Spark gate passed at `115e1ba`; [the receipt](evidence/2026-09-18-spark/x86-private-objects.json)
records allocation/boot/I/O qualification, not runtime revocation.

The x86 firmware RAM and ROM frames now each descend from their own private
2 MiB child untyped. Root moves each sole pool cap after installing its EPT
mapping and VMM alias. ROM remains read-only in both address spaces. The
firmware VMM uses a 12-bit CNode and receives its own CNode, VSpace and EPT
root caps; none conveys a peer's memory or a host device. RAM pool slots reuse
the common guest RAM layout; the two ROM pools occupy separate slots 496/497.
`contracts/x86_guest_memory_caps.h` defines this boundary. Host tests cover
all supported reservation sizes, overflow/out-of-range indices, disjoint pool
slots and frame retype failure propagation. Intel Debian VMX/SSH and the full
Spark gate passed at `c36b4a8`; [the receipt](evidence/2026-09-18-spark/x86-private-memory.json)
records the allocation change's boot/I/O scope. The terminal proof below
separately covers device quiescence and runtime revocation.

The x86 firmware composition now also delegates private network, block and
serial queue pools. Its teardown adapter uses the shared device drain/detach
sequence, then revokes queue pools, the VCPU/EPT pool, RAM and ROM. GPA
translation is disabled before memory revocation. Every failed stage retains
terminal state and can be retried without resuming execution or accessing
retired device mappings. Host tests protect retired memory and exercise all
revocation failures and retry paths. `make gate-x86_64-teardown` extends the
minimal Linux userspace fixture: after its ring-3 checkpoint, it never enters
VMX again, tears down, rejects stale VCPU/EPT caps, and retypes every queue,
RAM and ROM pool twice while checking the entire fresh frame is zero. The
fixture reports a distinct success status and the harness requires the new
teardown marker. That Intel target and the full Spark gate passed at `9b73e34`;
[the receipt](evidence/2026-09-18-spark/x86-terminal-teardown.json) records all
133 frame pools and the stopped-scratch-frame scope. That earlier probe did
not implement lifecycle IPC, suspend/resume or recreation; those paths are
qualified separately above.

VMX qualification reports now use a separate endpoint, with a send-only
capability in VMM slot 472. Root no longer receives on the VMM service
endpoint, which must remain available for lifecycle requests. Terminal VMM
parking also uses the service endpoint rather than attempting to receive
through the send-only reporting cap. The userspace teardown probe sends a
nonblocking failure report on the service endpoint before its real terminal
report; the old shared receive path would consume that failure. Basic Intel
VMX, Intel teardown and the full Spark gate passed at `94f47a3`;
[the receipt](evidence/2026-09-18-spark/x86-report-endpoint.json) records routing
qualification. The lifecycle handlers and external CC control described above
extend that work.

Each AArch64 guest's TCB, VCPU, IPC frame and MCS scheduling context now come
from a dedicated 64 KiB non-device child untyped. After boot configuration,
root moves the pool's sole capability to that guest's VMM, alongside the
existing execution-capability slots. Revoking this pool can remove the guest
objects and root's original descendant caps without revoking the VMM's own
thread or any peer guest. Guest RAM uses separate per-frame pools below.
The execution-pool contract is `contracts/guest_execution_caps.h`; production
teardown now drains device references before revoking this pool and guest RAM.
Terminal execution/RAM revocation passed the console-proof target test at
`7f1e1d8`; [the receipt](evidence/2026-09-17-spark/guest-teardown.json)
records the exact scope and full gate. Recreation remains pending. Guest paging
and service queue grants are separate resources, not part of this pool.

ARM guest VSpaces and their intermediate page tables now come from a separate
1 MiB child untyped. Root tracks that allocation source for all later guest
mappings and refuses to fall back to its general pool if it is exhausted.
After the final guest IPC mapping, root moves the sole paging-pool cap to the
VMM. Each VMM also receives its own newly created ASID pool, never the global
ASID controller or another VMM's namespace. Teardown revokes the paging pool
after execution and RAM; the empty ASID namespace remains management authority
for future VSpaces. The contract is `contracts/guest_paging_caps.h`.
Private paging revocation and the full OS gate passed at `d00759c`;
[the receipt](evidence/2026-09-17-spark/guest-paging-teardown.json)
records the console-proof target and retained management resources.
Reconstruction remains pending.

The VMM paging helper can now retype a guest VSpace from the empty private
paging pool and assign it through the retained per-guest ASID namespace.
Guest frame mapping creates missing intermediate tables in bounded slots
3600 through 3853, with at most three table allocations per mapping and no
fallback to root or another guest's pool. The 254-table limit reserves space
for an 8 KiB VSpace on ARM configurations that require it. Paging revocation
resets the allocation cursor; a partial rebuild must be revoked before retry.
RAM rebuilding uses this mapper. Host tests cover ASID assignment, every
failure stage, retry after release, lookup-depth bounds and table exhaustion.
`make test-guest-paging-recycle` extends the queue-recycle target with two
fresh-VSpace cycles, large/small frame mapping, whole-large-page zero checks
and stale VSpace/table cap rejection after revocation. That target and the full
gate passed on Spark at `dc109dc`; [the receipt](evidence/2026-09-18-spark/guest-paging-rebuild.json)
records the two-cycle component proof. This helper does not rebuild execution objects, service mappings
or the guest image, and the production reset callback remains absent.

The execution reconstruction helper retypes a stopped TCB, VCPU, scheduling
context and IPC frame from the owning VMM's empty execution pool. It maps the
IPC frame in the fresh guest VSpace, configures the TCB and binds its VCPU,
then publishes replacement TCB/SC/VSpace caps in the private manager exchange.
The existing fault endpoint is retained. It grants no scheduling authority and
never makes a guest runnable; manager scheduling remains a separate step.
Failed reconstruction requires execution and paging revocation before retry.
Host tests cover every operation failure and recovery. The
`test-guest-execution-recycle` target extends paging recycling with two sets of
fresh objects, stopped register read/write checks and stale-cap rejection.
The target and full gate passed on Spark at `b5c14e5`;
[the receipt](evidence/2026-09-18-spark/guest-execution-rebuild.json) records
the stopped-object scope. Service reattachment, image restoration and the
production reset callback remain outstanding.

ARM `vm_manager` now configures guest scheduling between the VMM's CREATE
reply and its BOOT call. Root gives each VMM a private capability exchange
CNode containing only its guest TCB, scheduling context, VMM fault endpoint
and guest VSpace;
the manager receives both exchanges and each guest's root-selected CPU
SchedControl cap. An inert authority TCB bounds manager priority assignment
to 150. VMMs receive neither SchedControl nor that authority TCB. The manager
copies objects into private scratch slots, applies the fixed 25 ms / 100 ms
budget and priority, then deletes every temporary copy, failing closed on
lookup, configuration or cleanup errors. Root's initial configuration remains
in place. Reconstruction must publish fresh objects before replying to CREATE;
calling back into the synchronously waiting manager would deadlock. The
contract is `contracts/guest_scheduling_caps.h`. Primary managed-boot scheduling
and the full regression gate passed at `9303460`;
[the receipt](evidence/2026-09-18-spark/guest-scheduling-broker.json) records the
existing-object scope. Secondary CPU placement and reconstructed objects remain
unqualified; the VMM reset callback is still absent.

The [QEMU execute-import refill experiment](qualification/volume.md#receiver-refill-experiment)
selects a 1024-byte MCS scheduling context for the guest vCPU in
the existing 64 KiB guest execution pool. Root and the reconstruction
path allocate the same size. Root and the manager request 56 extra
refills using the pinned AArch64 libsel4 layout. The guest share,
priority, CPU selection, authority, pool size and revocation boundary
are unchanged. The receiver requires a primary QEMU virt guest with
default placement. Reconstruction for this variant has host component
coverage only. The experiment adds no kernel proof or timing guarantee.

`make test-guest-scheduling` uses `GUEST_MANAGED_BOOT=1` to defer the single
guest, leaving no automatic handle-zero guest. It requires explicit manager
CREATE/BOOT, bidirectional console proof, destruction and stale-handle
rejection. Ordinary single-guest boot/teardown tests bypass manager CREATE
and cannot qualify this scheduling bridge on their own.

The [seven-guest40 experiment](qualification/dec24/live-repair/README.md#redistributing-the-primary-reservation)
changes the primary guest and monitor split only for the QEMU ARM
execute-import build. The primary guest gets 40 ms per 100 ms and
its monitor gets 1 ms per 10 ms. The scheduler contract keeps the
secondary guest at 25 ms per 100 ms. The initial root task and the
manager share the client selection rule. No new capabilities are
granted. A smaller monitor reservation can delay device emulation.
The sum of the nominal shares does not guarantee admission safety
or bound interference from other scheduling contexts. This profile
requires explicit selection and has no physical qualification.

The [CM5 worker experiment](qualification/dec26/cm5-schedule/README.md)
uses a single QEMU Arm guest per board. With `CM5_WORKER_SPLIT=1`
the guest receives 35 ms and the primary VMM receives 15 ms per
100 ms period. The pair retains its nominal half-core reservation.
Object sizes, priorities, service reservations and cap distribution
stay unchanged. Root uses the existing serial diagnostic path for two
configuration records. The manager shares the guest budget definition,
but only host tests cover its configuration path in this variant.
Less monitor time can delay boot, device service and shutdown.
These tests establish no worst-case latency or hardware guarantee.

The [seven-net20-guest56-blk2 receiver experiment](qualification/dec28/receiver-block2/README.md)
reserves 2 ms per 100 ms each for virtio_blk, blk_virt and block_pd,
and 2 ms per 100 ms for the secondary guest. Together these retain
the 8% nominal share of the corresponding guest56 reservations.
Root selects the three service budgets. Both guest schedulers use
the revised secondary budget. The primary guest and monitor budgets,
priorities and capability distribution stay unchanged. Only select
this QEMU profile when the second slot is idle. No runtime admission
check enforces this. A second guest could face substantial starvation
and the new block service budgets may delay unrelated services.
Serial readback assumes a trusted test controller and build host.

The [guest scheduling checks](qualification/dec28/media-refresh/) reject
mixed CM5 worker, export and receiver settings at compile time in the
shared contract. Export can use group 4 for block services in root.
The VM manager does not receive this root-only selector. These guards
do not provide runtime admission control or a guarantee of CPU service.

The [live-100-share45 source experiment](qualification/dec28/source-share45/README.md)
requires an explicit single-active-guest QEMU export configuration.
It assigns 45 ms and 5 ms per 100 ms to the primary and secondary
guest respectively. The source monitor reservations, three block
service budgets and capability distribution stay unchanged. Like
live-100-refill it uses 56 extra guest refills. Root and the VM
manager share the client budget rule. The controller checks both
objects, both executables and root serial output. These checks trust
the build host and do not measure guest service under contention.
The operator must exclude workloads needing the former secondary
share. The experiment cannot reclaim CPU from a running tenant.

The [seven-net20-guest56 experiment](qualification/dec27/receiver-share56/README.md)
is for a QEMU receiver with one active guest. Root and vm_manager
reserve 5.6 ms per 10 ms for the primary guest and 5 ms per 100 ms
for the secondary. Select this split explicitly at build time only
when no second workload needs the former 25% share. No runtime
admission check enforces that prerequisite. The two network services
and both guest reservations still sum to 67% of one core. This
arithmetic excludes the monitors and other services. No capability
distribution changes. A second guest could suffer severe delays.
Serial and compiled schedule checks assume a trusted test host.

The [seven-net20-guest36 profile](qualification/dec24/guest-period/README.md)
reserves 3.6 ms per 10 ms for primary guest execution. Each of net_pd
and net_virt gets 0.6 ms per 20 ms. Their combined share with the
primary guest stays at 42%. The primary monitor remains at 1 ms per
10 ms and the secondary guest retains 25 ms per 100 ms. The root task
and vm_manager select budget and period by client. Capabilities are
unchanged. Admit this contract explicitly before launch. A receiver
with this profile cannot promise a previously contracted 40% guest
share. Shorter periods may increase refill overhead.

The [source block period trial](qualification/dec27/source-block50/)
keeps the Arm QEMU v7 source's block_pd, virtio_blk and blk_virt at
1% each. The optional live-50 setting replenishes each for 500 µs
every 50 ms. The live-100 control uses 1 ms every 100 ms. Both use
the same queue ownership, device capabilities and fencing protocol.
Shorter replenishment intervals may reduce time spent waiting for a
refill but increase scheduling overhead. Root serial and replay check
configured reservations. Neither proves a latency bound.

The [source refill trial](qualification/dec27/source-refills/) uses
the AArch64 QEMU v7 exporter with 56 extra guest scheduling context
refills. It expands the guest context from 128 to 1024 bytes. Both
guest slots retain the same 25 ms per 100 ms budget and priority 150.
Root and vm_manager use the shared scheduling contract. The change
grants no new scheduling capability. It is confined to the explicit
test build. The host checks object and ELF constants and the root
serial marker, trusting the compiler, launcher and evidence directory.
These checks cannot establish run-time service or a callback deadline.

The [source split trial](qualification/dec27/live-source35/) keeps
that context size, priority and 100 ms period but allocates 35 ms
to the primary guest and 15 ms to its monitor. Only the QEMU v7
export experiment selects it. The primary pair still totals 50 ms.
The secondary guest and the block services keep their existing
reservations. A monitor with less CPU time may take longer to serve
faults or I/O. The scheduler authorities remain root and vm_manager.
The host checks both compiled guest contracts and the monitor and
guest serial markers. These are trusted lab observations.

The [source cadence trial](qualification/dec27/source-cadence/) changes
only the primary export guest from 25 ms every 100 ms to 12.5 ms every
50 ms in the QEMU v7 refill profile. The shorter period may increase
replenishment overhead. The monitor still receives 25 ms every 100 ms.
Root and vm_manager retain the same powers. Replay checks both sets of
compiled guest reservations and the root serial marker. Those records
describe configuration and cannot establish delivered CPU time.

The [source TCG experiment](qualification/dec27/source-tcg/) selects
single-thread translation only for the source board in a pinned live
transfer. The lab checks the recorded QEMU command, source mode,
placement, held write and remote grant. The host and its capture
remain trusted. This change gives no new guest or service authority
and establishes no physical timing guarantee.

The [receiver network trial](qualification/dec27/receiver-net10/)
configures net_pd and net_virt for 300 µs per 10 ms each instead of
600 µs per 20 ms on the v7 QEMU guest36 profile. Both retain 3%
of one CPU. Smaller budgets can interrupt a burst earlier. The host
checks the two distinct service bindings in the root serial log and
the unchanged compiled guest reservations. This assumes trusted log
capture and gives neither service new device or memory authority.

The optional seven-io10 receiver keeps the seven-guest40 split and
changes the MCS periods for net_pd, net_virt, serial_pd, serial_virt,
virtio_blk, blk_virt and block_pd. Each receives 100 µs per 10 ms.
The service budgets still total seven percent of one CPU. Shorter
refills can increase scheduler overhead and reduce the amount of
work completed per activation. The root task reports each binding
after successful setup. This grants no additional device access.

In the seven-ring QEMU receiver, VMM printf diagnostics switch to
the primary monitor's existing private log ring after activation.
The notification cap is send-only. No new shared frame or grant is
created. The collector already has authority over diagnostic output.
The ring may drop writes if the collector stalls. Treat observed loss
or missing activation and network lines as a failed diagnostic trial.
The guest console, state transitions and admission checks keep their
original channels. Serial evidence assumes a trusted test image and
collector, and cannot exclude loss of the last buffered line.

The [standby read experiment](qualification/dec27/live-standby-read/)
uses the primary QEMU guest36 VMM's existing block client to read
block zero before IMPORT_READY. This assumes the trusted controller
has attached a new private blank volume. A failed read or nonzero
byte prevents readiness. No capability is added. This checks one
block only. Both instance checks still read the staged volume and
the write fence remains under independent service control.

The [staged volume check](qualification/dec27/import-volume/) uses
words 505–507 of the existing private receiver page for the duration
and 16-byte lab ID of a successful, well-formed instance read. The
controller poisons the slot before each submission. The receiver
clears it before validation and publishes it with the existing status.
Only the trusted test controller inspects it while the board is stopped.
The ID is diagnostic data. It confers no authority and cannot replace
disk digest checks, admission or fencing. These words are outside the
serialized checkpoint and do not extend the guest interface.

The [guest36 resume experiment](qualification/dec26/resume-ring/)
can switch the primary VMM to that ring as soon as it observes
IMPORT_EXECUTE. The lifecycle timer snapshot then uses the existing
ring before SC binding and TCB resume. This puts the snapshot under
the same loss policy and collector trust as later diagnostics. The
test requires the attributed record before dispatch and rejects
reported loss. Ring delivery grants no execution authority and cannot
confirm guest activation on its own.

For the ARM GICv2 virtual CPU interface, root now moves each guest's initial
mapped frame capability to `vm_manager`. The manager is the sole runtime
mapping owner for this interface; VMMs receive no device-frame capability.
After a successful stopped-READY CREATE, it copies that guest's VSpace from
the private exchange, unmaps only that guest's retained frame cap and maps it
at fixed guest IPA `0x08010000`, then deletes its temporary VSpace copy.
Any lookup, unmap, map or cleanup error prevents BOOT. The other guest's
mapping is never unmapped or revoked. This grants no physical GIC distributor
access or IRQ-handler authority. `contracts/guest_gic_caps.h` defines the
bounded slots and address. Future reconstruction must publish a fresh
ASID-assigned VSpace with intermediate tables before CREATE returns; this
change does not implement reconstruction. Host tests cover both identities,
an initially present or absent mapping, peer preservation and each operation's
failure. The full gate and explicit manager CREATE/BOOT target passed on Spark
at `9e9862e`; [the receipt](evidence/2026-09-18-spark/guest-gic-broker.json)
records primary existing-VSpace remapping, console I/O and teardown. Freshly
reconstructed VSpaces and secondary guest mapping remain unqualified.

ARM guest network, block, serial and optional input queue frames now each
come from a private 2 MiB untyped pool. Root moves its sole pool capability
to the owning VMM. Once every service acknowledges detach, teardown revokes
these pools before execution/RAM/paging revocation, removing all descendant
frame capabilities and mappings, including root's originals. Empty pools
remain bounded reconstruction authority; driver, native, operator and frontend
frames are excluded. Graphics queues/surfaces and notifications remain separate.
`make test-guest-queue-recycle` qualifies post-destruction retyping, complete
zero checks, overwriting and stale-capability rejection for these pools.
Target qualification of this change is pending; it does not implement guest
recreation or establish peer continuity.

AArch64 guest RAM is allocated from dedicated 2 MiB child untyped pools.
Root installs the initial guest/VMM mappings, then moves each pool's sole
capability to its owning VMM. That VMM also receives its own CNode and the
two VSpaces needed to rebuild these mappings; it receives no peer VMM's
pool, CNode or VSpace. Revocation removes the guest frame descendants,
including root's initial mapping capabilities. Root remains a boot-only
allocator and does not service later reclamation requests.

The release/rebuild helpers require stopped vCPUs and drained device
references. The ARM production teardown callback stops device admission,
drains accepted block and console work, releases graphics resources, then
revokes the execution pool, RAM pools and paging pool. Failure remains non-resumable and
retryable; completed stages are not re-entered after capability revocation.
The x86 teardown callback also retires its private VirtIO bus after complete
resource release. Retirement disables GPA translation and forgets device,
IOAPIC and RAM pointers without dereferencing them, so revoked mappings are
not accessed. Late MMIO and IRQ activity is rejected until a new bus is
initialized and devices are registered. Backend/device state and the new
IOAPIC must still be reset separately before a subsequent boot.
The network adapter has a separate adoption helper for a successful REBIND.
It resets private VirtIO registers, guest-ring pointers and activity counters,
binds the new shared queues without clearing pending packets, and uses the new
attachment's backend and MAC. Stale generations and live-device replacement
are rejected; failed registration retains backend ownership for detach before
revocation. Host sanitizer tests exercise fresh TX/RX generations, pending RX,
failed-registration cleanup and inaccessible retired mappings. This helper is
not yet wired into the firmware reset path or qualified by a second guest boot.
The [adoption receipt](evidence/2026-09-18-spark/network-device-adoption.json)
also records two native stopped adoption cycles at `f2980ad`: fresh buses over
restored RAM, MMIO identity/reset-state/MAC probes, detach, bus retirement and
stale queue-capability rejection. Native adoption does not yet exercise fresh
guest TX/RX descriptors; those remain host-tested.
Before capability revocation it also requires a network contract-v6 detach
acknowledgment. The single-threaded virtualizer drops that client's queue
pointers, including any hub-pump entry, before replying. Subsequent wakeups
cannot access the retired queues. Root-assigned badges authorize detach in
the same way as attach; no new capability is granted. A retired client cannot
reattach without a future generation/reset contract. Detach closes the raw
driver handle, including a handle opened before a link-down fallback, before
retiring the guest queue. A failed close retains ownership for retry. Driver
slot reuse resets RX indices; network detach alone does not prove guest recreation.
Network REBIND v1 is restricted to guest slots 0/1 and the next nonzero
generation after retirement. It uses the same private-untyped/frame-return
scheme as block and serial reconstruction. net_virt receives only its own
CNode/VSpace management authority; native-client and driver pages are not
replaced. Fresh queues are initialized before the same guest identity opens
a new raw driver session. Legacy ATTACH cannot revive a retired slot.
Failed reconstruction requires pool revocation before retry, with detach
first if the service already committed the generation.
Block contract v5 likewise retires service queue pointers only after both
request and response queues are valid and empty. The virtualizer serializes
detach with its synchronous driver transfers, so an acknowledgment cannot
race an outstanding driver copy. The VMM drains accepted requests before
asking for detach; BUSY or malformed replies keep teardown retryable and
prevent capability revocation. Detach does not issue a flush or establish
durability. Media ownership and the per-client RAM
fallback disk remain allocated; retired clients cannot silently reattach.
Block REBIND v2 requires a retired client and its next nonzero generation.
Root grants blk_virt only its own CNode/VSpace management capabilities. The
owning VMM transfers its private queue untyped; blk_virt allocates one 2 MiB
frame, initializes fresh queues, restores the same root-assigned media and
returns the frame capability and current backend kind in a 16-byte reply.
The VMM retains pool revocation authority. Its device-adoption helper binds
the ready storage metadata and existing queues without clearing them or issuing
ATTACH, resets private VirtIO registers and request bookkeeping, and preserves
cleanup ownership if registration fails. Host sanitizer tests cover replacement
descriptor reads, capacity/backend changes, queue preservation and inaccessible
retired mappings. The [block adoption receipt](evidence/2026-09-18-spark/block-device-adoption.json)
records two native stopped adoption cycles at `587793b`, including reset-state
and geometry MMIO probes, exact 4 KiB readback against a pre-teardown copy,
detach and capability revocation. Native reads use the VMM boot-read path;
fresh guest descriptors remain host-tested and a second guest boot is pending.
An unsuccessful allocation/map requires pool revocation before retry; a
committed rebind must be detached before revocation, including if the caller
fails to receive or map the returned frame. The old detach drain rule remains
mandatory. This does not reset firmware or admit a recreated guest by itself.
Serial contract v4 retains terminal VMM-role detach under the existing guest
badge authority. The service stops both transfer directions, clears its guest
channel pointers and marks the frontend detached before acknowledging. It
does not wait for unread terminal bytes, which may be abandoned at destruction.
The VMM console device can be recreated only after full device quiescence and
caller-managed backend detach and bus retirement. It clears private byte FIFOs,
VirtIO state and activity counters, rejects reset during a retained TX drain,
and leaves callbacks disabled if registration fails. The caller must separately
bind a fresh serial endpoint; this helper does not reopen the virtualizer.
The [console recreation receipt](evidence/2026-09-18-spark/console-device-recreation.json)
records host tests for fresh descriptor TX/RX and isolation of buffered bytes,
plus two native stopped MMIO reset/probe/retirement cycles at `0bb06f3` and the
full Spark gate. Native replacement descriptor I/O and second boot remain pending.
The VMM clears its local serial endpoint after acknowledgment; failed replies
keep teardown retryable before capability revocation. Peer and operator
channels retain their attachments. Serial queue pages are revoked only after
all services detach; reattachment requires an explicit generation/reset path.
Frontend admission now uses an atomic CLOSED/BUSY gate in each channel's
metadata. CC reads/writes and x86 UART steps hold BUSY while accessing queues.
Detach permanently sets CLOSED and returns BUSY until an admitted access
finishes; ending that access cannot clear CLOSED. Late accesses change no
queue cursor. The UART abandons pending local bytes after closure and does no
further UART I/O. Host tests exercise this interleaving and preserve peer and
operator progress. ARM teardown/full gate and Intel Debian VMX/SSH passed at
`6d9702f`; [the receipt](evidence/2026-09-18-spark/serial-frontend-retirement.json)
separates host interleaving coverage from target regression evidence.
This fence does not reopen channels or implement generation/reset semantics.
Input uses a one-shot detach handshake at the end of each existing VMM-owned
event page. The stopped VMM publishes a versioned request and signals the
service. Before acknowledging, `input_virt` removes that client from private
admission, clears held-key/release state and drops its page pointer. The
release-store acknowledgment is its final access to the retired page; later
frontend requests for that client are denied. This control path progresses
even when frontend response queues are full. Page ownership supplies authority
without a new endpoint or peer-page grant. The VMM waits for acknowledgment
before capability revocation, which then removes the input page. Event
wire layouts stay unchanged, and recreation still needs a generation/reset
contract rather than reusing a retired acknowledgment.
Framebuffer queues now carry an independent one-shot detach handshake.
After GPU quiescence, the VMM requests terminal retirement and waits for an
acknowledgment. The single-threaded framebuffer service clears the client's
selection and every queue/surface pointer before its final release-store to
the queue page. Detach takes priority over full or malformed request/response
rings. Observer capture and display forwarding cannot retain a source pointer
across that service iteration; completed observer snapshots remain independent
copies. ARM guest graphics queue and surface-arena frames now use thirteen
private 2 MiB pools per guest, delegated to the owning VMM. After all service
detach acknowledgments, teardown revokes these pools and their descendant
mappings before execution/RAM/paging reclamation. The observer snapshot and
physical display buffers remain separate, service-owned allocations. Empty
pools remain bounded reconstruction authority. The graphics teardown target
now requires pool retyping, complete zero checks, overwrite and stale-cap
rejection after destruction. Target qualification of this change is pending.
Queued guest faults are not serviced during teardown. Initialization rejects
lifecycle re-entry while media staging still holds guest RAM pointers.
Service grants remain owned by the VMM; recreation is not yet implemented.
`make test-guest-teardown` exercises terminal destruction
through CC after a live guest console proof, but does not prove recreation or
complete service-grant reclamation.
The provisioned Debian graphics/input guest also passed execution/RAM teardown
at `7e8ebaa`, after authenticated SSH and exact display/input checks;
[that receipt](evidence/2026-09-17-spark/seeded-graphics-teardown.json)
predates private paging revocation and does not qualify recreation.
`make test-guest-ram-recycle` exercises two preboot overwrite/revoke/retype
cycles, complete zero verification, stale capability rejection and guest
block I/O. This test is not a claim of live destroy/recreate, execution-object
reclamation, or peer continuity. The recycle test and full OS gate passed
on Spark at `3581a277c598d49dce922ebd08ea29bc59722ae5`; the
[qualification receipt](evidence/2026-09-16-spark/guest-ram-recycle.json)
records the source, image and log hashes.

| Level | What runs | Notes |
|-------|-----------|--------|
| EL2 / seL4 | seL4 microkernel only | [Pinned SDK with x86 CR2 delta](sdk-provenance.md). Caps, IPC, scheduling, VMX/VHE. |
| EL0 (agentOS PDs) | Everything we write | User mode. No PD is "ring 1–5". |
| EL1 (guest kernel) | Linux, FreeBSD | Hostile. Speak virtio. Never see host MMIO. |
| EL0 (guest user) | Guest userspace | Guest VSpace, not the VMM's. |

Intel "rings" are not ARM exception levels. Do not document agentOS that way.

## TCB today — what the boot manifest actually gives device or guest caps

These PDs hold device frames, IRQs, or guest-execution caps in the image that
`make gate` boots. Names are the `agentos.toml` PD names.

```
seL4
  └── root task            untyped, CSpace, VSpace, spawn PDs, hand out caps,
      (~6 kLOC)            then parks in seL4_Wait; no post-spawn policy
        ├── serial_pd      owns the PL011 UART frame + IRQ
        ├── cc_pd          owns QEMU virtio-serial (bus.2, IRQ 50): the console the
        │                  test harness and agentctl drive; guest console TX/RX
        │                  relays through it; prints `agentOS boot complete`
        │                  as the lowest-priority PD in the image
        ├── net_pd         owns QEMU virtio-net (bus.16, IPA 0x0A002000); its
        │                  only client is net_virt
        ├── net_virt       network virtualizer: no device frame, no IRQ; the
        │                  only net mux (sDDF queues in the shared net frame
        │                  + bound notifications, RAW contract into net_pd)
        ├── virtio_blk     owns QEMU virtio-blk (bus.8, IPA 0x0A001000) and
        │   / block_pd     the bounded DMA window; its only client is blk_virt
        ├── blk_virt       block virtualizer: no device frame, no IRQ; the
        │                  only blk mux (sDDF queues in the shared block
        │                  region + persistent notifications, chunked DMA-window
        │                  Calls into virtio_blk)
        ├── vm_manager     guest lifecycle and per-guest GIC virtual-interface mapping
        ├── serial_virt    serial queue mux, no device frame or hardware IRQ;
        │                  isolated VMM pages and separate CC frontend page
        └── guest_vmm_*    vCPU, vGIC, emulated virtio-mmio net/blk/console,
              │            GPA-translated payload copies
              ├── Linux guest    in-tree virtio drivers
              └── FreeBSD guest  in-tree virtio drivers
```

**How I/O flows today.**

*Network* (invariant 2 held). `net_virt` (`platform/net-virt/net_virt.c`) is
a PD of its own, spawned at priority 205 with no device frame and no IRQ. The
emulated virtio-net inside each `guest_vmm` (`platform/net-virt/vmm_virtio_net.c`,
libvmm `src/virtio/net.c`) produces and consumes sDDF-shaped queues in the
8 MB network region (`AGENTOS_NET_SHARED_VA`). Each VMM maps only its own
2 MB client page. A third page is reserved for the native client; `net_pd`
maps only the fourth, driver-transfer page, and `net_virt` maps all four. Queue
allocation and mapping use the common root path on ARM and x86, with a
compile-time check that queue pages match the architecture's large-page size.
Root allocates the region only when `net_virt` is present. Allocation failure
stops startup; mapping failure prevents the affected PD from starting. Device
registers and driver DMA remain separate grants. Attachment
is one `NET_VIRT_OP_ATTACH` Call per client; after that the VMM only
signals `net_virt`'s bound notification when `tx_active` is non-empty (and
`net_virt` asked for kicks through the sDDF `consumer_signalled` flag), and
`net_virt` signals the owning VMM's bound notification when it fills
`rx_active` or returns requested `tx_free` buffers. On TX exhaustion the
VMM leaves the guest chain outstanding, requests a free-buffer wake and
rechecks the queue. A wake can service both directions. The local network
export check rejects pending TX and quiescence cancels the retry before
guest RAM retirement. Root grants send-only notification capabilities in both
directions; pending wakeups survive until received. Guest wake badges may
combine with the native-client badge and are handled before IPC tags.
`net_virt` alone speaks `net_pd`'s RAW contract (`RAW_SEND` / `RAW_RECV`
over a per-client slot in the same frame). Root gives `net_pd` a
write-only cap to the bound notification of `net_virt` in slot 22
with badge 0x20000000. The driver has no initial mux endpoint, no VMM
endpoint and no read right to the notification. The mux drains queued
frames on a wake. Signals can coalesce, so packet ownership stays in
the queues. The single mux must finish copying the borrowed RAW_RECV
range before its next receive or close on that handle. The range
lifetime relies on both trusted PDs obeying this protocol. Neither
the shared frame nor the access rights change during this interval.
A compromised driver can generate excess wakeups or drop
frames. No VMM holds a `net_pd` endpoint. When
`net_pd` reports no host NIC, `net_virt` wires the clients into the
sDDF-shaped hub/loopback pump instead. Contract:
`include/contracts/net_virt_contract.h`. Lint: `tests/platform/lint_source_invariants.c`
(`inv2:` network checks).

The VMM network adapter accepts an explicit emulated MMIO base, interrupt and
mapped queue-region base. The ARM entrypoint keeps its existing defaults.
Initialization refuses invalid alignment or a second binding before touching
queues, and a failed virtualizer attachment does not register a guest device.
The x86 host test exercises exact packet TX/RX through the real libvmm network
backend, the canonical loopback pump and IOAPIC assertion/acknowledgment.
Both architecture SDK builds compile the adapter; these checks do not prove an
Intel host NIC, root network grants or a Linux x86 network interface.

The NIC driver uses the shared host virtio transport for feature negotiation,
status, configuration and independent RX/TX queue handles. Root DMA metadata
version 1 selects ARM MMIO; version 2 supplies bounded modern PCI spans.
MMIO interrupt status and acknowledgment also go through that transport.
PCI bindings have no ISR mapping: the driver polls RX and nonblocking IPC,
with root limiting it to 100 us of CPU per 1 ms period. This preserves its
10% CPU ceiling while reducing the per-request delay after a polling yield;
the CC, serial and VMM scheduling periods remain unchanged. The driver
requires offered MAC and VERSION_1 features and waits for reset completion
before configuring queues. The Intel composition includes `net_pd` and
`net_virt`; the VMM attaches through the same contract and refuses to continue
unless the virtualizer reports an initialized host NIC. A loopback attachment
does not meet that condition. Pending network wakes share the VMM notification
path with block and serial. This attachment proves driver initialization, not
guest packet I/O or a Linux network interface.

The shorter NIC period passed functional SSH, CPU-affined x87/SSE workloads,
and teardown/recreation across two native Debian two-vCPU generations. Exact
source patches and artifact hashes are retained in the
[NIC scheduling receipt](evidence/2026-09-26-release/nic-scheduling.json).

The generated guest DSDT advertises console, block and network as separate
LNRO0005 devices with integer UIDs 0/1/2, MMIO pages at 0xf0000000/1000/2000
and GSIs 16/17/18. Hardware attachments advertise the MAC returned by
`net_virt`, matching the NIC driver's client address; loopback retains the
platform default MAC. The Intel userspace qualification opens Linux `eth0`,
checks its MAC, raises the interface and performs a packet-socket ARP exchange
with the local QEMU gateway. It checks all 42 protocol bytes in the reply and
bounds the wait to 20 seconds. VMM completion additionally requires host
attachment, guest DRIVER_OK and observed TX consumption and RX activity.
This qualifies Ethernet packet I/O, not IP configuration, DHCP, SSH, Internet
connectivity or receive-latency guarantees.

The Intel firmware qualification machine assigns modern virtio block to PCI
00:05.0 and network to 00:06.0. Root discovers both through the same bounded
configuration-port path: validate the device identity, disable decoding and
bus mastering while sizing BARs, verify restoration, then delete the temporary
port capability. Root allocates pages in ascending physical order across both
devices and rejects any page shared between device classes. Only `net_pd`
receives uncached NIC registers and the private DMA frame; PCI bus mastering
is enabled after both mappings succeed. The virtualizer and VMM receive only
their existing queue grants. Allocation or mapping failures prevent startup.
The qualification NIC
uses a restricted user network with no forwarded host ports.

`net_virt` emits complete bounded diagnostic messages through the common log
ring and send-only drain notification. It holds no serial service endpoint,
serial transfer page or log-drain Call endpoint. Nameserver, NIC-driver and
VMM notification capabilities remain separate from logging. Release builds
without log provisioning retain the common silent debug fallback.

VNET v2 routing lives inside `net_virt`: VRFs, subnets, router interfaces,
ports, source prefixes, neighbors and IPv4 routes form an atomically replaced
graph. Routes reference router interfaces independently of guest NICs. The
C host controller durably stores and reconciles intent through the operator
CC envelope and a dedicated root-minted management badge. Guest queue badges
grant no management authority. Managed boot quarantines guest queues until
policy replay; managed ports bypass both the host-NIC and fallback-hub paths.
Queue retirement clears VNET's frame references and volatile forwarding
caches while preserving topology. This adds no PD, device or IRQ owner.
See [`VNET.md`](VNET.md) for contracts and limits. `make test-vnet-control`
checks CC/seL4 management; `make test-vnet-two-guest` checks real Linux VMs,
route CRUD independent of NICs, isolation, carrier and durable replay.

Network descriptors remain untrusted even within an isolated client page.
The virtualizer validates fixed-buffer alignment, offset and packet length
before constructing payload pointers in both hardware and fallback paths.
Invalid descriptors are consumed without recycling; recovery requires valid
remaining buffers or a separately coordinated client reset. Ring operations
snapshot indices, reject occupancy above the private capacity, and each pump
pass processes at most that capacity. Host tests cover wrapping offsets,
misalignment, oversized packets, corrupt occupancy and valid traffic after a
malformed descriptor; they do not constitute an on-target malicious-client proof.

*Block* (invariant 2 held). `blk_virt` (`platform/blk-virt/blk_virt.c`) is a
PD of its own, spawned at priority 210 with no device frame and no IRQ. The
emulated virtio-blk inside each `guest_vmm` (`platform/blk-virt/vmm_virtio_blk.c`,
libvmm `src/virtio/block.c`) produces and consumes sDDF-shaped request and
response queues in the 6 MB block region (`AOS_BLK_SHMEM_VA`). The root task
maps the whole region into `blk_virt`, but only one separate 2 MB client page
into each VMM. The first page holds the virtualizer's private RAM disk;
neither VMM maps it or the other client's page. The common root path allocates
these pages only when `blk_virt` is present and checks the architecture's
large-page size against the layout. Allocation failure aborts startup;
mapping failure prevents the affected PD from starting. Device and DMA grants
remain separate. Control is one `BLK_VIRT_OP_ATTACH` Call per
client, during which `blk_virt` probes the media and fills the client's sDDF
`storage_info`; after that the VMM signals the virtualizer's bound notification
when its request queue is non-empty (and `blk_virt` asked for kicks through
the `req_consumer_signalled` word), and `blk_virt` signals the owning VMM's
bound notification when it queued responses. Both directions use send-only
capabilities and retain pending wakeups until received. Preboot media staging
therefore does not depend on a later guest exit to retry a dropped event.
Receivers classify notification badges before interpreting IPC message tags.
The VMM block backend has a one-way, nonblocking drain mode for lifecycle
cleanup. It stops admitting new guest descriptor chains while finishing
accepted chunks and read-modify-write requests against still-mapped guest
RAM. Failed predecessors also release waiting requests; a waiter starts only
when no active writer overlaps its transfer window. Drain completion requires
empty request/response queues and no allocated request bookkeeping. Completion
interrupts are suppressed during drain, and the VMM disables its response
callbacks when the drain succeeds. This API is not yet connected to live RAM
reclamation. Host tests execute the production backend; the dedicated
`make test-guest-block-drain` target stops admission with a real pending guest
block response and requires the drain and guest block completion markers.
`blk_virt` alone holds
the `virtio_blk` endpoint and alone (besides the driver) maps the driver's
bounded DMA window, through which it chunks each request by Call; the VMM
maps no DMA window and holds no `virtio_blk` endpoint, so two guests cannot
race in that window. A profile that stages its initrd from media
(`INITRD_FROM_MEDIA`) has the VMM act as its own queue client before the
guest runs. When `virtio_blk` reports no media, `blk_virt` serves a
per-client RAM disk instead. Contract: `include/contracts/blk_virt_contract.h`.
Lint: `tests/platform/lint_source_invariants.c` (`inv2:` block checks).

`blk_virt` emits bounded diagnostic messages through the common log ring and
send-only drain notification. It has no UART endpoint, serial diagnostic
transfer page or log-drain Call endpoint. Nameserver registration and block
driver Calls remain separate from logging. Builds without provisioned log
rings retain the common debug fallback, which is silent in release builds;
linking the x86 virtualizer alone does not prove Intel block I/O.

The host block driver's register access goes through `virtio_host_transport`.
Its live ARM binding uses virtio-MMIO v2. The modern PCI binding accepts only
already mapped common, device-config and notification spans; PCI discovery,
resource grants and bus-master enablement remain a separate boot integration
step. It uses the specified byte/halfword/dword register widths, validates
queue capacity and notification offsets before enabling the queue, and reads
64-bit capacity with a bounded configuration-generation retry. The driver
still owns all DMA and uses the same request chain for either transport.
The boot-read API refuses RAM fallback, insufficient output space and reads
after guest DRIVER_OK. It submits through the existing sDDF queue and copies
data only after a matching successful response. A binding is not a device
reset or DMA revocation operation.

The shared host transport also supports independent queue handles for drivers
with separate RX and TX queues. Each handle retains its owner, queue index and
PCI notification offset; configuring another queue does not overwrite it.
A status reset invalidates existing handles. Drivers must serialize register
access and discard handles when rebinding a transport. The existing block
driver keeps its single-queue interface. Multi-queue host register tests are
not evidence of a live PCI NIC or DMA teardown.

The x86 firmware qualification board places a modern virtio block device at
PCI 00:05.0 with a fresh, read-only test medium. Root performs boot-time
configuration discovery using a temporary CF8/CFC port capability. It disables
decode and bus mastering while measuring BARs, validates the common, notify
and device capability spans, verifies BAR/command restoration, then deletes
that port capability before starting PDs. Failed discovery refuses startup.
Only `virtio_blk` receives uncached mappings of the PCI register pages. The
driver and `blk_virt` share one coherent DMA frame; the VMM maps only its own
block queue page. Root enables memory decoding and bus mastering, with INTx
disabled, only after the driver mappings succeed. The canonical driver resets
the device before configuring its polling split queue. Metadata version 2
describes PCI spans; version 1 retains the ARM MMIO layout.

The Intel firmware qualification first reads one 4096-byte block through the
VMM queue, `blk_virt` and the PCI driver, requiring the test-medium prefix and
zero padding exactly. Generated ACPI advertises the VMM's emulated block
device separately from its console. The userspace qualification additionally
requires Linux to open `/dev/vda`, check its 32 MiB capacity and read a distinct
4096-byte block at offset 4096, verifying its prefix and zero padding. The VMM
requires a completed guest queue request after DRIVER_OK before accepting the
userspace result. These read-only checks do not establish writable persistence
or pinned Debian acceptance. Root passes a zero nameserver startup
argument to PDs without that endpoint, so the standalone mux does not attempt
registration through an ungranted capability.

`make gate-x86_64-storage` separately creates a disposable 32 MiB disk and
boots two hash-checked initramfs variants. The first checks a pristine block,
writes 4096 bytes and requires Linux `fsync` to succeed. After that platform
instance exits, the host verifies the entire disk against the expected image.
A fresh platform boot opens the same disk read-only and verifies the persisted
block; the host checks the entire image again. The harness retains the disk,
both root-task/image pairs and a receipt with their hashes. This qualifies a
single guest across complete platform cold boots; concurrent-client isolation,
guest lifecycle reset and pinned Debian acceptance remain separate requirements.

*Console*. `serial_virt` is a separate PD with four root-provisioned pages:
one per VMM, one for the native operator client and a separate CC frontend
page. Only the virtualizer maps all four. Root grants send-only notification capabilities for persistent wakeups
and role-bound attach endpoints. The VMM's emulated virtio-console and PL011
feed a bounded endpoint adapter; it retains bytes during backpressure and
exports them over shared sDDF byte queues. CC uses its frontend queues after
resolving the public handle and checking lifecycle authority. Input remains
queued while the guest is paused. Console bytes no longer travel through
VMM or vm_manager IPC. Only attachment and lifecycle control use IPC.

`serial_virt` emits diagnostics through its root-provisioned log ring and
send-only drain notification. It has no UART service endpoint or serial
diagnostic transfer-page mapping, and no nameserver or log-drain Call endpoint.
Its queue pump therefore never waits for a diagnostic service reply. On builds
without log rings, the common logger retains its existing debug-output fallback;
the x86 firmware composition uses that fallback rather than a UART Call endpoint.

The shared virtio GPA layer requires an explicitly installed guest RAM
translator. Before binding, translation, nonempty payload copies and queue
activation fail; there is no identity-address fallback. Clearing the hook
disables subsequent translations but does not revoke cached ring aliases.
Teardown must separately quiesce devices, reset rings and revoke RAM authority.
The [GPA binding receipt](evidence/2026-09-17-spark/virtio-gpa-required.json)
records host rejection checks and the full Spark gate; it does not establish
Intel device integration or target-side teardown qualification.

The Ubuntu bidirectional console gate requires both actual serial-PD transfer
markers and guest-echo evidence. Eight seL4 fault probes verify that neither
VMM maps the other VMM's page or CC's frontend page. The dual-guest test at
`d3da13e1` passed FreeBSD's immediate and extended suspend/resume SSH checks,
concurrent Ubuntu/FreeBSD authenticated SSH, destruction and stale-handle
rejection. Its retained image SHA-256 is
`68cf76ce00bb5ff04c60a393973c4cd241a39f0fe1d73cd7f28cc0d0656cdbd5`.
The same scenario passed again on Spark at clean revision `2fd71cde`, with
image SHA-256 `d27a2a106c210b230dc47e2e9a6de3441e5b43828443431f1a2599f30c68f96b`.
[The qualification record](evidence/2026-09-16-spark/dual-guest.json) identifies
the retained image, serial log, network capture and test log. It does not
qualify RAM/capability reclamation, guest recreation or concurrent Debian.
The libvmm TX backend now
retains a private descriptor snapshot and offset across full queues and retries
when the adapter frees space. It acknowledges only complete chains; traversal
and each copy are bounded. Host tests cover oversized/chained descriptors,
full-queue retry, metadata mutation, invalid indices/flags, cyclic chains and
GPA failure. At revision `8920f31e`, `make test-console-backpressure` stopped
the host drain until the backend was full with a pending descriptor, then
recovered all 262,144 position-dependent bytes exactly. Payload SHA-256:
`3d01ad5a6b80788d4152bd2e9bcd2cd86b6a340ace5d8d3f9a00e57a2b56deda`.
This qualifies that bounded sustained-output case; it does not qualify
dual-guest lifecycle behavior.
The production available/used-ring handler also has host coverage for deferred
and exact-once completion, retained heads, cursor wrap and invalid availability.

## TCB target — the shape the platform is converging on

```
seL4
  └── root task
        ├── serial_drv / nic_drv / blk_drv   one device frame + IRQ each
        ├── serial_virt / net_virt / blk_virt  separate PDs; the only mux;
        │                                      shared-memory queues + notifications
        └── vmm                              vCPU, vGIC, emulated virtio
              ├── Linux guest
              └── FreeBSD guest
```

Native agents are **clients of the virtualizers**, same as a VMM backend.
They are not in the TCB.

The [receiver scheduling experiment](qualification/standby.md#receiver-scheduling-and-native-ipc)
uses the existing root serial diagnostic slot and shared page after UART
handoff to report successfully bound test SCs. This adds diagnostic IPC
on the boot path. Pressure images use `NATIVE_RUST_TEST=receiver`.
The client has the test endpoint and serial transport. The Rust server
has no net_virt endpoint, client queue mapping, NIC notification pair
or CC relay. Its IPC-only build skips NIC initialization. The harness
trusts their serial reports for progress and rejection counts. A test
server declining a network call is protocol evidence. Physical DMA
isolation and kernel denial of a forged access require separate probes.

The `NATIVE_RUST_TEST=1` image additionally includes `native_rust_probe` and
`native_rust_client`. Neither owns a device frame, IRQ or guest-execution cap.
The client receives only the test service endpoint and serial diagnostic
transport. The Rust service uses the normal `pd_entry.c` / `pd_main` entry
path and a C bridge to seL4 IPC. `make test-native-rust` checks reply payloads
from a separate C PD, including `alloc::Vec` data, alignment, exhaustion and
reuse of the Rust PD's private 64 KiB heap. The Rust service also receives only
network client 2's page, its network-only attach badge, a send-only virtualizer
notification and a receive-only capability for its own notification. Three
sequential ARP exchanges at the assigned address traverse `net_virt` and the
host NIC; each waits for notification delivery before reading the RX queue.
`make test-native-with-guest` additionally boots Ubuntu's real Casper userspace,
provisions authenticated SSH, and alternates three fresh native ARP batches
with guest pings. A test-only CC relay returns a sequence number for each new
batch; packet payloads still travel through the native client's queues.
The proof passed at `39c4f8bb` with image SHA-256
`3667077c178c9a61f9125c71ad022d108b44e0a8cb108e7f13ca7d601240b8f0`.
It qualifies this native/guest coexistence case, not a production network stack.
These test PDs are absent from the default image. Both the normal live-media
proof and the coexistence proof run nightly and on demand with retained images.
Ten `make test-native-network-isolation` images verify that reads and writes
from the native PD fault on both guest queue pages, the driver-transfer page,
NIC MMIO and driver DMA. Only the root task emits the success marker after
matching the exact fault badge, address and access direction. Every probe first
exercises the native client's authorized NIC path.
The same proof checks real async functions, executor capacity, poll budgets
and cancellation before verifying complete heap reuse. Its cooperative poll
budget does not preempt arbitrary future code; seL4 scheduling remains the
protection-domain CPU authority.

## I/O invariant

1. **One owner per device frame and IRQ.** Held today.
2. **Virtualizer is the only mux.** Shared-memory queues + notifications, not
   `MSG_NET_SEND` through IPC registers. *Held for network* (`net_virt` PD;
   enforced by the `inv2:` network lint checks and the host-backed
   `[net_virt] TX accepted by net_pd` / `[net_virt] RX delivered from net_pd`
   markers in `make test-ubuntu-virtio`) *and for block* (`blk_virt` PD;
   enforced by the `inv2:` block lint checks and the host-backed
   `[blk_virt] host media` / `[blk_virt] host-media read` markers in
   `make test-ubuntu-virtio`). Console now uses the separate `serial_virt` mux;
   its Ubuntu gate requires transfer markers from that PD (see above).
3. **Virtio is the guest ABI.** Host may use virtio as the *physical* device
   (under QEMU). Guests must see a **different**, emulated virtio device
   invented by the VMM. Collapsing those two virtio worlds is a defect. Held
   today and enforced: `xtask qemu-test` fails a host-backed net proof that
   used the VMM-local loopback.
4. **Linux and FreeBSD are image + FDT.** No agentOS-specific guest drivers.
   Held today.
5. **No guest host-device passthrough.** A VMM must translate guest GPA and
   relay through the canonical driver/virtualizer path. Held today.

## RISC-V and guest operating systems

**riscv64 boots the platform and runs native protection domains. It does not
run guest operating systems, and nothing in this repository will change that.**

The three-architecture claim is therefore: *three architectures boot the
platform; aarch64 and x86_64 run guests.* Anything stronger about riscv64 is
false.

### Why

Upstream seL4 has no RISC-V hypervisor extension. Not "incomplete" — absent.
Verified by reading the tree, not release notes
(`.sdd/riscv-guest-feasibility.md` cites every source):

- `libsel4/arch_include/riscv/sel4/arch/objecttype.h` on master is three
  entries — `seL4_RISCV_4K_Page`, `seL4_RISCV_Mega_Page`,
  `seL4_RISCV_PageTableObject`. There is no `seL4_RISCV_VCPUObject`.
- `src/arch/riscv/object/` contains `interrupt.c`, `objecttype.c`, `tcb.c`.
  There is no `vcpu.c`; the ARM directory has one.
- `src/arch/riscv/config.cmake` has no hypervisor option, and a full-tree grep
  for `hgatp|vsatp|hstatus|hedeleg|hideleg|hvip` and
  `RISCV_HE|RISCVVCPU|RiscvHypervisor` returns zero hits.
- Releases 13.0.0, 14.0.0, 15.0.0 and 16.0.0 all 404 on
  `src/arch/riscv/object/vcpu.c`.
- The SDK on disk agrees: `board/qemu_virt_riscv64/*/include/kernel/
  gen_config.h` has no hypervisor symbol in any build configuration, and
  upstream Microkit's `tool/microkit/src/sel4.rs` hard-codes
  `hypervisor = false` for RISC-V with the comment *"Hypervisor mode is not
  available on RISC-V"*.

Working code does exist, in a three-repo fork stack targeting the **ratified
H v1.0** extension, maintained by the libvmm maintainer:

- `Ivan-Velickovic/seL4` branch `microkit_riscv_he` — adds `vcpu.c` and
  `KernelRiscVHypervisorSupport`; 29 ahead / 306 behind upstream master.
- `Ivan-Velickovic/microkit` branch `riscv_he` — adds the RISC-V vCPU API;
  4 ahead / **398 behind** upstream main.
- `au-ts/libvmm` branch `riscv` — `src/arch/riscv/{fault,linux,plic,sbi,tcb,
  vcpu,virq}.c`; 24 ahead / 424 behind main.

None of it is upstream, none of it is verified, and there is **no open PR and
no RFC** proposing to upstream any of it. The libvmm maintainer's own open
issue, [au-ts/libvmm#246](https://github.com/au-ts/libvmm/issues/246), names
seL4 as the blocker — *"Right now, seL4 does not have support for the RISC-V
hypervisor extension"* — and says the Microkit half *"would need to be re-done
on the current Microkit, which uses capDL now … rather than rebased"*. QEMU is
not the obstacle: `-cpu rv64` already reports `rv64imafdch`.

### The trade-off, if it ever did land

Enabling the H-extension **forfeits the RV64 binary-verification result**.
`RISCV64` (non-hypervisor) is one of the few configurations carrying C
functional correctness, integrity, availability, confidentiality **and binary
verification**. `ARM_HYP` (AArch32) is the only hypervisor configuration with
proofs at all; AArch64 EL2 and x86 VT-x are unverified. So a riscv64
hypervisor build would be unverified exactly like the aarch64 guest path this
project already relies on — no worse, but no better — while destroying the one
property that makes riscv64 distinctive in the lineup.

Do not pull a forked seL4 or Microkit into `tools/sdk/` to chase this. That
pipeline rebuilds pinned commits and checks kernel hashes; guest-on-riscv64 is
upstream-gated work tracked outside this repository.

### What `guest_vmm.c`'s `__riscv` arm is not

It is **not** guest support and must never be described as such. It is a
same-privilege `jalr` into a blob inside the VMM's own protection domain:
no vCPU object (there is no such object type), no stage-2 / G-stage
translation, no PLIC virtualisation, no SBI emulation, and
`_guest_kernel_image` is permanently NULL. Nothing about it isolates anything,
and it cannot execute an operating system.

### What riscv64 does have

The root task boots under OpenSBI through `kernel/loader/`'s riscv64 arm,
verifies the signed PD manifest, and starts the full protection-domain set in
`src/system_desc_riscv64.c`: `nameserver`, `log_drain`, `virtio_blk`,
`block_pd`, `blk_virt`, `net_pd`, `net_virt`, `entropy_pd`, `fault_handler` —
nine PDs, with the same driver-owns-the-device / virtualizer-is-the-only-mux
shape as aarch64. `virtio_blk` owns the host virtio-mmio block transport at
`0x10003000` and `net_pd` the host NIC at `0x10002000`; `blk_virt` and
`net_virt` own no device frame and no IRQ. `make test-riscv64` asserts that
exact count plus manifest verification and `[rt] boot complete`, so a riscv64
image cannot reach a boot marker with zero PDs. x86_64 used to do exactly
that; it now asserts its own exact count too — see "x86_64 in CI: what is and
is not proven" below.

riscv64 is also compiled by CI on every run, which it was not before. The
`riscv64-root-task-build` job builds the pinned seL4 riscv64 board from the
same commits and the same single patch `tools/sdk/candidate.mk` uses, then
compiles every riscv64 PD and links `root_task.elf`, asserting the linked
artifact is an EXEC RISC-V ELF defining `_start` and `root_task_main` and
carrying the embedded PD bundle. riscv64 had been unbuildable for an unknown
length of time behind one duplicate `case` label — correct on AArch64, a hard
error on RISC-V — precisely because no CI job ever compiled it. That job is
not a boot proof; `make test-riscv64` is, and its CI status is described under
"Protection-domain image verification" above.

Two absences are deliberate and are the next pieces of riscv64 device work:

- **No serial driver PD.** `services/serial-mux/serial_pd.c` is an ARM PL011
  driver; QEMU virt RISC-V has an NS16550A at `0x10000000`. The root task owns
  that console on riscv64 (which is also what makes the boot log, and hence
  the PD-count proof, possible). `serial_virt` and `operator_session` are
  absent with it — a mux with no driver and no frontend would be a contract
  with no caller.
- **No second host block medium.** QEMU virt RISC-V gives each virtio-mmio
  transport a full 4 KiB page and decodes only its first `0x200` bytes, so
  AArch64 virt's shared slot-24..31 page has no counterpart
  (`AGENTOS_HOST_SECONDARY_BLK_PAGE_PRESENT`).

riscv64 now boots with **no** root-task fault reports at all, and
`make test-riscv64` asserts that count exactly (`RISCV64_EXPECTED_FAULTS`),
so a new fault fails the gate and so does the silent loss of the boot that
produced none.

It asserted exactly one until #300 merged. That one was
`services/fault-handler/fault_handler.c` declaring `uintptr_t
fault_ring_vaddr;` with nothing in the tree ever assigning it, so
`fault_handler_init()` wrote its ring header through a null pointer — on
every architecture, visible on riscv64 only because the root task still owns
the console there while on aarch64 `serial_pd` has taken the PL011 before it
happens. #300 fixed it at the source: root provisions a 2 MiB frame and maps
it at `AOS_FAULT_RING_VA` for the PD named `fault_handler`. That matcher is
arch-blind, so riscv64 picked the fix up with no riscv64-specific change and
its boot log carries `[rt] fault_handler ring map err=0x0`. The count moved
1 → 0 because the defect was fixed; it is the tighter assertion, not a
relaxed one.

## x86_64 in CI: what is and is not proven

### The default board, `x86_64_generic`

The required check **Dual-arch OS-claim gate (aarch64 + x86_64,
GUEST_OS=none)** boots `x86_64_generic` under QEMU q35 with
`GUEST_OS=none`. Until this section was written it asserted only
`[rt] boot complete`, and the entire PD table in
`kernel/agentos-root-task/src/system_desc_x86_64.c` was inside
`#if defined(AGENTOS_X86_VTX)`. `x86_64_generic` is not a VTX board, so the
image started **zero** protection domains and reached the marker anyway. A
required check was green over an empty system; it proved the root task ran,
and nothing else. Its "no root-task fault reports" clause was satisfied
trivially, because an image with no PDs has nothing that can fault.

`x86_64_generic` now starts five protection domains: `nameserver`,
`log_drain`, `block_pd`, `entropy_pd`, `fault_handler`. The gate asserts that
**exact count** (`X86_64_EXPECTED_PDS` in `xtask/src/cmd_test.rs`, the same
discipline as `RISCV64_EXPECTED_PDS` and `verify_inspect()`'s `count == 15`),
plus signed-PD-manifest verification, plus exactly zero root-task fault
reports. `boards/qemu-x86_64/agentos.toml` and the descriptor are rewritten in
lockstep; a disagreement prints `[rt] pd elf <name> NOT FOUND` and refuses
boot within seconds.

What that proves: on x86_64 the root task verifies the signed manifest and
then, five times over, retypes a TCB/CNode/VSpace, loads a PD ELF out of the
bundle embedded in `root_task.elf`, maps its image and IPC buffer, mints the
initial endpoint caps, binds a scheduling context, starts the thread — and
the five PDs then run without faulting.

What it does **not** prove: any I/O. No PD in this set owns a device frame or
an IRQ on this board. Four PDs are deliberately absent and cannot be added
here:

- **No host block or NIC driver.** On x86_64 the host virtio transports are
  PCI functions, and PCI discovery (`src/x86_host_pci.c`) is compiled in only
  under `AGENTOS_X86_FIRMWARE_RESET`, which this board does not define. There
  are no BARs to map; `main.c`'s `net_pd` arm for this configuration prints
  `[rt] net_pd: no host NIC MMIO path on this target; not started` and the
  `virtio_blk` host-MMIO arm is `#if defined(__aarch64__) || defined(__riscv)`.
  `boards/qemu-x86_64/board.mk` also attaches no virtio-blk and an e1000
  rather than a virtio-net. `blk_virt` and `net_virt` are absent with them: a
  mux with no driver and no frontend is a contract with no caller.
- **No serial driver PD.** `serial_pd.o` is built from
  `services/serial-mux/serial_x86.c` only when `X86_FIRMWARE_RESET=1`;
  otherwise it is `services/serial-mux/serial_pd.c`, an ARM PL011 driver.
  QEMU q35 has an NS16550 COM1 at I/O port `0x3F8`, which the root task owns
  and which carries the boot log this gate counts PDs from. `serial_virt`
  is absent with it, for the same reason as on riscv64.

### x86_64 guest support: one build check in CI, no execution

agentOS has a working x86_64 guest path. **CI covers exactly one piece of it,
and that piece is a link check.** No CI job executes an x86_64 guest.

It is a non-libvmm VMX/EPT firmware VMM on the separate `x86_64_generic_vtx`
board. Its targets, in increasing order of what they establish:

| Target | What it asserts |
|--------|-----------------|
| `make gate-x86_64-vtx` | One VMM PD enters VMX non-root mode into a single EPT-mapped `HLT` and the expected VM exit is observed. Not a guest OS claim. |
| `make gate-x86_64-firmware-reset` | The firmware composition's reset/entry path, with the serial, block and network drivers and virtualizers started. |
| `make gate-x86_64-linux-login` | Debian amd64 boots to a login prompt on the emulated virtio devices. |
| `make gate-x86_64-debian-ssh`, `-cc-linux`, `-smp`, `-storage`, `-arch`, `-desktop` | SSH, CC transport, two online CPUs, storage, native install, display. |

`grep vtx .github/workflows/*.yml` returns nothing, and that is accurate: none
of the above runs on push. Every x86_64 guest EXECUTION claim in this document
rests on recorded receipts under `docs/evidence/`, produced on named hardware,
not on any run of CI.

What CI does now run is `make test-x86-firmware-build`, as a step of the
`os-claim-gate` job. It LINKS the real VMX/EPT firmware VMM --
`guest_vmm_primary.elf`, the x86 runner, the serial and block drivers, the
block and network virtualizers, the root task's MMIO dispatcher built with
`AGENTOS_X86_VTX=1 AGENTOS_X86_FIRMWARE_RESET=1`, the host PCI probe and the
shared virtio-pci transport -- against the pinned SDK. It needs the SDK 2.3
VMCS entry controls, which the pinned `2.3.1-agentos-e60776ac-cr2` installed by
`install-sdk` provides, and it needs no guest blobs and no nested VMX, so it
runs unconditionally with no skip branch. Before this step was added the target
existed in the Makefile and appeared in no workflow at all.

It runs no guest, enters no VMX non-root mode and proves nothing about EPT at
run time. It proves this composition still compiles and links.

A runner that could execute them needs all of:

- **A Linux host.** These targets are not portable; the macOS development
  path cannot run them at all.
- **`/dev/kvm`, readable and writable by the job.** GitHub-hosted
  `ubuntu-*` runners do not expose it.
- **Nested Intel VMX** — `kvm_intel.nested=1` on the host, and an L1 CPU
  model that exposes VMX to the guest (`-cpu host` or equivalent). TCG
  emulation is not sufficient: the VMM executes real `VMLAUNCH`/`VMRESUME`.
- **Microkit SDK 2.3.x**, for the VM-entry/VMCS controls the firmware VMM
  uses (`SEL4_SDK_VERSION=2.3.0`; the default 2.1.0 does not have them).
- For `-linux-login` and everything beyond it, **a disposable raw Debian
  amd64 root disk** in `X86_ROOT_DISK`, and for the SSH targets a key pair in
  `X86_SSH_KEY` and a free port in `X86_SSH_PORT`.

Until a self-hosted runner meeting all of that exists, `make
test-x86-firmware-build` -- described above, and now a step of the
`os-claim-gate` job -- is the only x86_64 guest-path coverage CI has. That is
a build proof. It does not execute a single guest instruction, and it is not a
substitute for the table above.

## What is not TCB (museum)

Do not extend these. Do not add opcodes. Do not "finish" them.

`oom_killer`, `mesh_agent`, `power_mgr`, `time_partition`, `wg_net`,
`pflocal_server`, `auth_server`, `mem_profiler`, `perf_counters`, `quota_pd`,
`watchdog`, `http_svc`, `spawn_server`, `exec_server`, `proc_server`,
`app_manager`, `app_slot`, `term_server`, `ext2fs` as a PD, `vibe_engine` /
`vibe_swap` / `swap_slot` as a path to networking or disks, `gpu_shmem` as a
guest channel before virtio-net is a backend, CapStore/MsgBus/ModelSvc/ToolSvc
as "core OS".

**Status:** museum PDs are no longer bundled or booted. The root task
spawns exactly the PDs in `src/system_desc_aarch64.c` (15 in the default
image: `nameserver`, `log_drain`, `serial_pd`, `virtio_blk`,
`block_pd`, `blk_virt`, `net_pd`, `net_virt`, `serial_virt`, `guest_vmm_primary`,
`vm_manager`, `cc_pd`, `fault_handler`, `operator_session`, `entropy_pd`;
`guest_vmm_secondary`, `fault_inject`,
and `test_runner` + `event_bus` are added only to the image variants that use
them), and
`agentos.toml` lists that same set and nothing else. The manifest shrank
from 39 ELFs. The descriptor also dropped `controller`,
`event_bus`, `init_agent`, `agentfs`, `vfs_server`, `net_server`,
`framebuffer_pd`, and `usb_pd`. The riscv64 descriptor
had kept its own copy of that era — `event_bus`, `irq_pd`, `timer_pd`,
`controller`, `init_agent`, `agentfs`, `vibe_engine`, `vfs_server`,
`net_server`, `framebuffer_pd` — because it never tracked the aarch64
evolution; the arch-parity work removed them, and with them five post-boot PD
faults. Museum sources are still
compiled by the root-task Makefile `IMAGES` list so they keep building, but
they are not in the image. CC-PD now calls `vm_manager` directly for dynamic
creation, status, lifecycle and console control. Its bounded handle registry
keeps public handles separate from backend slots, validates replies and
propagates start/destroy failures. `vibe_engine` is no longer a boot dependency.
The boot-guest console path (`test-guest-console`, `test-ubuntu-virtio`)
also uses the separate serial virtualizer and CC frontend queues. The
`agentOS boot complete` marker the `GUEST_OS=none` harness waits for is now
printed by `cc_pd`, the lowest-priority PD in the image, right before it enters
its request loop. `tests/platform/lint_source_invariants.c` fails if any of
the dropped PDs reappears in the default descriptor.

**`entropy_pd` has no live source, and no device frame at all, on QEMU
`virt` today.** It is in the booted set and its virtio-rng handshake code
(reset, ACKNOWLEDGE/DRIVER, feature negotiation, queue setup) is real and
ready to drive a device -- but the root task provisions it with no MMIO
frame on this machine, so that code never runs here.

Why no frame: QEMU `virt`'s virtio-mmio aperture is exactly 32 slots (4
retypeable 4 KiB pages), and all four pages are already exclusively owned
by `cc_pd` (page 0, alongside the root task's own probe frame),
`virtio_blk`'s primary and secondary media (pages 1 and 3), and `net_pd`
(page 2) -- confirmed by a failed retype at the first slot tried and by
`qemu-system-aarch64 -machine virt,help` / `info mtree`. Giving entropy_pd
any of the 32 would mean two PDs mapping one physical frame, the TCB
invariant 1 violation this project exists to prevent, and QEMU will not
create a 33rd bus.

The obvious next idea -- retype a page from the same device-untyped region
but past the 32-slot array, and have entropy_pd treat it as if it were a
device register bank -- was tried during development and rejected on two
grounds. First, it does not work: a guest read of physical memory QEMU
does not model at all (confirmed via its monitor: `xp` on that address
reports "Cannot access memory") does not deliver a prompt, catchable fault
the way an MMU translation or permission fault does; it reliably wedges
the reading thread instead, confirmed by instrumenting entropy_device_init()
and watching it hang on its first register read, every time. Second, even
a working version of that trick would not be honest: a RAM frame dressed
up as a device cannot truthfully be said to satisfy "one owner per device
frame", because it is not a device frame -- the invariant would hold
vacuously while the documentation quietly leaned on it.

So entropy_pd owns only its private virtqueue/data frame (used if a real
device is ever reachable) and no MMIO frame. `entropy_mmio_vaddr` stays
zero; `entropy_device_init()` treats that as "no device frame provisioned"
and reports `AOS_ENTROPY_ERR_UNAVAILABLE` to every request without
touching memory that isn't there -- never hanging, never fabricating
bytes. **No live entropy source is proven on this platform.** Measured
boot and attestation (T8) remain blocked on one; unblocking it needs
either shrinking an existing driver's device-frame footprint or a
virtio-pci transport for entropy, both out of scope for the PD that
exists today.

Why `entropy_pd` still boots rather than shipping as unbooted source: a
museum PD with a contract and no boot-time caller is not an API (see "What
Must Not Be Added" at the top of this repository's `CLAUDE.md`), and this
round's hang was found *only* because `cc_pd`'s `MSG_CC_ENTROPY_GET` relay
finally gave the PD a caller -- `make test TARGET_ARCH=aarch64
GUEST_OS=none` alone cannot exercise it, because nothing in the default
boot path calls it. The wiring (descriptor row, root provisioning, the
relay, CNode slots) is the part that breaks; leaving the driver unbooted
would not have made the handshake code more correct, only untested.

## QEMU host transports

On the MCS target, each VMM also holds a capability to its own guest's
scheduling context, installed by the root task using
`contracts/guest_execution_caps.h`. Suspend detaches that context from the
guest TCB; resume reattaches it. This preserves queued guest fault IPC while
removing execution budget. Failed execution transitions return an error and
retain the prior lifecycle state. This authority does not include another
VMM's guest or the driver scheduling contexts. The dual-guest qualification
above verifies resume for the configured slots. Those original dual-guest
receipts do not establish recreation. Later managed Debian qualification on
[ARM](evidence/2026-09-19-spark/graphics-recreation-repeat.json) and
[Intel](evidence/2026-09-19-spark/intel-current-admission.json) proves fresh
guest handles after complete destruction at the named revisions. FreeBSD
reconstruction and arbitrary guest configurations remain outside those proofs.

QEMU virtio devices are hardware stand-ins owned by canonical agentOS driver
PDs. The QEMU buses used for block media (8), networking (16), and the control
console (2) are not mapped or advertised to either guest. Linux and FreeBSD see
separate VMM-emulated virtio-net, virtio-blk, and virtio-console devices.

Reintroducing host transport DTB nodes, host IRQ registration, or direct guest
DMA against those QEMU devices is an architecture regression.

## Proof

The optional AArch64 `DISPLAY_RAMFB=1` composition adds `display_ramfb` as
a display driver. It alone receives QEMU fw_cfg MMIO, its private uncached
DMA allocation, and two private contiguous scanout banks. Its only client is
`framebuffer_queue`, through a separate queue and dedicated notifications.
No guest VMM receives these frames or caps. The framebuffer service forwards
only client zero's committed rectangle. `make test-display` verifies every
pixel of its native test frame in a QEMU display capture. `make test-guest-display`
also checks every pixel of a 1024x768 Linux guest frame while the guest is
suspended, then verifies resumed SSH and input delivery. This supplies no
bare-metal Spark GPU support or peer guest display-isolation proof.

### Framebuffer queue qualification image

`make test-framebuffer` adds `framebuffer_queue` and two native test clients
to an AArch64 image. The service owns private staging/committed surfaces and
maps two separate root-provisioned client queue pages. Each client maps only
its own page, with a send-only service notification and a receive-only local
notification; only the service can signal both clients. No component in this
variant receives a display device frame, IRQ or guest execution capability.

Root reserves the service's private surface arena as large pages before ELF
loading. Clients receive no arena mapping or frame capability. The queue
contract is `platform/include/platform/framebuffer.h`. It supports
bounded XRGB8888 surface creation, rectangular writes, committed-frame reads,
flip sequencing, status and destruction. Bulk pixels remain in shared queue
payloads, never IPC registers. Four surfaces per client and a maximum of
1024 by 768 pixels bound memory and work. Responses apply backpressure, and
both producers and consumers signal persistent wakeups when releasing work.
The host test asserts exact pixel placement, committed/staging separation,
stale-handle rejection and recovery after invalid bounds or ring occupancy.

This is a new queue service, not an extension of the retired framebuffer PD.
Its focused target test asserts real create/write/flip/status/read/destroy
transactions from both native clients. `make test-framebuffer-isolation`
boots sixteen images covering each client's read/write access to the other
queue page, private surface arena, observer page and private snapshot arena.
Each client first completes its authorized
pixel transactions; only root emits the isolation marker after matching the
fault badge, address and access direction. All sixteen cases passed on Spark
at `3b00d93`, including exact observer exports from both native clients in
each image. [The qualification record](evidence/2026-09-16-spark/framebuffer-observer.json)
identifies all sixteen retained images. Hardware scanout and guest DRM/input
remain required for v0.4.

The libvmm GPU backend (`libvmm/src/virtio/gpu*.c`) implements
bounded 2D resource commands and direct control/cursor virtqueues, with
`platform/gpu-virt/framebuffer_adapter.c` translating backend operations to
the framebuffer queue contract. The AArch64 `GUEST_GRAPHICS=1` variant adds
`framebuffer_queue` and grants each VMM only its own client page and dedicated
read/send notification capabilities. These notifications are separate from the
VMM's bound network/block/console notification. Only the framebuffer service
maps private surface storage and both client pages. The guest profile's GPU
flag selects VMM initialization and the faulting DTB window at `0x0a040000`,
virtual INTID 54. No physical GPU frame or IRQ is granted to either VMM or the
framebuffer service. The `debian-gpu` profile exercises this variant.
Host tests verify exact pixels through the real framebuffer queue implementation;
the framebuffer service receives a 1 ms budget per 10 ms period and a 1 KiB
scheduling context with additional refill records. Short queue exchanges must
not discard most of the available budget through refill coalescing. The kernel
retains a 10% CPU ceiling. CC uses a 1 ms budget per 10 ms period, also a
10% CPU ceiling, and a 1 KiB scheduling context with extra refill
records. Its host VirtIO polling yields must not defer each request or reply
for the old one-second period. Other PD and guest scheduling parameters are
unchanged. The 100 us / 1 ms candidate improved measured transport latency
on an earlier SDK but failed combined Intel qualification twice. The restored
cadence passed both Intel SMP generations, Spark's full gate, and graphics,
input, teardown and pool-recycling checks after correcting the host destroy
retry's handling of a detached boot console. Exact revisions, hashes and
shared-host limitations are in the
[cadence receipt](evidence/2026-09-19-spark/sdk-cadence-control.json).
This does not establish native GUI latency, physical hardware qualification,
target peer-input isolation, or final release integration. Scheduling changes
grant CC no additional device or guest-memory authority.

The graphics and focused framebuffer variants also grant CC a separate observer queue.
Only CC and `framebuffer_queue` map that page; neither VMM receives it.
The framebuffer service alone maps the additional private snapshot arena.
CC resolves public guest handles before requesting a capture. The observer
can capture, read and release immutable copies of selected committed frames;
it cannot modify surfaces. Snapshot cookies are scoped to the existing
privileged, serialized CC transport, not a new public authentication boundary.
The focused target image exported exact 40 by 40 frames from both native
clients through CC in multiple chunks on Spark. Guest capture remains pending.
The focused framebuffer image uses two explicit test-only public handles for
the native pixel producers; those handles are absent from production images.

The retired `services/legacy-pds/framebuffer_pd.c` rejects `HW_DIRECT`
creation with `FB_ERR_BAD_BACKEND`. Its former MMIO probe and successful
no-op flips did not implement GPU queues, resources or scanout, and have
been removed. It owns no display device and supplies no Spark GPU support.
The host integration suite invokes its actual IPC handler to verify this
rejection and that failed hardware requests consume no surface slots.

### Generic PD logging

On AArch64, root provisions a separate 4 KiB log ring for each client and a
read-only configuration page containing its role and the boot identities.
Clients map only their own ring at `0x1000b000`; `log_drain` maps the client
rings at `0x2b000000`. Configuration lives at `0x1000a000`, separate from
the role-specific startup/serial-transfer address `0x10005000`.
Frame capabilities remain in root. The UART owner and drain do not log through
this client path, avoiding recursion through the diagnostic transport.

On the Arm ring path the drain checks the entire eight-word OPEN or WRITE
reply before narrowing fields. A malformed WRITE counts as unconfirmed
even when bytes already reached the UART. Replaying it could duplicate
output. A failed OPEN leaves the original fallback in effect and may
leave a driver slot allocated. The [receipt tests](qualification/dec25/trace-write/README.md)
check framing and recovery. The UART owner is still trusted for truthful
completion counts.

The collector can write a tagged line directly into its assigned TX slot.
The slot number comes from a checked OPEN reply. A ring producer supplies
neither the destination nor the byte count. The synchronous WRITE uses
the number of bytes formatted, without a terminator. A pending loss
notice uses the slot first, so the collector keeps the new line private
until the notice is acknowledged. Failure counts the withheld line too.
The [slot and receipt tests](qualification/dec25/trace-slot-output/README.md)
cover the 319-byte boundary and a failed acknowledgement during recovery.

For a fresh line on a ready channel the collector sanitizes bytes into
its TX slot as it reads the ring. A snapshot can end mid-line. In that
case the collector saves the fragment in private per-ring memory before
another producer can reuse the slot. It issues no WRITE for that fragment.
The serial driver maps the transfer page and can see staged bytes even
before submission. It is trusted to leave them intact. The slot is never
used as persistent state across turns. [Fragment and receipt tests](qualification/dec25/trace-one-pass/README.md)
exercise interleaving, control bytes and ambiguous delivery.

A client appends bounded bytes and signals a send-only notification capability.
Ordinary appends require no synchronous call. Pending wakeups survive boot ordering
and a busy consumer, avoiding nameserver/drain call cycles. The drain scans
only configured slots and uses root-supplied identities, ignoring legacy
caller-selected slot and PD identifiers. Its configuration is read-only and
both registration and aggregate status are denied on this path. The v3
ring policy grants no client access to global activity counts. CC tests
these denials with actual endpoint calls in the healthy test image. Per-client partial lines
and bounded cursor validation keep a malformed ring from mixing another
client's output or trapping the drain in an unbounded scan.

The collector snapshots each slot on its first visit. It sends at most four
tagged records per turn, including any loss notice, and revisits unfinished
slots in configuration order before waiting again. Only the collector holds
the continuation cursors. It publishes the tail when that snapshot ends.
This bounds how many records a ready producer can place ahead of a ready
peer in one round. A late append to a previously visited slot can still
wait for the next scan. Synchronous serial IPC, queue pressure and scheduling
can delay every client. See [the two-producer test](qualification/dec25/trace-fair/README.md).

Log ABI v3 uses word 1 for the producer's modulo-2^32 count of incomplete
appends. The drain reports changes once per scan with the configured name
and replaces embedded ASCII controls other than newline. A client controls
both payload and counter. Treat them as best-effort diagnostics. A lost
fragment has no precise position in the stream. There is no delivery,
fairness or authenticity guarantee under notification flooding.

`make test-log-rings` verifies native fragmented output through the real UART
with a root-derived identity despite invalid caller-supplied legacy IDs.
`make test-log-isolation` verifies native read/write faults on the drain's
ring region and a write fault on the read-only configuration, after successful
client logging. Root matches each fault's identity, address and direction.
Host tests additionally assert ring wrap, bounded scans, drop behavior, exact
UART bytes and interleaved partial lines. x86 remains on its reduced boot path.

`make gate-x86_64-vtx` is a separate KVM-only hardware-virtualisation
qualification. It starts one VMM PD with a VCPU bound to that PD's TCB, gives it
five EPT-mapped 4 KiB pages (a long-mode page-table walk and `HLT`), and
requires the exact HLT VM exit, guest RIP, and one-byte instruction length.
This proves only that VMX non-root entry, EPT translation, and one VM exit work
on that host. It does not qualify x86 Linux, UEFI/ACPI, guest devices, guest
I/O, persistence, lifecycle, desktop, or isolation.

`make gate-x86_64-firmware-modes SEL4_SDK_VERSION=2.3.0` uses the same VCPU
and five EPT pages to qualify real-address, unpaged protected and long-mode
entry. It checks the relevant control readback and exact HLT exit in each
mode before reporting a distinct aggregate result. It does not load firmware,
execute a reset vector or prove guest-driven mode transitions. Device and
guest-memory authority remain the same as the narrow VTX proof above.

The optional [OVMF reset variant](x86-firmware.md) replaces the five-page
payload with 32 MiB private RAM and 4 MiB read-only firmware. Root initializes
these frames through temporary mappings, installs EPT mappings and provides
the single VMM's VCPU cap, writable private RAM and read-only ROM aliases for
bounded page-table walks, MMIO decoding and firmware input writes. The REP
input handler validates a bounded chunk before modifying RAM or fw_cfg state
and commits page-table accessed/dirty bits. No device frames,
IRQs or host I/O capabilities are added. The VMM emulates private PCI
configuration, scalar firmware-data ports, and bootstrap xAPIC timer state.
Bounded reads in the declared absent TPM aperture return all ones; writes
are rejected. Validated firmware ROM stores are ignored without granting
write authority or changing ROM bytes. Live APIC divider changes preserve
the private countdown; no host APIC access or timer IRQ authority is added.
The firmware composition also starts the canonical `serial_virt` PD. Root
allocates its four isolated queue pages, maps only client zero into the VMM,
and supplies a role-bound attach endpoint and send-only wake capabilities.
The VMM must attach successfully and observe empty fresh queues before boot
continues. The userspace qualification also requires foreign-client and
frontend attachment attempts to be rejected. The VMM registers the real libvmm
console at guest MMIO address `0xf0000000`, GSI 16, and pumps its bounded
serial endpoint after faults and serial-service notifications. Notification
re-entry restores seL4's three saved input words without rewriting guest GPRs;
pending console interrupts are routed on the next bounded VMX timer exit.
The userspace qualification requires a wake from the actual serial service
capability before accepting the PID 1 result. Unknown notifications remain
fatal. The generated DSDT describes this guest-only console through `LNRO0005`,
with a coherent 4 KiB read/write MMIO resource and a level/high GSI 16.
The userspace probe mounts devtmpfs and opens `hvc0`; the VMM also requires
negotiated console readiness. The x86 composition starts `serial_pd` as the
COM2 frontend: root grants only I/O ports `0x2f8..0x2ff`, the isolated frontend
queue page and its role-bound serial attach/send capabilities. COM1 remains
root's bootstrap diagnostic port. The driver disables UART interrupts and
polls at most 64 bytes per direction per yield, retaining bytes under
backpressure. Its scheduling context permits 1 ms of work per 10 ms period;
the default one-second PD refill period is unsuitable for UART polling.
It owns no guest RAM, other I/O ports or device frames. The serial virtualizer
remains the only component mapping both frontend and VMM queue pages.
The Intel userspace gate exchanges exact request/reply bytes over QEMU COM2
and the guest's raw `hvc0` before accepting its completion trap. This does not
qualify sustained UART throughput, lifecycle support or the external CC API.
The opt-in [EFI payload variant](x86-boot-payload.md) provisions 256 MiB
private RAM and embeds SHA-256-pinned kernel/initrd/command-line blobs in the
VMM's read-only ELF sections. These sources are not mapped into guest EPT;
the guest receives bytes only through checked fw_cfg reads into its private
RAM. Descriptors bind once before reads and each transfer validates at most
1 KiB before committing. This is boot input, not a block-device backend or
persistent storage. Allocation failure aborts the qualification image; runtime
resource-profile admission and teardown reclamation remain unqualified.
The bootstrap CPU admits SYSCALL support and validates EFER.SCE/LME/NXE.
Its four syscall MSRs use seL4's existing per-VCPU storage and context switch
API; no host MSR capability or passthrough is added. Actual guest userspace
syscalls and concurrent syscall-state isolation still require target proof.
The optional firmware VMM now enables VMX preemption-timer exits through its
existing VCPU cap and reads the timer rate through the kernel's restricted MSR
interface. It maintains private IRR/ISR state, checks CPU interruptibility,
injects eligible timer vectors and handles guest EOI. No new hardware authority
is granted. The [timer receipt](evidence/2026-09-17-spark/ovmf-timer.json)
records partial OVMF delivery evidence; halt/window qualification remains open.
The firmware VMM also owns a [private RTC calendar](x86-rtc.md), advanced
from its admitted clock with an explicit virtual boot epoch. It emulates
calendar, alarm and polled status state without a host RTC frame, port or IRQ.
It grants no persistent-time or host wall-clock authority; RTC IRQ enables
remain rejected. The [RTC receipt](evidence/2026-09-17-spark/ovmf-rtc.json)
records continuation to the next unsupported ACPI PM control access.
The subsequent [PM1 model](x86-pm.md) retains private mode/control and polled
timer status, without additional caps or hardware authority. SCI enables,
SMI and sleep requests are rejected; this is not a power-management lifecycle
implementation or a proof of guest ACPI table installation.
There is no legacy PIC or ISA interrupt source. Its absent command/mask
ports return all ones and discard byte writes without mutable IRQ state.
Other widths and unknown ports remain rejected. CPUID now describes the
admitted invariant clock and private local xAPIC. Fixed edge IPIs can set
pending bits only in the sole provisioned vCPU's private controller; no
host APIC access, AP creation or additional capability is involved.
Linux kernel entry is observed, but userspace, dedicated guest interrupt
handler proofs, runtime resource management and persistent firmware variables
remain unqualified.

### Read-only boot inspection

Root publishes one 4 KiB observation page after starting the configured PDs
and before parking. CC and the native operator client map it read-only; the
frame capabilities remain in root. `MSG_CC_INSPECT` returns the versioned packed snapshot, and
`agentctl inspect` validates it before printing structured `key=value` output.
The direct request adds no runtime root-policy loop or device authority.

The snapshot records successfully started PD identities and priorities. It
does not query live thread state: those fields remain `unknown`. Memory fields
describe the managed non-device untyped pool, its accounted-page lower bound,
and boot-reserved guest RAM. Alignment loss and sub-page kernel objects are
not included in the usage counter; subtracting it from total does not yield
free memory. Hardware fields describe the configured board and emulated guest
ABI, not proof of current device health.

`make test-inspect` checks the actual CC/CLI response and malformed-request
rejection. `make test-inspect-readonly` reads the valid page and then attempts
a write from CC; only root emits success after matching the CC fault badge,
page address, data-access kind and write direction. Neither test establishes
live scheduler inspection.

The separate `operator_session` PD is a native client, outside the TCB. It has
one serial queue page, serial-virtualizer attach/send capabilities, its own
receive-only notification and the read-only boot snapshot. It has no driver,
guest lifecycle, guest-memory or CC frontend authority. Serial contract v4
binds operator role/client 2 to its own badge, independently of the two VMM
identities and CC's frontend identity.

The line protocol accepts `inspect.snapshot` and emits a length-delimited
structured report. It retains one bounded response under backpressure,
rejects invalid lines, and drains oversized lines through their newline.
`agentctl session-inspect` uses that queue path. This remains a single,
externally serialized operator stream on the privileged CC transport; it
does not introduce independent user credentials, a PTY, an LLM or mutation.

`make test-operator-session` verifies fragmented requests, invalid-line
recovery, 128 exact reports after backpressure, and the public CLI over the
actual serial queue path. `make test-operator-isolation` runs seven images:
operator reads and writes to both guest pages and the CC frontend must fault,
as must a write to the boot snapshot. Root checks the fault identity, address
and access direction. Each image first rejects three unauthorized attach
requests and successfully attaches the operator's own channel.

`make gate` is the OS-claim gate: host suite, aarch64 and x86_64 boot with
`GUEST_OS=none`, and `gate-guest-io` (`make test-guest-net`,
`make test-guest-blk`, `make test-guest-console`). `GUEST_OS=none` alone is a
stub VMM and proves only that PDs load. `make demo-test` is the concurrent
dual-guest SSH acceptance path. It now requires functional login sessions,
PTYs, file/process operations, gateway/DNS checks and package install/run/remove
checks; the [session contract](guest-session-acceptance.md) distinguishes this
from historical `uname -s`-only receipts. The Ubuntu live-media proof is a nightly
release qualification, not a per-push gate.

`cc_pd` admits only the operations in its build-defined operator envelope
(`contracts/cc_envelope.h`). The credential presented at `MSG_CC_CONNECTION_SYNC`
selects the envelope for the life of that connection; a mismatch closes the
connection. Under the platform threat model the local operator is untrusted and
can read the image, so the credential is not secret from them and does not
authenticate a principal — it selects an authority envelope, and an operator who
extracts it obtains exactly the envelope they already held. Snapshot, restore,
trace and fault injection are outside the default envelope; fault injection is
additionally excluded structurally, since `cc_pd` holds no fault-handler
endpoint unless `AGENTOS_FAULT_INJECT` is defined. Admission is an allowlist, so
an opcode added later is outside the envelope until admitted deliberately.

`make test-cc-envelope` verifies that an admitted operation succeeds, that a
credential differing in its final byte has its connection refused, and that an
out-of-envelope operation is refused with exactly `CC_ERR_NOT_PERMITTED` rather
than failing for an unrelated reason.

Qualification boundary: `make test-cc-envelope` runs in the CI `os-claim-gate`
job, which installs the verified SDK artifact, so these results are qualified
under the pinned SDK in `tools/sdk/default-version`. Development runs performed
against Microkit SDK 2.1.0 are not the qualifying evidence. `make gate` as a
whole is not invoked by CI; this proof is run as its own gate step.

This bounds what the CC transport conveys; it does not make the transport a
capability boundary, does not defend against the local operator, and
vendor-signed authorization for out-of-envelope operations is not implemented.

### Boot authority observation

Root publishes the boot authority relation as a second read-only page
(`platform/include/platform/authority.h`, `AOS_AUTHORITY_BOOT_VA`): per
protection domain, counts of each capability kind root granted it. It is built
from the root's own accounting table. seL4 exposes no capability-enumeration
syscall, so this is a record of what root granted, not a reading of kernel
state: it cannot detect divergence between that record and the kernel, it
covers only the boot-time static set, and it does not verify the subsetting
invariant — the kernel enforces that unconditionally, since a domain cannot
mint from a capability it does not hold. `make test-authority` checks the
published counts against the compiled descriptor, including that `net_virt` and
`blk_virt` hold no IRQ handler, and a target fault probe verifies a consumer
write to the page faults. The page is read over CC as `MSG_CC_AUTHORITY`,
admitted to `CC_ENVELOPE_OPERATOR` alongside `MSG_CC_INSPECT`; the handler is
read-only, so admitting it conveys no authority and cannot mutate state.
Qualification boundary: development results were obtained under Microkit SDK
2.1.0. `make test-authority` is additionally run by the CI `os-claim-gate` job,
which installs the verified SDK artifact; that job's result on a given revision
is the qualifying evidence under the pin.

### Protection-domain image verification

The root task verifies every protection-domain image before spawning it. The
build emits a manifest of per-PD SHA-256 digests signed once with Ed25519;
root checks that signature, then checks each PD's digest immediately before
spawn. Verification covers all three targets — AArch64, x86_64 and RISC-V —
each of which embeds its PD images in a signed bundle. There is no longer a
bundle-less architecture in this tree, so there is no architecture on which
protection domains load unchecked.

RISC-V was the exception until the arch-parity work: it had no PD-loading
mechanism at all (the "PDs load via the seL4 extra BootInfo path" claim in
`main.c` named a consumer with no producer anywhere in the tree, and every PD
failed to spawn). It now embeds the same signed bundle the other two do, and
`AGENTOS_HAS_PD_BUNDLE` is 1 on all three. The `unverified (no PD bundle on
this target)` boot banner and the matching `trust.anchor_tier` sentinel that
T10 introduced for RISC-V are consequently no longer reachable on any
architecture: a RISC-V image is built under, and announces, a real anchor tier
exactly as the other two are. Evidence under Microkit SDK 2.1.0: a `riscv64`
boot reports `[rt] boot manifest OK: signature verified` and starts every PD
its descriptor declares, and the same image with eight bytes flipped inside the
bundled `nameserver.elf` is refused at the first PD with `[rt] pd nameserver:
ELF digest MISMATCH against signed manifest; refusing boot`, having started
none.

Image verification runs under one of three trust anchors, recorded in the
image and announced at boot (and visible on a running system via the inspect
snapshot's `trust.anchor_tier` field — `agentctl inspect`). Under the vendor
anchor (a public key fixed at build time) and the machine-owner anchor (an
enrolled key), a manifest or digest mismatch refuses boot. Under the
development anchor, digests are still computed and mismatches still
reported, but a digest mismatch does not stop boot — it establishes nothing
about image integrity and exists so the platform can be iterated on before
production key storage exists. A structurally absent or invalid manifest is
refused on **every** tier including development, since there is nothing to
compute or compare without one; the development anchor only changes what
happens on a mismatch within an otherwise well-formed, signed manifest. The
development anchor requires an explicit build opt-in
(`AGENTOS_TRUST_ANCHOR=none`); a build with no key and no opt-in fails rather
than producing a non-gating image. That opt-in and its consequences are
identical on all three architectures — there is no architecture here on which
verification is unconditional, and none on which it is absent.

The machine-owner anchor does NOT defend against the machine owner, who can
sign any image they choose. It constrains remote compromise and third-party
tampering. The vendor key is **optional** for this tier: a machine owner may
enrol their own key alone, with no vendor key at all, in which case the
owner is the sole root of trust on that machine and agentOS's own
vendor-signed images are refused unless the owner signs or counter-signs
them — that is the intended meaning of standing alone, not a defect. Only a
tier that excludes the owner, or that the owner cannot re-key with physical
access, would exclude the local operator from the trust model, and neither
tier here does; only a hardware anchor — OTP-fused signed boot or a firmware
TPM — would change that. `AOS_ANCHOR_HARDWARE` is defined as a key source in
the contract (`kernel/agentos-root-task/include/contracts/trust_anchor.h`)
and is **not implemented**; it reports unavailable and makes no claim about
TPM or measured-boot support. This is not a measured-boot chain and produces
no attestation.

The machine-owner key is enrolled by setting `AGENTOS_MOK_SIGNING_KEY` to a
seed file at build time — **build-time-provisioned, not a persistent runtime
enrolment mechanism.** There is no on-target storage a running system writes
to when an owner enrols a key with physical presence; see
`kernel/agentos-root-task/keys/README.md` for what would need to exist
(writable, attested storage reachable at boot) before this becomes a real
runtime flow.

`make test-image-verify` boots an unmodified image, a byte-tampered image, and
an image with its manifest stripped, under the vendor (gating) anchor;
requiring the latter two to be refused, with the tampered image named. The
manifest-stripped case refuses boot on every tier, not just gating ones (see
above).

**It runs all three probes on all three architectures** — aarch64 (15 PDs),
x86_64 (5 PDs) and riscv64 (9 PDs). Every architecture in this tree embeds and
verifies a signed PD bundle and a signed `.pd_manifest`, so the refusal path
is now asserted where it is compiled rather than on AArch64 alone. Three
things differ per architecture and each one is a measured fact, not a guess:
the **boot artifact** QEMU is handed (`agentos.img` on aarch64/riscv64,
`root_task.elf` via multiboot on x86_64 — tampering the other file there would
pass while proving nothing), the **completion marker** (`agentOS boot complete`
is a `cc_pd` string and `cc_pd` is in neither the x86_64 nor the riscv64 PD
set, so those use the root task's own `[rt] boot complete`), and the **PD
count** each manifest declares. Every PASS line names its board.

The signed blobs are located by **ELF section header** (`.pd_bundle`,
`.pd_manifest`), never by scanning for their magic values: both magics are
compile-time constants that also appear verbatim inside root-task `.text` on
x86_64 and riscv64, hundreds of kilobytes before the real section, so a
first-match scan would have doctored code bytes and left the signed data
intact. A located blob whose header fields do not corroborate the section is a
hard failure of the probe, never a silent tamper elsewhere.

riscv64 **loud-skips** when the installed SDK carries no `qemu_virt_riscv64`
board, exactly as `make test-riscv64` and `make test-trust-anchor` do, and for
the same reason: the published 2.3.1 asset predates `tools/sdk/candidate.mk`
listing the board. In CI the probes RUN, because `os-claim-gate` installs the
artifact the same workflow run built.

On every riscv64 run the positive half is additionally covered:
`make test-riscv64` requires the manifest signature to verify and the exact
declared PD count to start, and treats an `ELF digest MISMATCH` line as an
immediate failure.

The riscv64 positive result **is** a CI gate. The `os-claim-gate` job installs
the SDK artifact the same workflow run just built, and that artifact now
carries `qemu_virt_riscv64`, so its `make test-riscv64` step runs for real
alongside the aarch64 and x86_64 boot gates and reports
`riscv64: signed PD manifest verified, 9 of 9 PDs started, [rt] boot complete,
0 known fault report(s)`.

The step retains its guard, and the guard still matters: it skips **loudly** —
a GitHub warning annotation plus a NOT RUN line in the job summary, never a
quiet pass — if it is ever handed an SDK without the board. The same guard
exists in the `test-riscv64` target itself, where it does fire today for a
developer who ran `make sdk`: that fetches the *published* release asset, which
predates `tools/sdk/candidate.mk` gaining the board. Running the proof locally
needs an SDK that has it (`make test-riscv64 SEL4_SDK_VERSION=2.1.0`) until
that asset is republished. The guard tests the SDK's contents, never the test's
result, so it cannot report a pass it did not earn.

riscv64 compile-and-link is covered separately and unconditionally by the
`riscv64-root-task-build` job, which builds the pinned riscv64 board from
source itself and fails the workflow if `root_task.elf` does not compile and
link — the backstop for the class of breakage that left riscv64 unbuildable
unnoticed.

`make test-trust-anchor` boots the tier behaviour itself, each probe on its own
freshly built image, **on all three architectures** — `qemu_virt_aarch64`,
`x86_64_generic` and `qemu_virt_riscv64`, five probes each: the vendor anchor
booting an unmodified image and refusing a byte-tampered one by name; the same
tamper, applied to a separate build under the development anchor, emitting the
digest mismatch and naming the same PD, **and** completing boot — both
asserted, since the completed boot alone would equally describe an image that
skipped verification; a gating tier compiled with its required key absent
refusing rather than downgrading; and a machine-owner image reporting the
machine-owner tier, not the vendor tier the rest of the inspect suite pins.

Four limits on that, stated rather than implied.

**The key-less gating tier probe asserts an absence on two of the three
architectures.** On x86_64 it is a positive assertion: `platform_debug_init()`
issues the COM1 I/O port cap at Step 0a, before the Step 0b anchor check, so
the refusal prints and the probe waits for `[rt] trust anchor state INVALID`
itself — a seL4 panic or a root-task crash fails that probe instead of
imitating it. On aarch64 and riscv64 the UART is a device untyped that is not
retyped and mapped until Step 3.5, so the refusal cannot print; there the probe
asserts a loader-stage marker and then the sustained absence of every root-task
marker. It attributes that silence to the anchor state only by running its own
control first — the identical build without the fault injected, required to
boot to completion — and by re-reading the generated header to confirm the
key-less state was compiled in. Making those two positive as well needs the
Step 0b check re-ordered after their Step 3.5 UART mapping, which would let
several more boot steps run before the anchor is validated; that trade has not
been made.

**The machine-owner probe reads the inspect snapshot only on aarch64.** The
snapshot is served over the CC socket by `cc_pd`, which is in the aarch64 PD
set and in neither the five-PD `x86_64_generic` set nor the nine-PD riscv64
set. Adding it to either would change a count that `make test-authority`, the
x86_64 boot test and `make test-riscv64` each assert exactly. On those two
boards the probe asserts the boot banner only: a machine-owner build boots and
the running root task names machine-owner as the gating tier. Taken with probes
1 and 3 that is three distinct compiled tiers each reported as itself, so the
banner is shown tracking the build — but the inspect field specifically is
pinned on aarch64 alone.

**A digest mismatch under the machine-owner anchor is not covered on target**:
that it refuses follows from the same `aos_anchor_gates_boot()` decision the
vendor probe exercises, and is host-tested, but no booted image has been made
to demonstrate it.

**riscv64's probes skip when the installed SDK carries no
`qemu_virt_riscv64` board.** The skip is loud — a NOT RUN banner naming the
SDK path — and never a silent pass. It fires for a developer running against
the published 2.3.1 release asset, which predates `tools/sdk/candidate.mk`
listing the board; it does not fire in CI, where `install-sdk` installs the
artifact the same workflow run built.
Scope: this constrains every adversary who can modify an image but not replace
the boot chain. Under the vendor and machine-owner tiers it does NOT establish
resistance to the local operator, who is untrusted under the platform threat
model and has physical access: a public key shipped in the image can be
replaced along with the image it validates. Only a hardware anchor would
change that, and none is confirmed for the target boards.

Qualification boundary: development results were obtained under Microkit SDK
2.1.0. `make test-image-verify` and `make test-trust-anchor` are additionally
run by the CI `os-claim-gate` job, which installs the verified SDK artifact;
that job's result on a given revision is the qualifying evidence under the pin.

### Capability lending (T5)

A protection domain may lend a capability to another for the duration of an
operation: the holder mints a badged, rights-reduced derivative, transfers it by
IPC capability transfer, and calls seL4_CNode_Revoke on its own original when
the operation ends, which removes every descendant. `make test-cap-lending`
verifies on target that the borrower can use the lent capability, that its next
access faults after revocation, and that a copy the borrower sub-delegated is
dead too.

Limits. Revocation withdraws future use; it does not undo what the borrower did
while holding the capability and does not recover data the borrower copied --
lending bounds authority in time, it is not confinement. The bound is operation
completion, not elapsed time: agentOS has no timer service. The lender/borrower
pair exists only in the test image; no default-image PD lends anything yet.

### Hierarchical delegation (T6)

A protection domain may create a child domain at run time and endow it from its
own authority. The parent retypes the child's CNode, VSpace and TCB from an
untyped pool root granted it at boot, mints rights-reduced derivatives of
capabilities it already holds into the child's CSpace, and starts it only after
every endowment succeeded. `make test-child-spawn` verifies on target that the
child uses an endowed capability, faults on one the parent withheld, does not
start at all when an endowment fails, and is named with the endowed kinds in the
delegating domain's own endowment report.

The [serial exhaustion test](qualification/dec29/serial-child/) bounds
notification waits for replaceable children even with a fresh scheduling
context. After serial probes the trusted parent polls its existing
notification and yields. At two guest seconds it suspends an unresponsive
child, withdraws the shared frame, skips result acceptance and revokes the
pool before reporting failure. Only an expected injection permits the
serial test to continue after timeout. This requires parent scheduling
and progress in the preceding service calls. Generation zero deliberately
uses a blocking wait for the final fault experiment. Fresh scheduling
contexts can each supply an initial burst across replacements.

That report is delegator-side, not root-side. The parent keeps an
endowment-delta ledger in its own memory (`platform/endow_ledger.h`), appends to
it on each successful mint, renders it with T4's authority formatter and writes
it to the serial log; the probe asserts that log line. It is **not** an entry in
the root-published authority page that `MSG_CC_AUTHORITY` and `make
test-authority` read. No channel exists from a protection domain into that page,
and none should: it is published read-only precisely so no domain can write its
own claims into root's accounting (`make test-inspect` proves the read-only
property). A runtime-created child therefore does not appear in `agentctl
authority` output. The consequence is that a delegator's report is only as
available as the delegator chooses to make it — visibility here depends on the
delegating domain, which is the honest position given that seL4 offers root no
way to enumerate what a domain holds.

Endowment is a mint, not a loan. It does not reuse the T5 lending path above:
`aos_cap_lend_revoke()` revokes the lender's own original, which would strip
every other child endowed from the same capability if one spawn failed. The two
lifetimes are separate and share no teardown. A failed spawn instead deletes the
child's CNode, which destroys every mint already placed in it, and never resumes
the thread.

Scope and limits. This creates a domain at run time; it does not load code at
run time. The child's ELF comes from the bundle verified at boot, so image
verification is unaffected. The subsetting invariant -- no domain holds authority
its parent did not hold -- is enforced by seL4 itself, since a parent cannot mint
from a capability it does not possess. The delegator's ledger *reports* the
endowment but cannot verify it, because seL4 exposes no capability-enumeration
syscall: it records what the parent says it granted and cannot read kernel state
back. It uses T4's `aos_authority_snapshot_t` shape and formatter -- that is a
reuse of the reporting vocabulary `platform/authority.h` defines, not an entry
in the page root publishes, and nothing verifies a delegator's claim against the
kernel. A parent can create
children only from the pool it was granted; exhaustion is a resource limit, not
an authority boundary. The parent/child pair exists only in the test image; no
default-image PD creates children.

### Intel boot diagnostics

A bound one-vCPU profile beginning with `earlycon=uart8250,io,0x3f8 `
opts into a lossy output mirror. The existing VMM copies only printable
ASCII, CR and LF from trapped byte writes to the guest's own serial
endpoint. No physical UART, input, IRQ or device frame is added. It
retains one byte, discards excess writes and stops after 65536 accepted
bytes, virtio console readiness or retirement. Boot text is untrusted
and may include sensitive addresses. Restrict transcript access to the
operator. This path cannot demonstrate a working virtio console.

### ARM diagnostic fault supervision

For the separate [Pi 5B and virt diagnostic](../boards/rpi5/probe.system),
the Microkit monitor and active observer are privileged. The observer
controls four probe children via parent rights. Child 3 has a private
scheduling context and sole write access to a progress page mapped
read-only by the observer. Its loop counter is test evidence from
trusted instrumentation, never an input to admission. Child 4 (worker) can
call the observer and has no mapping of its test pages. Child 1 has
neither mapping. Child 2 can read the sentinel page, with no write grant.
The worker has no access to the successor’s 4 KiB page. The observer
revokes service access by channel and epoch, clears its slot and stops
child 4 on a validated write fault. The separate successor can call the
observer on channel 1. Neither endpoint is deleted during turnover.
The observer owns the only audit ring. A separate collector at priority
97 has a 1000 us budget per 10000 us and can read the retained events
on observer channel 2. It is trusted with both callers’ metadata and
with reporting the test result. It has no operation to change the
service slot or clear the ring. The observer pays for dispatch and copy.
The [pressure controls](qualification/dec21/arm-pressure/README.md) raise
the collector to priority 100 in QEMU only. Both retain channel 2 alone
and one deliberately removes the CPU limit.
No PD in this topology receives a device frame or IRQ. The debug kernel
output path spans domains. It cannot support untrusted tenant audit.
The [fault checks](qualification/arm-checkpoint.md#supervised-fault-probes)
apply only to this diagnostic, separate from the native root task.

### Offline boot installer

The [host installer](../xtask/src/qualification/provision.rs) trusts the
checkout, checked-in pins, private build directory, host tools and QEMU.
Only private copies with the expected size and digest reach the disk
parsers or virtual machines. The host has full access to both boot images.
Fresh PC GPT IDs carry no authority. The [compact rebuild](qualification/dec28/compact-rebuild/)
deliberately clones both enrolled PC GUIDs for isolated QEMU runs.
It compares fresh disk and archive measurements with the historical
receipt and checks the unchanged manifest pin during rehearsal. Neither
the GUIDs nor the copied receipt identify a unique machine. The preserved Pi disk signature
and FAT serials are shared across copies. Local verification cannot
establish firmware trust after deployment. Installation adds no runtime
PD, MMIO grant or IRQ.

### PC99 media diagnostic
Only the generic x86 diagnostic root built with AGENTOS_PC99_MARKER=1 may
temporarily map the first 16 scanlines of the firmware framebuffer, rounded
out to device pages. Trust firmware, GRUB and kernel BootInfo for the true
aperture. Root checks each physical address before writing, uses uncached
scratch mappings and delegates no frame or IRQ. Retyped caps and any skipped
device prefixes remain reserved to root until reboot. No display driver,
input or tenant data is involved.

The optional PC99_IPC build trusts [pc99_ipc](../tests/platform/pc99_ipc.c)
to check replies and report its completed round count. Root mints only
Write and GrantReply on the entropy service endpoint for PD 5 at slot 47.
The client has no service receive or capability transfer right there.
Slot 48 carries Write on a separate endpoint badged 0x5043. Only root
receives the completion word. The diagnostic adds no device, IRQ,
nameserver endpoint or entropy source. Ordinary PD infrastructure such as
the IPC buffer and reply object still applies. All five foundation domains
retain their original authority.

Root suspends the reporter and deletes both client endpoint caps before
signalling success. The CSpace, memory and TCB remain allocated until
reset. A compromised reporter can lie or withhold completion. Root blocks
during this check and cannot process other faults on its normal endpoint.
QEMU timeout and operator power-off are external recovery mechanisms.
No untrusted workload belongs in this composition.

### Display capture through a dedicated manager

The [PC display experiment](qualification/dec31/ssh-display/) trusts
the host that owns the target monitor, the capture producer, private
socket paths, pinned management session and out-of-band packet digest.
The Linux manager can see every pixel. Keep each session dedicated to
one target and role. Never use a shared desktop as its input. The
operator decoder accepts one bounded zlib stream and requires the
expected manager boot and packet hash. A random per-send value
distinguishes repeated identical pictures. It cannot prevent a trusted
producer from submitting old pixels. The target can draw a false status
screen. Disk inspection and process observations remain separate.
No monitor or guest authority is transferred to the manager by the
display protocol.

### Optional PC firmware consent

The [consent image](qualification/jan02/pc-consent/) puts a small
[UEFI loader](../boards/installer/consent.c) ahead of the existing
diagnostic. Its firmware scan codes and timer decide whether to call
LoadImage with the embedded EFI bytes. This adds firmware console input,
output, timer, image loading and reset behavior to the assumptions for
local startup. Firmware is already privileged. No driver, port, IRQ or
keyboard capability is passed to an agent by the loader.

A console source can synthesize either key. USB is the only keyboard
in this QEMU fixture, but UEFI ConIn can combine multiple inputs.
Removing or replacing the wrapper, using alternate media or controlling
the firmware can bypass this decision. Trust the builder, the disk,
firmware configuration and console operators. There is no authenticated
principal, protected boot chain, revocable lease or durable consumption
record. The display is an observation on trusted equipment. The PC99
COM1 root admission build below remains a distinct protocol.

[Keyboard installer option 6](qualification/jan02/keyboard-consent/) binds the selected source and EFI partition to the two USB boot outcomes. The host test controls QMP and can synthesize the keyboard and screen. Trust the private builder and retain the transport digest independently. No SSH credentials or Pi UART control are added.
[Option 7](qualification/jan02/ssh-local-keys/) retains that PC predicate with a separate root SSH environment. Root can rewrite attached media and misrepresent telemetry. The display relay cannot authenticate firmware or grant startup authority. The host alone drives the emulated keyboard.

### PC99 opt-in boot admission

The [diagnostic admission build](qualification/dec31/pc-admission/)
trusts the signed seven-PD configuration, root, its existing COM1 I/O
capability, the private QEMU socket and the entire dedicated Linux
management VM including administrator, SSH keys and capture process.
Only the pc-runtime role opens that console for transmission. It adds
no device capability to a client. The management root shell can bypass
its local single-use helper and forge observations. Socket writers
can grant, deny or replay a predictable tick. Never share the link.

[PC reconciliation](qualification/dec31/pc-reconcile/) reads the same
manager boot’s volatile request claim and terminal capture over pinned
SSH. It never writes the console. Trust the operator to use a fresh ID
and protect both files. Loss of the claim or manager leaves dispatch
uncertain. The ID cannot authorize work or fence another machine.

[Arm reconciliation](qualification/dec31/arm-reconcile/) relies on
the dedicated manager to protect a volatile, exclusive record of the
request ID and six control replies. A shared lock permits inspection
only while the control channel is clean and idle. The helper checks
reply consistency without a target round trip. Trust the enrolled
SSH manager, its control link and its files. Root can forge a receipt.
The protocol checksum detects some accidental changes and provides no
authentication. The record describes a past job even if the target
has since restarted.

The optional [history journal](qualification/dec31/manager-history/)
additionally trusts the Linux operator, procfs and private local filesystem
including ancestor paths, exclusive publication and sync semantics.
[Publication](qualification/dec31/manager-publication/) requires Linux
unnamed temporary files and linkat through the operator process’s own
procfs descriptors. No named staging file is created in the journal.
The dispatcher holds the directory open, rejects nonprivate entries and
checks canonical records and SHA-256 for accidental damage. An operator
can forge, remove or roll back records. Other directories and clients
without journaling bypass local reservations. This confers no scheduling
authority, distributed exclusion, freshness or proof of current state.

Root waits after five starts and before client setup. It checks the
prefix again before survivor setup. Registration failure, bad input
and timeout stop progress in this diagnostic. Foundation PDs may keep
running. Suspending root does not reclaim the boot or fence storage.
Polling costs CPU until the TSC budget expires and depends on TSC
progress and returning port operations. There is no wall-time guarantee.
The negative setup-test build deliberately discards a newly created
VSpace until VM destruction. Never provision that build. No formal
assurance extends to these components or the QEMU platform.

### PC99 revocation diagnostic

With PC99_IPC=1 and PC99_REVOKE=1 the reporter also gets GrantReply
on slot 48. Root receives its first Call with a dedicated MCS reply
object. Root deletes slot 47 while the reporter is blocked, then replies.
The second report is trusted client evidence of the syscall result.
An in-range empty slot reaches the null-cap case in decodeInvocation
(vendor/sel4/src/object/objecttype.c), which returns InvalidCapability.
A service denial alone cannot authenticate a fault.

Root mints a separate derivative of its fault endpoint with badge 0x5044
for the client TCB during SetSchedParams. It never gives the client a
CSpace slot for that derivative. Root checks the badge, VMFault label,
shape, address 0x4000000000 and x86 user data write to a non-present
page before suspending the client and removing slot 48. An unexpected
fault on the shared root endpoint aborts success. The diagnostic can
stall on missing reports or faults. There is no claim of liveness,
descendant revocation, resource reclamation or cross-tenant integrity.

### PC99 survivor and CPU pressure

The seven-domain build adds [pc99_survivor](../tests/platform/pc99_survivor.c)
at priority 149 below the existing client at 150. Both use private
VSpaces and CSpaces. Their numeric slot conventions are identical.

|Subject|Authority added or changed|Accountability and trust|
|---|---|---|
|Root|Allocates another endpoint, reply object and page. Keeps the frame caps including a read-only derivative for inspection. Sets client 5 to 1000 µs per 100000 µs.|Checks the full 4096 bytes before release, during pressure, after the fault and at teardown. Reads the scheduling context and local TSC. Can inspect all clients.|
|Client 5|Same report and service rights as the revocation probe. Spins after reporting retry denial, then writes to 0x4000000000.|Cannot name the survivor frame or its report endpoint. Its kernel fault cap is unchanged.|
|Client 6|Gets a writable mapping at that address, no frame cap, and Write and GrantReply to entropy at slot 47 and a separate endpoint badged 0x5045 at 48.|Signed code checks each of two sets of 32 replies. A dishonest client could misreport counts. It gets no Grant, device, debug or CSpace-management authority from this protocol.|
|Entropy service|No change to executable or authority. A second sender badge includes client index 6.|Answers the same version and unavailable checks. A blocked service can prevent the signal.|

See the [wire constants](../kernel/agentos-root-task/include/contracts/pc99_ipc.h)
and [root checks](../kernel/agentos-root-task/src/pc99_survivor.h).
Each reply object permits a single response to one pending Call. The TSC
value distinguishes rounds within this boot and drives the version pattern.
It is predictable and supplies no authentication. Provenance depends on
the endpoint distribution, badge, signed clients and kernel. An incomplete
reply leaves root waiting. An invalid result prevents the display. After
both rounds, both clients are suspended, the four endpoint slots are
deleted and both survivor page mappings are removed. Root still holds
capabilities and memory. No restart, complete revocation of derivatives,
zeroization, timing proof, DMA isolation or formal assurance is inferred.

### PC99 bounded recreation

Only `AGENTOS_PC99_RECYCLE` enables [this root path](../kernel/agentos-root-task/src/pc99_recycle.h).
It re-enters the normal signed boot descriptor for PD 5 twice. Its
2 MiB untyped and 256 dynamic root slots stay reserved for that descriptor
until reboot. All four fixed client slots and every dynamic slot must
be empty after each revoke. The root allocator switches pools only
during sequential client construction. Never enable this path for
concurrent allocations, general descriptors or dynamic device grants.

|Actor|Authority during a generation|End of generation|
|---|---|---|
|Root|Reserve, scheduling and ASID allocation, fault endpoints, read-only page aliases, report receivers and reply objects|Deletes external fault derivative, revokes untyped, probes full retype and empty slots|
|PD 5|Own VSpace, IPC buffer, reply object, entropy and report Call rights|Slot deletion, badged VMFault, suspension, destruction by root|
|PD 6|Separate VSpace and private page, entropy and progress Call rights|Briefly holds a second badged send alias to the retired endpoint while blocked. Root revokes that alias before releasing it each time|
|Entropy service|Ordinary service receive authority|Unchanged across launches|

Only root and PD 6's TCB receive access to the final port fault endpoint.
The TCB register read suspends PD 6. Root checks DX and the exception
frame, without exporting other register contents. The signed survivor
reports service status counts and InvalidCapability results. Trust its
code, the root and the build host for that testimony. The host compares
the reported trap PC to the probe ELF. A hostile QEMU operator can forge
the whole observation. The host watchdog bounds missing messages.
The root's append-only boot accounting still records historical grants.
It is unsuitable for live revocation decisions. The supervisor, its
reserve and the suspended survivor persist to reboot. This test adds
no real device ownership, guest isolation proof or formal assurance.

### Direct online RAM access in the AArch64 QEMU lab

The Linux host controller opens a read-only descriptor for **all** source
board RAM, including seL4 and other domains. QEMU retains write access.
The controller unlinks the private file after opening QMP. Unlinking
does not erase backing data. Treat scratch storage and host backups as
privileged. The host also controls all paused destination RAM. Two scoped
workers in that same process hash the source buffers used to patch RAM
and reread the receiver frames respectively. The source worker receives
only bytes and an instance token through its Rust interface. Process
authority still includes all controller descriptors. This detects accidental
copy errors and supplies no independent protection from the controller.
No descriptor is delegated to a PD or guest. Only a trusted test guest
and isolated lab images are in scope. No native seL4 grant or proof
boundary changes.

The private migration relay retains the download client port and TCP
sequence and acknowledgement numbers in bounded host memory for timing
correlation. Serialized packet samples contain only service, flags,
payload length and host-relative time. The controller may inspect the
entire stream. Keep timing reports and receiver scheduling counters
operator-only. They confer no access to guest memory or trace readers
in other domains.

Opt-in direct v7 retention extends the lifetime of the tenant's plaintext
RAM, register bank, device state and disk past source and receiver
teardown. Only the trusted host controller assembles the private archive.
The operator must protect the storage, trusted pin and backups. A crash
can strand a partial package. Neither a digest nor an offline import
grants the right to execute the tenant or reconnect storage.

In direct pre-copy controller-loss tests the surviving local supervisor
owns the scratch lifetime, quorum clients, process custody and authority
to admit a spare. The worker assembles the guest-only package while
staged. Its transcript is required for consistency and cannot substitute
for process death, exclusive volume custody or a current quorum decision.
Both supervisor and worker remain trusted host processes. The private
seal does not confer a transferable capability.

In dual-loss direct transfers only the surviving observer can attest
the staged fences for the restricted initial worker. VerifySeal uses
the same PID-bound local socket and returns a status for one cut.
Neither restricted worker gains a quorum write grant. The observer
also validates the sealed package before promotion. This lab trusts
the observer, host, worker reports, local scratch and quorum. It does
not tolerate a malicious host or loss of observer state.

The optional retained gateway profile places one restricted QEMU
switch and a plaintext HTTP endpoint under the surviving observer.
It trusts that observer, the host, QEMU user networking, the initial
controller and private scratch with traffic and endpoint availability.
Socket credentials identify the initial controller locally. Processes
with the same host authority can still interfere with these paths.
The observer checks the expected first response before forwarding it
and retains the suffix until fenced dispatch. These sockets carry no
quorum credentials. This adds no guest permission or production device.

In the optional preboot experiment the surviving observer also owns
a blank QEMU board, NBD export and unconnected NIC before the source
cut. This increases peak host memory and process custody. Reservation
is logical admission in the private lab. It provides no host memory
hard limit. The image, process handles and backing files rely on the
trusted host. Only the original fenced admission path permits guest
activation.

With direct spare restore the trusted observer receives guest pages
before the last recovery decision in dual-loss trials. They remain
in a paused board with no link and no storage writer. The original
seal, board memory and private staging directory require host-level
confidentiality until cleanup. Digest checks establish consistency
under the trusted observer assumption. They provide no isolation from
a compromised host.

The optional guest job sampler uses the existing privileged test
console. Its process and scheduler counters are guest assertions.
A hostile guest can fabricate them. Keep the rows with that run's
private diagnostics and exclude them from placement, authorization
and ownership decisions. The priority change applies to the guest
test process only and grants no seL4 scheduling authority.

The resident board trial trusts the Linux harness for static host
assignment, exclusive access to both monitors, immutability of the
resident allocation and separate private networks. A guest cannot
assert its allocation through the console. QMP reports board capacity
and run state. The private store serializes the pair's RAM inventory
and the mobile workload's ownership. It trusts the controller to
measure the initial state and certify process exit. Revision checks
reject competing updates between observations and decisions. A client
authorized to write arbitrary store keys can still forge records.
Admission cannot exclude allocations outside the store or a resident
failure that no writer reports. No independent resident lease exists.

In the pair release experiment the supervisor waits on its original
source, resident and receiver process handles. The logged PIDs are
diagnostic only. The supervisor certifies exit in the disposable
quorum. A fresh xtask process receives the local endpoint, controller
credentials directory, workload identity and reply fault setting via
bounded stdin. It reconstructs both revisions from the store and has
no QMP role. Its code path only attempts release. It shares the trusted
Linux account and controller credentials, so this separation does
not enforce least privilege against a malicious release process. The
lab cannot tolerate a forged exit record from a privileged store writer.

The pair reconciler trusts linearizable etcd reads and conditional
transactions. It permits an absent cooldown only alongside the original
owner, certified inventory, exit record and target audit. Retaining
an owner after expiry prevents a live guest from losing its allocation.
The store does not distinguish expiry from a privileged deletion by a
writer with equivalent access. Timed tests assume no such deletion.

Pinned kit export trusts the operator to retain the SHA256SUMS digest
independently. The harness checks those exact manifest bytes against
a private snapshot before decompression. Fixed file names, bounded
decoding, whole-disk and partition pins and a private output directory
limit accidental substitution. A writer controlling both the build and
the trusted digest could replace the input. The host account, staging
filesystem, QEMU, UEFI firmware and verification utilities remain trusted.

### QEMU membership boot chain

The [installed suites](qualification/runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery)
trust the host toolchain, firmware configuration, OVMF, U-Boot, disk
utilities, console and QEMU in addition to the supervisor. They grant
no new PD device frames or interrupts. The ARM boot medium is
read-only on PCI. Managed firmware excludes the MMIO transport so
guest data cannot become an alternate firmware boot path. The existing
runtime driver owns its MMIO device. Firmware rejection returns to a
privileged prompt. Host access can override it. The local managed build
defines its own expected hashes and uses development signing keys.
These controls detect media errors within a trusted lab.

### Linux board gateway monitor ownership

The [membership gateway](../xtask/src/qualification/quorum/membership/gateway.rs)
has a per-incarnation client identity and a private control link. The
local supervisor keeps the ARM development operator connection and
both QEMU monitors. It enforces one-shot guest admission, verifies
socket separation and controls board start, pause, continuation,
fencing and shutdown. A gateway response cannot convey arbitrary
monitor commands or choose a board. The supervisor and QEMU remain
trusted for the entire emulated machine. Kernel descriptor handling,
procfs visibility and the process filters are host assumptions. Gateway
failure can stall the operation or cause retirement of its own board.
The supervisor can act as guest root through CC. No physical
management or cross-host isolation follows from this test.

The Linux gateway uses [Landlock TCP port rules](https://docs.kernel.org/userspace-api/landlock.html)
for outgoing connects. The [allocator](../xtask/src/qualification/quorum/voter_ports.rs)
requires six distinct port numbers across API and peer addresses.
This protects the distinction among voters within one local cluster.
Authorization still depends on the selected IP, TLS identity and
store permissions. A port number alone cannot authenticate a process.

The [managed recovery observer](qualification/roles.md#managed-supervisor-loss)
is a separate trusted Linux subreaper inside the ordinary cleanup
guardian. After reaping the nested supervisor and its children it
can reopen all three voter directories, use the lab root and controller
credentials, inspect the private guest disk and launch replacement
boards. The outer guardian retains cleanup responsibility. Neither
process provides a fence against a remote writer or another host UID
with equivalent administrative authority.

The observer also issues [replacement credentials](qualification/roles.md#authority-after-a-managed-supervisor-crash).
It trusts the original voter directories, the local filesystem,
OpenSSL and the voter logs. Temporary transaction principals limit
individual credentials. The observer itself holds both root and
controller keys and can still override the store's ownership decisions.

Each [recovery client](qualification/roles.md#confined-recovery-clients)
starts from the trusted xtask executable with a clean environment
and the host's trusted tool search path. After checking its inherited
descriptors it applies the gateway Landlock and seccomp restrictions
before executing etcdctl. The observer prepares the role directory,
transaction input and log files. It remains trusted for all three
and for provisioning, administrative role changes and disk validation.

### Desktop media observation

The [desktop harness](../xtask/src/qualification/media/desktop.rs) trusts
the lab process, QEMU, its private monitor, firmware and host filesystem
for reports. The NASM fixture runs only in the separate SeaBIOS test.
The host can forge counters, pixels or content. A displayed pattern
is a diagnostic, never authorization or attestation. No additional
guest device mapping, seL4 capability or kernel proof is introduced.

The AArch64 test_runner client uses its existing serial endpoint and
shared page for the [target TAP checks](../tests/TARGET_TESTS.md).
A second mux slot has the same caller badge. A closed-slot denial
does not establish cross-badge denial or shared-page confidentiality.
No direct UART or interrupt capability was added.

For the [QEMU v7 source trial](qualification/receiver.md#source-storage-scheduling)
the existing root task configures three block service scheduling contexts
at 1000/100000 µs each in place of 10000/1000000. The larger contexts
consume 2688 extra object bytes in total before allocator overhead.
Priorities and device authority stay fixed. A smaller burst allowance
can delay a long request. Diagnostic lines come from the root through
the existing serial service. Host logs provide no attestation.

The optional [retained RAM verifier](qualification/receiver.md#source-emulator-loss-with-retained-host-memory)
adds a trusted QEMU process under the Linux controller account. Its
private read-only mapping exposes the full 2 GiB source board, including
non-guest state. Only the validated guest frame ranges enter the QMP
readback. The process receives no guest boot image, disk or NIC.
Its stopped state and mapping are checked by the host. This is a
privileged diagnostic reader outside the seL4 proof boundary.

In [stop-sealed](qualification/receiver.md#kernel-seals-for-retained-board-memory)
the Linux controller may reopen its own anonymous backing file for
write to apply kernel seals after source exit. Host kernel enforcement
prevents subsequent file changes through existing descriptors. The
controller and source remain trusted before sealing. Seals confer no
read isolation, attestation or persistence across host loss.

### Portable disk experiment

The [boot custodian](qualification/roles.md#boot-custody-during-disk-recovery)
is the existing trusted Linux recovery observer. It can read both
profiles, change private boot files for fault injection and start the
replacement. Portable qualification records its own executable digest
in place of checkout metadata. Trust the digest source, host kernel,
account, extraction directory, runtime search path, libraries and
firmware. No new seL4 device authority is granted. The Linux disk
[runner](../xtask/src/qualification/lab.rs) has a separate entry point
from xtask. The suite and guard paths check the desktop digest against
a fixed pin, then staging checks the copied disk. The controller, gateway,
recovery client, guardian and one fixed guest capacity query still run
inside this trust boundary. Local callers can invoke internal commands
directly. Command filtering provides no host user isolation.

The admission build also permits the pinned archive rehearsal.
It trusts GNU tar on a private copy after the compiled outer digest
matches, then checks the enrolled manifest and bundled SD test tree.
This build selects one different desktop digest at compile time.
Neither binary can substitute the other profile through the environment.
The archive path never authorizes a firmware writer or device target.

### Offline UEFI tools

The [inventory](../boards/installer/inventory.c) and [writer](../boards/installer/install.c)
are independent pre-OS programs. Firmware executes one with boot services
available before seL4 starts. Neither adds a runtime PD, IRQ grant or
device mapping. The inventory uses protocol metadata and firmware text
output. Its [console probe](qualification/dec31/efi-console/) trusts
firmware to report Serial I/O protocol handles, device paths and the
current text mode. It neither configures serial ports nor identifies
which transports receive console output. An external capture is needed.
The writer can read entire exposed disks and modify an enrolled
disk. It trusts firmware, device paths, media ID consistency, readback,
flush behavior, the signed-off build host, compiler, EFI headers and
packaged bytes. A hostile device or modified executable can defeat
these checks. No Secure Boot signature, IOMMU protection or seL4 proof
is assumed here. Control distribution of the writer separately.

The independent [reader](../boards/installer/verify.c) uses the same trusted USB path parser, embedded reference records and comparison loop as the writer. It has access to firmware Block I/O protocols, including any write authority granted by firmware. Its code calls only the read method. QMP checks for writes to writable targets. The two programs can share bugs. Independent host hashes remain necessary. Read access to an entire capacity-matched disk is sensitive, so attach only dedicated lab media. No snapshots or exclusion locks protect against concurrent changes.

The exported writer accepts only an enrolled whole disk with a PCI
controller, USB device nodes and an optional logical unit. It refuses
other transports even when the enrollment matches. Firmware may place
an internal disk behind USB. A device path cannot establish enclosure,
ownership or authorization. The tag identifies a disk image and is
publicly reproducible. The [fault tests](qualification/dec21/usb-target/README.md)
build a separate program that accepts a PCI path without USB for
virtio-blk injection. Only use that fixture inside private QEMU
scratch. The fixture must never enter the output bundle.

The writer requests twelve one-second firmware stalls after printing the final status. Firmware text output and timing can fail. The message is for the operator and cannot authorize a write or attest durability. The host captures only emulated firmware displays in these tests.

The writer now rereads all body sectors after EFI FlushBlocks succeeds. It relies on firmware honoring the media ID and returning current data. A successful cached read cannot prove persistence after power loss. The header itself can tear during the final write.
The final header is reread after the second flush. A failure there or during that flush leaves the target uncertain. The [USB driver investigation](qualification/dec21/efi-flush/README.md#usb-investigation) explains why firmware status alone cannot attest a physical cache flush.

### Third receiver slot in local migration tests

The [reserved trial](qualification/receiver.md#reserved-receiver-after-import)
adds one QEMU and one private volume service to the concurrent processes
trusted by the lab controller. The controller checks distinct file
identities and process handles. Etcd admission accounts for an additional
2048 MiB board. This accounting cannot constrain host RSS, scheduler
interference or a privileged host operator. The controller retains
plaintext RAM, disk and control over both paused boards. This changes
no target PD grants or formal assurance boundary.

The [parallel spare profile](qualification/receiver.md#parallel-spare-transfer)
uses scoped host threads in the controller address space. The RAM
staging worker writes guest frames and the verification worker reads
them after import. Only the controller issues QMP and ownership commands.
Both reads depend on the same QEMU and host memory integrity. Their
agreement detects some transfer errors but cannot attest a hostile host.

The [storage loss experiment](qualification/receiver.md#storage-service-loss)
keeps fault injection and the QEMU block probe in the trusted controller.
A provider exit does not revoke the board's CPU or NIC. The controller
must reap that process separately. During optional concurrent capture,
a scoped worker reads the same frozen host RAM file by offset and
writes a private rescue file. Its readback worker and the foreground
sweep must finish before the controller can advance the cut. These
threads share the controller address space and its trust boundary.
The replay tool relies on honest local QMP, process and transaction
records. It cannot attest a remote host.

The local NBD provider trusts the controller to populate and retain
its private directory and serialize owner changes under the original
gate. [Gate and disk identity checks](qualification/dec25/storage-identity/README.md)
detect replacement visible at admission or I/O boundaries. They cannot
undo writes or fence an operator with direct filesystem access.

### Local v7 ownership readback

The controller trusts its private mTLS material, etcd quorum, etcdctl
binary and local log directory. Its two RAM observers share host memory,
the frame map and the supervisor. Agreement checks copy integrity under
these assumptions. A compromised supervisor could forge both views.
The [read transaction](qualification/receiver.md#planned-parallel-validation)
checks the earlier write against one snapshot. The subsequent TTL check
cannot prevent an administrator from replacing keys or stopping a lease.
An ambiguous post-commit failure must withhold dispatch and preserve the
decision for reconciliation. Never infer permission to restart the source
from a failed read.

For [live receiver repair](qualification/dec24/live-repair/README.md),
the rescue reader and repair pipeline are also trusted. The reader
checks an opened file while the controller inspects paused RAM. The
writer passes owned buffers to the digest worker. The controller must
join both workers and verify the restored image independently before
activation. The private copy has the same sensitivity as guest RAM.
Quorum proofs do not make a compromised local host trustworthy.

### Activation after controller replacement

The supervisor alone retains local QMP, disk and switch custody. The
disposable decision worker uses the controller's trusted etcd identity.
Neither its process boundary nor the operation revision confines a
malicious builder or administrator. [Activation retirement](qualification/controller.md#activation-timeout-procedure)
requires this supervisor to survive. A retired slot is permanently
unusable for its cut. No remote storage fence or independent failure
domain is inferred from a paused local voter.

### Retaining activation after board supervisor death

The [consumed-slot experiment](qualification/supervisor.md#consumed-activation-slots)
moves responsibility for release to a surviving trusted Linux subreaper.
It requires trustworthy process enumeration, parent-death delivery,
exclusive local disk locks, preserved source evidence, a private switch
and the original voting store. A new process checks these conditions
and compares the activation in the release transaction. The custodian
has access to credentials and local storage and must be trusted. This
test grants no recovery across loss of that custodian, host or store.

### Custody inventory after local subreaper death

The [consumed-slot replacement](qualification/custody.md#consumed-slot-after-custodian-loss)
still trusts the original publisher to report all children and media,
the local filesystem and PID namespace, the retained voters, and a
separate administration process for role rotation and receipt checks.
The digest binds bytes to the store. It cannot independently attest
the publisher's statements. The replacement checks inode identity,
exclusive locks, contents and absence of the recorded processes. Its
authority covers release and audit writes. Neither a release nor a
missing claim permits another guest start.

### Observer before custody publication

The [witness path](qualification/custody.md#witness-before-custodian-publication)
requires the outer Linux subreaper to retain the original observation
and check wait statuses. Its process also controls the private voting
fixture and administrator credentials. The observer certificate limits
the publication transaction. It provides no separate host or privilege
boundary against that process. Kernel process state, file identities,
local locks, trusted administration and continuous observation through
death remain assumptions. Neither node failure nor loss of all witnesses
is covered.

### Cold owner after witnessed custody loss

The [cold experiment](qualification/custody.md#cold-service-after-a-witnessed-release)
trusts the surviving Linux subreaper, its local boot digest, the private
scratch tree and the original three mTLS voters. One additional client
has no role during the original handoff. After release the administrator
grants it write access to owner and two workload-specific audit keys,
read access to the spare, activation, witness, source fence and release
evidence, then revokes the role after the attempt. It cannot rewrite
the original activation. The controller and recovery credentials are
not given this grant. The observer runs this client and holds the
administrator credential. It is trusted to follow the transaction
protocol. Store ACLs alone cannot force a holder of owner write access
to submit the required comparisons. File locks are advisory. A hostile
host account, arbitrary firmware changes, physical device assignment
and host loss remain outside the experiment. No PD authority changes.

### Arm local admission image

Only [admission.system](../boards/rpi5/admission.system) defines this
standalone Microkit debug configuration. No PD receives an IRQ, device
frame, guest RAM, external credential or DMA grant. Trust the build
host, firmware, loader, kernel, CapDL initializer, monitor, manager,
controller and their runtimes. The manager has child TCB authority,
fault endpoints and read-only progress mappings. Its initial suspension
relies on single-CPU startup ordering and highest application priority.
It can stop either child and can lie about state. The controller alone
can command it over an endpoint. Controller failure can strand a running
worker. No timer or distributed fencing backs this admission.

The child programs own different writable pages. Counters are untrusted
telemetry and authorize nothing. Each worker has a protected call channel
to a distinct passive service. Each service exchanges a private word
and writes one denial counter mapped read-only in the manager. They
have no management PPC. The manager holds all four child TCBs and
suspends both members of the retiring pair before publishing vacancy.
A donated scheduling context may be in flight. No attempt is made to
reclaim or reuse it. Trust service counters only for test reporting.

The [reviewed CNodes](../boards/rpi5/admission.caps) include raw slot 2
fault caps in the workers and services. Their badges select the fault
path. They cannot select the controller's PPC badge. Do not rely on a
fault message as authenticated proof of a hardware exception. A fault from
the active pair retires only that pair. The payload selects a diagnostic
message and has no influence on the retirement target. A fault from
outside the active pair indicates a startup or lifecycle violation and
disables admission. This is still a denial-of-service risk. Worker notifications to
their private services are also possible. The continuous flood covers
protected calls only. No bound on interrupt or notification interference
is established. Debug output is
shared and untrusted. A worker can forge a serial marker. Treat the
qualification transcript as evidence for these known programs only.
Suspension retains memory and capabilities. The manager permanently
retires each used slot until reboot and never resets a worker context
for another tenant. No verification result is claimed for this build.

### QEMU Arm admission port

Only the optional QEMU admission port composition gives serial_pd a
single uncached PL011 frame at 0x09040000. It has no IRQ or DMA grant.
The kernel keeps the debug UART. serial_virt forwards one sDDF queue
pair to the controller via another pair. Both PDs and the controller
are trusted for command integrity and availability. Only the controller
has a management PPC. No worker or private service maps the queues.
The local operator, socket directory, host, QEMU and firmware are
trusted. This interface has no authenticated network transport or
physical deployment approval. Do not bridge it to a shared endpoint.

In the optional Arm authority lab, the host supervisor holds all mTLS
identities and controls the private port. The Linux launcher and
guardian have process-control and scratch cleanup authority over the
local experiment. Their cleanup receipt grants no remote authority.
See [supervisor loss](qualification/dec21/arm-cleanup/README.md).

In the [operator loss cases](qualification/dec21/arm-operator/README.md)
the custodian transfers a connected UART socket and a private control
channel across exec. The child can issue arbitrary board commands on
that UART. The one-use grant disciplines trusted code and does not
constrain a compromised process. Clearing the environment and retaining
the QMP connection and store credentials in the custodian do not isolate
processes of the same UID. The supervisor, operator, host and private
filesystem are trusted. Treat operator death as uncertain execution.
Only the custodian with the actual child handle can certify local exit.

### Dedicated management guest

The [SSH management image](qualification/dec21/management/README.md)
is a separate Linux VM. Its administrator controls every byte on its
private diagnostic and control connections. Treat that principal, the
management host, QEMU, SSH server, Linux, BusyBox, image builder, key
distribution and UART wiring as trusted for management. SSH terminates
before the serial links. The UART checksum detects errors and has no
authentication value. Console text is untrusted, can be spoofed, can
contain secrets or control sequences and must never authorize a grant.
Use a separate management instance for each machine and stage. Never
connect a tenant serial console or the cluster quorum to this instance.

A [console snapshot](qualification/dec31/collector-stop/) depends on
the diagnostic collector responding over a fresh local socket before
the helper writes its header. Root can impersonate either process.
The response establishes activity during the request only. It says
nothing about target health, unread data or physical link continuity.

A [runtime restart](qualification/dec31/managed-reboot/) preserves
the independent manager and its SSH shell. Its boot ID identifies
the manager only. The target can reset its admission counters and
command sequence without changing that ID. Require an independent
power or process witness before treating a console suffix as a new
boot. A fresh sequence alone cannot exclude replay across target boots.

The [diagnostic dispatcher](qualification/dec31/arm-placement/) trusts
the host inventory, OpenSSH configuration inputs and manager root.
Authenticated management boot IDs identify managers only. The private
Arm protocol has no target boot identity. The local manager claim and
exclusive control lock do not extend to another manager, a reboot or
an administrator bypassing the helper. Loss of control can leave a
worker active. Require independent fencing before reuse.

The [Arm progress interval](qualification/dec31/arm-interval/) trusts
the dedicated Linux manager clock. It bounds elapsed time between
requests. Only the target counters establish observed progress. Root
can alter the helper or misreport timing. Optional host scheduling
samples cover the SSH operation and supply no authority or CPU grant.

The [Arm helper](qualification/dec31/control-loss/) serializes requests
and leaves a nonempty lock file on an interrupted exchange. This
requires the same trusted manager, private filesystem and single
operator path. Root can bypass the helper. Loss of the manager loses
the marker. A successful local flush cannot establish delivery to the
remote administrator. The marker supplies no cross-boot freshness.

The [Arm virt installation test](qualification/dec31/arm-installed/)
trusts the private staging directory, EFI toolchain and host filesystem.
A separate enrollment tag prevents selecting Pi media in that build.
The harness checks the held file identity and full disk digest at each
handoff. Firmware and bus identity change at reboot. This provides no
attestation against a hostile host or proof of physical persistence.

The [integrated QEMU diagnostics](qualification/dec27/integration/)
trust llvm-objcopy to remove debug information from the staged PC99
Full HD survivor module. The original developer ELF stays local. Boot
and rejection tests exercise the packaged module. Provisioning pins
the new disk and ESP separately from the cluster inputs. The EFI
rehearsal checks one reviewed kit manifest. Management profile
`compact` accepts the corresponding writer and installed disk hashes
only. This profile does not authorize a physical write or grant cluster
membership. Keep the automatic writer inside the disposable QEMU lab.

The [optional serial input](qualification/dec31/serial-input/) trusts
the Linux management host, terminal configuration, exclusive access,
private directory and the supervisor tracking the live QEMU PID. The
relay checks peer PID and effective UID on the diagnostic socket. A
reused PID or compromised local supervisor defeats that identification.
No socket bytes are forwarded back to the terminal. This confers no
seL4 authority. Serial bytes cannot establish identity or authorize
control actions. Count gaps separately when the relay exits.

The [management collector](qualification/dec26/management-capture/)
counts locally overwritten diagnostic bytes within one VM boot.
It cannot see data lost before capture or authenticate the target.
A logger failure powers down the management VM. Its offsets and
segments are volatile and writable by management root. Do not rely
on them for independent audit retention or ownership decisions.
The [snapshot command](qualification/dec26/management-snapshot/) runs
under the same SSH authority and reads only local console segments,
the offset report and the management boot ID. It has no control UART
or tenant connection of its own. Protect exported bytes as sensitive
and untrusted even after a successful transfer.

The [incremental reader](qualification/dec26/management-resume/) uses
the same full administrative SSH identity. The host trusts OpenSSH,
the provisioned host key, the management kernel and administrator,
and its private local archive directory. Boot IDs scope byte offsets
to one manager instance. They do not authenticate the target, detect
loss before the collector, or protect against forged console history.
The [bounded watch](qualification/dec27/management-watch/) reconnects
with that same administrator key for each sample. Each successful poll
can persist up to 2 MiB plus a header. Protect the archive and its
parent directory from other users for the entire collection. On the
Linux management host the reader [pins the archive directory](qualification/dec28/console-archive-pin/)
before SSH and publishes through its open descriptor using trusted
procfs. It checks directory identity again before reporting success.
This assumes trusted path selection through initial open. The operator,
root and other processes with the same UID can still read or change
frames. A rename during publication can leave a complete frame in the
original directory even when the command fails.

The [offline watch audit](qualification/dec28/console-audit/) trusts
the operator to preserve the original count and digest separately,
select the right predecessor and prevent concurrent archive changes.
The SHA-256 digest covers length-prefixed raw frames including the
predecessor. It is unkeyed. A writer controlling both files and digest
can replace the history. Matching evidence cannot establish what a
compromised manager omitted or whether a physical UART was connected.
The optional resume pin covers only the exact predecessor read. No
new target access or shell authority is granted.

Only the ARM virt runtime profile adds a second UART to the existing
admission controller. A root operator can send arbitrary frames, exhaust
the sequence space, stop a worker or disrupt console service. Its command
helper grants no extra seL4 capabilities. The x86 debug port is an
emulator observation point. No physical USB serial connection or HP
firmware redirection is established. Root can change management logs and
re-enable credentials. Keep an independent host record and terminate the
VM on loss of trust. These instruments provide no new formal assurance.

The Arm virt Linux manager can retain one [short progress diagnostic](qualification/jan01/arm-short/)
in /run/progress.short. It is visible to the trusted root operator. A
matching inspection under the armed guard returns only a failure with
counter and timing details. The diagnostic cannot confirm a job or
authorize a new exchange. It contains unencrypted manager-local data
and can be replaced by root. Preserve external observations before
destroying the manager. Never clear the guard to recover a job.

The [USB installation lab](qualification/dec31/usb-ssh/) extends only
the explicit pc-usb-lab and pi-usb-lab management roles and their
[full-size variants](qualification/dec31/usb-full/), pc-usb-full and
pi-usb-full. The Linux manager trusts libzstd to decode a bounded frame
and Linux memfd seals to preserve staged bytes after verification. The trusted
launcher creates a new regular file after consuming enrollment. QEMU
exposes that file through a synthetic USB controller to Linux root.
A failed launch can leave an unused or partial scratch file. The operator
can bypass the writer from the administrative shell. Digest checks and
confirmation guard against mistakes by a trusted operator. They do not
constrain that principal. The host controls QEMU, input provenance,
SSH pin distribution and storage. No additional device authority reaches
a seL4 protection domain. The other management roles remain diskless.

The [management launcher](../xtask/src/bin/agentos-management.rs)
consumes one local enrollment before starting the service VM.
Linux seals private copies of the management kernel and initrd before
hash verification. QEMU opens those copies through inherited descriptors.
The [boot substitution test](qualification/dec25/management-seal/README.md)
covers a local rewrite during exec. The copies contain credentials
and stay accessible to the trusted emulator for its lifetime.
The service host, image builder, output directory and filesystem
are trusted through launch. File hashes check consistency with the
build record. Anyone able to rewrite that record, restore a snapshot
or run QEMU directly can bypass it. Existing shells retain root
authority until terminated. See the [SSH replay tests](qualification/dec25/management-replay/README.md).

### Host-managed installed enrollment

In the [membership harness](../xtask/src/qualification/quorum/membership/enrollment.rs)
the root operator authorizes each reviewed private disk after preparation.
The authorization covers the board name, client certificate digest, disk
digest and, for ARM virt, U-Boot digest. The controller can read the
enrollment prefix. The PC and ARM clients and controller cannot rewrite
it. The controller compares the record in the same etcd transaction
that consumes the proposal and creates the active incarnation. Withdrawal
prevents subsequent admission. It cannot stop a running CPU or release
a writer. Use the existing retirement and fencing protocol for those.

The operator and controller are separate mTLS principals in one trusted
Linux supervisor. Root can change the policy. The controller retains
direct write access under nodes/ and can bypass the transaction if
compromised. The host controls QEMU, the file paths and the lab CA.
Trust private staging against substitution between measurement and boot.
This is a host assertion about a launch, with no hardware attestation,
physical node identity or embedded private key.

### Cold installed launchers

[Independent launcher lab](qualification/dec23/cold/README.md) uses
a trusted operator with the etcd root credential, issuer inventory,
reviewed private images, test fixtures and local process custody.
In the [portable admission build](qualification/dec26/portable-cold/),
the same binary also serves the cold launcher and fence operator from
delegated stdin requests. These internal roles run with the invoking
user's authority. The suite allowlist and disk pins constrain test inputs
and do not authenticate local users. Keep the extraction and credentials
private. The legacy package excludes both roles.
Three mTLS voters hold the durable membership state. Each certificate is
an explicitly trusted end entity. The launcher receives the current
controller, PC and ARM client credentials and server trust bundle in a
new private directory. It receives no operator signing key. Linux
Landlock and the namespace filter apply before credentials are used.
The launcher tests read denial on the operator and voter tree. Its
scratch, emulator and own logs are within its authority. It can use
network sockets and read host runtime files. This is a trusted host
service, unsuitable as an untrusted agent sandbox.

Only the operator publishes a leased grant under enrollment/. An
acquisition transaction must match the exact grant, two enrollment
values and revisions, approved predecessors, empty owner and unused
nonce. It creates durable ownership and a replay marker together.
Expiry limits acquisition. It never proves process death. An uncertain
transaction requires a quorum read before recovery. The controller has
write access to nodes/ and is trusted to enforce these comparisons and
wait for local emulator exit. The controller can corrupt nodes/ if
compromised. Only etcd root may write fences/cold/. After a live
launcher crash the fencing operator must verify both adopted process
exits before publishing the owner and pair under that prefix. A new
operator can consume that record once. Both operators are trusted
Linux processes under a surviving test harness that holds the original
keys. Recovery trusts quorum durability, operator integrity and no
rollback of the voter data. Before publication a surviving Linux
subreaper can supply independent fencing by verifying ancestry and
collecting all three adopted exit statuses.
Without a witness, block dispatch. This authority does not extend to
remote hosts or storage.

### Intel installed-root qualification

The Linux build host, SDK, QEMU, firmware and guest image preparation
tools are trusted. The [disk tests](qualification/dec23/guest-disk/README.md)
use fresh regular files. The guest can overwrite every byte on its
writable copy. A random guard prevents the normal test command from
mistaking another disk for its disposable target. It has no enforcement
role against hostile guest code. The guest cannot be trusted to report
its own integrity. The host independently compares every byte of the
disk challenge. That comparison does not apply to installed OS roots
which legitimately modify files and journal state.

Rocky installation uses a separate offline QEMU machine. Treat image
parsing, journal recovery and server-key extraction as privileged
operations. Only operate on private lab outputs. Never mount a guest
filesystem on the host. Session keys, when used, authorize root inside
the disposable guest only. Keep the emulator, port forwarding and
private evidence directory isolated. The login probe stops QEMU
abruptly. Replay the journal on a fresh inspection copy before reading
the first boot's host key. Trust the local first boot to generate it.

The Linux NixOS builder imports the reviewed ISO store in a private
Bubblewrap namespace. Its build step has network access for binary
cache retrieval and uses no host Nix daemon. Nix's internal build
sandbox is disabled within that namespace. Trust the pinned expression
archive, bootstrap store and dependencies for code execution. Signing
and copying run without network access. Local signatures support the
ephemeral store transfer and confer no release trust. Keep the signing
key in run scratch. No signing key enters the installed disk.

The NixOS session uses a fresh builder-provisioned guest host key
because the first abrupt stop can leave generated keys empty. Use the
public half pinned before launch for each login. Raw disks contain
private guest host keys. The Rocky session transfers only two pinned
RPMs from private scratch over the authenticated channel. Verify package
signatures in the guest. Neither test grants authority on the separate
management guest. Guest-reported identifiers provide functional
evidence within these tests and cannot attest hostile kernel state.

For x86 dual-media test boards, root retains a dedicated notification
and mints the virtio block driver a write-only cap at slot 48 with
badge 1. Only this driver can report initialization of both queues.
The notification conveys no data, device frames or guest permissions.
Root waits for it before receiving the firmware proof. A broken driver
can stall qualification until the external timeout. Secondary disk
contents remain private to the test environment. The PCI S5 report
reuses the existing VMM endpoint and grants no power-management port
authority over the host. See [PCI](qualification/pci.md).

### Live-source resource fencing lab

The [split resource lab](qualification/dec24/resource-fence/README.md)
uses independent Linux management VMs. It changes no seL4 device or IPC
authority. The storage VM alone owns the writable disk and determines
the next sector. The publication VM alone owns the external listener.
Both trust the per-link OpenSSL peer configuration, ordered local
control loop, grant and withdrawal code, Linux drivers and guest root.
The writer reports the sequence after storage sync. An authorized
malicious writer could misrepresent progress to the publisher. The
offline disk check is independent. Old requests receive no new epoch
data. Service denial or a compromised custodian can defeat progress.

The host controls QEMU, admin SSH, image provisioning, voter processes
and initial key generation. Removal of staging files does not establish
secure erasure. A malicious host could copy keys or restore old state.
The separate loopback observer has no provisioned role credentials but
runs under the same host user. Only the test supervisor stops itself.
During promotion the observer can release one preconfigured arbiter
command through a private socket. It cannot select an owner or epoch.
Its observer holds a pidfd to resume that process. Never direct these
experiments at real machines or reuse lab storage for recovery.

### Resource launcher death lab

Only the nested loss test lets its voter, QEMU and four pre-armed SSH
processes survive their direct parent. A Linux subreaper outside that
parent and the normal cleanup guardian remain trusted. After a confirmed
SIGKILL the subreaper checks the adopted process set and sends one byte
to the pending arbiter SSH client. It holds no assigned voter identity.
Its Unix account can read the staging directory, including privileged
keys. It uses root SSH to read the two counters. Compromise of this
account voids the experiment. No tenant or production service may
access its socket, management ports or scratch. See the
[launcher death trial](qualification/dec24/launcher-loss/README.md).

### Test-only scheduler attribution

The [two-endpoint diagnostic](qualification/dec24/trace-service-budget/README.md) also matches the serial TCB. In the extended mode it checks reply transfer identities and reads the caller clock registers at a fixed instruction in the lab image. It retains relative intervals and counts only. Recheck the guest and kernel disassembly before changing the image.

The [syscall budget probe](qualification/dec24/trace-budget/README.md) runs inside a disposable single-vCPU Arm emulator. It matches the requester TCB and scheduling context locally, reads selected registers at pinned kernel instructions and exports refill amounts, consumed ticks and event counts. These scheduling data are privileged. Keep them outside tenant logs. No guest receives new capabilities.

The [FPU observer](qualification/dec24/trace-gpr/README.md) classifies the local owner argument by role within marked windows. Its kernel and QEMU header hashes are pinned. The observer and experimental TCB flags remain confined to private QEMU builds.

The [identity probe](qualification/dec24/trace-identity/README.md)
reads two general-purpose registers at specific kernel instructions
inside one private QEMU instance. The plugin can see all guest memory
and has the host process's authority. It must stay outside deployment
images. Markers and sampled identities are experimental diagnostics.
Never load this probe with untrusted or sensitive workloads. Disable
core dumps for the process. Never export register contents or core files.

The [PL011 stall checks](qualification/dec24/trace-uart/README.md) keep the existing single driver, client badges and shared page. The log-ring test image alone injects a full flag after a two-byte prefix. Register accesses must return. The polling limit bounds work per write, with no hard guarantee on scheduling delay, RX traffic or hardware delivery.
The default Arm serial PD now gets 5 ms per 500 ms with unchanged priority, refill storage and one-percent CPU share. This halves the maximum burst. Explicit receiver groups and trace pressure configurations retain their original service reservations. In the [ordinary child test](qualification/dec25/trace-ordinary/README.md), the requester receives 2.5 ms per 250 ms with unchanged priority, share and refill capacity. Root counts both contexts only after successful scheduling configuration and binding. This establishes the configured parameters. It cannot guarantee a response deadline.

The [batch diagnostic](qualification/dec24/trace-dual/README.md) uses the same trusted host observer with increased host event storage and no additional guest authority.

The [release queue probe](qualification/dec24/trace-wait/README.md)
uses the same private test boundary. It matches identities locally
and exports only roles, event order and relative host times. The
requester receives no kernel objects or scheduling privileges. The
probe trusts the pinned kernel, marker instructions and host clock.

The [direct signal observer](qualification/dec24/trace-signal/README.md) shares the release queue probe trust boundary. The alternate image allocates eight times the scheduling context storage for selected roles. Neither experiment adds a guest endpoint or grants scheduling control to the requester.

The [short write trial](qualification/dec24/trace-short/README.md) adds a public label to the PL011 endpoint in a disposable image only. The driver accepts two words, checks count and slot width, then reuses the same authenticated badge and open-slot checks. The log collector must validate the three-word reply. No capability changes.

The [pressure profile check](qualification/dec24/trace-asym/README.md) counts bindings only in the child-spawn batch and paired images. It trusts the root task, serial service and capture path. The receipt records successful configuration and binding, without authenticating logs or proving CPU usage.

The Arm PL011 endpoint accepts messages from holders of send authority.
Do not assume a client uses Call merely because the protocol expects a
reply. In the [IRQ binding trial](qualification/dec31/trace-deep-irq/)
a valid one-way Send returned but the following STATUS transaction
failed to reach its return marker before the 60-second test timeout.
Both active scheduling controls completed. Keep the separate active
serial context. Any caller-funded replacement needs a progress argument
and tests for non-donating clients, exhausted budgets and IRQ recovery.
This result concerns the experimental notification binding on Arm virt.

The [contiguous pressure profile](qualification/dec24/trace-adjacent/README.md) runs both segments of one mode before switching modes. Elapsed windows remain private to the test requester until serial reporting. The test adds no authority and trusts the producer, collector, counter and serial path like the original paired profile.

The [status transport trial](qualification/dec24/trace-register/README.md) retains the serial driver scheduling context and badge checks. Only lab images add a public request label. The private observer runs with QEMU process authority and records kernel code locations. Windows spanning additional calls cannot establish individual attribution.

### Guest I/O fencing experiment

The [guest trial](qualification/dec24/guest-fence/README.md) trusts the
Linux host, QEMU, its private NBD and HTTP streams and the worker
bridges in tools/management/guest_io.h to bind each board to the right
lane. The two resource VMs enforce ownership independently. Linux root
or access to the Unix sockets could impersonate a board. Keep these
streams private to the experiment. The observer retains console and
administrative authority across service launcher loss. No new agentOS
PD receives device authority.

### Remote resources during Arm migration

The [live resource experiment](qualification/dec24/live-fence/README.md)
adds the local nbdkit write-through plugin, libnbd client, Ethernet
relays and preconnected SSH sessions to the guest fencing lab's TCB.
The Linux test host owns private channels and local read replicas.
One dedicated worker pair and one raw volume start from scratch per
trial. Admission binds each worker identity to one role. No network
object conveys seL4 authority. The storage and publication VMs
independently verify the active credential on each operation and
withdraw it before posting their proofs. The local migration controller
still has to verify state, revoke the source and authorize its target.
The [precommit quarantine trial](qualification/dec26/quarantine/) also
trusts a host validator principal. Its only writable etcd key is
validation/2. After both seals it records the local decision for the
resource instance, service port and epoch. The local signal is a file
in the private per-run directory. The arbiter, destination start and
both resource grants require a first-version ready decision. A missing
or quarantined decision keeps both resources sealed. In the
[credential retirement trial](qualification/dec27/validator-retirement/)
the host revokes the validator role after recording the decision. Before
advancing it requires denied put and delete operations, then a linearizable
read of the original unleased key at its transaction's creation and
modification revision. Version one alone cannot detect recreation. The
validator remains trusted until revocation. A compromised supervisor,
arbiter or root administrator can bypass the host sequencing checks.
Loss before retirement requires independent review of credential state
and the original decision. A missing reply is never permission to retry.
The [live release protocol](qualification/dec27/validation-release/)
also requires a separate first-version ready record at release/2 in
the arbiter, Beta start and both service grant transactions. Only
the existing root operator can publish it. The host checks the original
validation revision, seals, owner, start and intent and requires no
successor start, grants or release in the publication transaction.
An injected arbiter loss before credential retirement selects quarantine
even with a ready proposal. The trusted host and quorum must survive.
The operator remains capable of bypassing these checks. Use matching
management images and a fresh private quorum for each trial.
The [offline reader](qualification/dec27/release-receipts/) checks
validation and release put replies against the logged quorum and
revisions. The responses omit the written key and value. A trusted
operator must preserve the event log and the original transaction
outputs together. Replay cannot authenticate a rewritten archive.
The two quorums can disagree after a crash. Failures can leave zero
running guests or a remote writer grant without a running guest.
In the [post-grant retirement trial](qualification/dec26/grant-retirement/)
the trusted lab supervisor withholds guest release and requests closure
over each existing administrative SSH channel. Each service can retire
its own grant using its existing etcd role. Neither service can retire
the other. The role permits more writes than the protocol uses. Trust
the services and root to preserve both records. The two closures are
separate operations. An unreachable service remains uncertain.
For a [partial handoff](qualification/dec26/partial-grants/), an
inactive service can also consume the empty grant slot to cancel a
delayed request. The service orders cancellation and grant requests in
one loop. This depends on the service retaining exclusive control of
its own data path and on its quorum key remaining intact. A cancellation
cannot prove that a different service has closed.
The [arbiter exit check](qualification/dec26/arbiter-exit/) observes
the supervisor's direct QEMU child after both grant acknowledgements.
An exit withholds local release and initiates containment. A running
process gives no evidence of guest health, connectivity or ownership.
The check and release are separate operations. A later exit can still
coincide with guest dispatch. Recovery requires reachable resources
and a surviving trusted supervisor.
During [grant confirmation](qualification/dec26/missing-grants/), a
successful SSH exit alone cannot authorize dispatch. A lost or invalid
reply from either resource withholds the release marker. After the
paired grant attempt the supervisor tries to close both services using
new authenticated connections. Closure can race a delayed grant. The
service loop orders the two requests and the quorum preserves the
terminal grant or cancellation record. Until both closures and readbacks
succeed, treat both resources as uncertain. No timeout proves withdrawal.
The [closure reconciliation lab](qualification/dec26/closure-partition/)
can lose a reply after the service commits or lose management access
before the service receives a command. It checks both grants in a
read-only etcd transaction under the existing trusted operator identity.
It still needs authenticated service status and the services' own
conditional transitions. These observations occur at different times.
The [carrier-loss trials](qualification/dec26/carrier-loss/) add a
local stop to the live lab. Each storage and publication service
trusts its Linux kernel, sysfs and the fixed eth0 management mapping.
It checks carrier and the down counter on admission. A reported loss
or read failure inhibits both data lanes for that process lifetime.
The service retains the recorded epoch for conditional retirement.
An effective epoch of zero alone cannot establish retirement.
An in-flight operation may finish. The [SSH watch](qualification/dec27/live-watch/)
also requires a fresh round trip through a dedicated host-key-pinned
management session for each live resource. The trusted VM helper
generates one random challenge at a time. Its local root control
socket reports the challenge's start on Linux CLOCK_BOOTTIME only
after an exact echo. A gap of two seconds latches denial at the next
check even if carrier stays up and the delayed reply arrives first.
Authority can remain usable inside that window. The clock, helper,
OpenSSH client, echo pipe and local administration remain trusted.
The [separate voter watch](qualification/dec27/live-voter-watch/)
adds an independent pinned SSH connection forwarding only the
resource's linearizable owner reads. Its helper uses the same
resource credentials and credits the start of each successful read.
Both watches must report before grants. During handoff, a gap
of two seconds on either path latches local denial at the next
check. Progress inside the window and completion of in-flight
operations remain possible.

[After leader loss](qualification/dec27/live-election-contact/), both
resources must show effective epoch one and a voter read started after
the local admission query. The query reports peak sampled voter age
and cannot refresh either watch. An inhibited resource blocks guest
launch. The disposable live lab uses 50 ms heartbeats and a 500 ms
election timeout on all three loopback voters. Control runs retain
100 ms and 1000 ms. This setting applies only to the outer lab.
Physical deployments need independent network and storage latency
measurements. A shorter election timeout can increase leader churn.
The [source gateway check](qualification/dec28/relay-match/) keeps
ICMP identifiers and sequence numbers for up to three approved requests
within one source relay. It reports the first outbound request and
first matching reply after forwarding. The controller requires both
and guest console completion before starting withdrawal. Only the
direction and match result leave the relay through this diagnostic.
These are trusted lab observations. Echo fields are guest controlled
and provide no independent authentication or delivery guarantee.

Only after guest replay may the
trusted host request [paired readiness](qualification/dec27/live-pair-settlement/).
Each service needs effective epoch two and accepted guest traffic.
Its transaction compares owner, start, validation and both live
grants before writing its own instance and port to `settle/<role>/2`
at version zero. The peer gains read access to this record and the
epoch-two grant. Each service separately checks both version-one
records and repeats the grant and authority checks before settlement.
The checks trust both resource daemons, their root administrators
and etcd. A role with write permission can rewrite its own key.
The records describe readiness at observation time. They cannot
establish that both services will confirm or remain reachable.
To continue after voter contact expires, a settled service also
requires [fresh peer contact](qualification/dec27/live-peer-contact/).
The host connects two dedicated pinned SSH sessions with pipes.
Each root helper challenges the other with 16 random bytes. After
receiving the challenge it reads its own daemon's confirmation
state. Both sides must report effective epoch two and local settlement
with the same management instance and port and opposite roles.
The helper credits the start of the exchange on its local clock.
Only one challenge per direction can be outstanding. The trusted
host terminates both SSH sessions and could forge responses.
No voter credential or resource command crosses this channel.

If both voter and peer contact are at least two seconds old,
the next authority check latches denial. A late peer reply cannot
reverse the latch. Carrier and management echo remain mandatory
throughout. Local settlement and peer freshness are volatile.
Different clocks and delivery delays permit asymmetric progress
inside the detection window. Peer contact cannot grant an epoch,
retire a grant or prove the peer's current state at a later time.
A partial response provides no proof about the other service.
Never grant a replacement based on voter loss or a missing reply.
The read demonstrates recent contact via the watch path only. It
cannot establish continuing ownership or reachability of a different
transaction connection. The helper, etcdctl, clock and provisioned
cluster are trusted. VM suspension can stop the guest clock.
Expiration never grants a replacement permission to run.
Keep the workload quarantined through any disagreement or
unreachable resource. The latch is process-local. In the
[replacement lab](qualification/dec27/live-replace/) every successor
starts inhibited and can only retire a matching grant. A trusted
management VM preserves the resource identity and an exclusive file
lock in /run across daemon lifetimes. The lock is released at process
exit. Only the quorum records grant history. The operator must
verify the grant transition there and keep the guest stopped.
The test restores Alpha's SSH route solely for negative probes with
its original identity. It trusts the local root account, pidfds,
filesystem, VM lifetime and exclusive device ownership.
The [management reset lab](qualification/dec27/live-reboot/) also
resets one resource VM inside its original QEMU process. Empty /run
alone cannot establish a fresh identity. The resource checks the
surviving quorum over authenticated tunnels before creating the file.
Recovery checks the owner, validation port and grant history and
starts inhibited even if the grant still appears live. This assumes
continuous quorum history, trusted provisioning, exclusive host
device custody and no rollback. Host loss, restoring snapshots and
compromise of the supervisor remain outside this boundary.
A privileged host can forge the local release indication, inspect
traffic and change VM state. No tenant receives that access, and no
formal assurance is claimed for these services or the configuration.

## Hosted compute validation

The [six-board reservation issuer](qualification/dec31/cm5-atomic/) is
a trusted host-side writer. Its authority covers job records, board and
tenant holds and the seven grants. A separate inventory administrator
controls board-to-leaf mappings and quotas. A fencing principal records
external exclusion. The quorum authenticates these writers and serializes
conditional updates. RBAC alone cannot force an authorized grant writer
to use a transaction, or prove that a fence assertion is true. This path
requires intact quorum history, unique inventory identities and no
competing legacy grant writers. No seL4 authority or DMA policy changes.

The [confirmed restart](qualification/dec31/cm5-handoff/) also trusts
the issuer to authenticate the imported checkpoint and maintain source
exclusion. Its digest is bound into the new allocation ID. Participants
verify existing v4 grants and do not read this ID or attest the import.
The old fence cannot retire the replacements.
The [repeated transfer](qualification/dec31/cm5-repeat/) requires the
issuer to retain the ordered checkpoint history and the coordinator to
retain its policy floor. Each new allocation binds the prior allocation
ID. All previous processes and writable resources must remain excluded.
The quorum cannot independently establish either the checkpoint contents
or the continued effectiveness of a prior fence.
The [interrupted recovery](qualification/dec31/cm5-partial/) additionally
trusts the issuer to establish no progress and to retain every consumed
start. A version-zero key cannot distinguish non-use from deletion.
The transaction checks the exact worker set and binds it into the next
allocation. It cannot establish process death or revoke device access.

The [membership tests](qualification/dec26/cm5-members/) rely on the
job CA, OpenSSL, Linux credential isolation and the coordinator's private
checkpoint directory. A CA-authorized client can claim its role first
on a fresh job. Credential continuity prevents substitution under the
same DNS name after enrollment. It cannot prevent a holder of a copied
key and certificate from using that role. A directory writer can replace
the roster and tiles. Treat the job owner as trusted. No new device
authority or kernel verification follows from this check.

For [tile storage failures](qualification/dec28/cm5-checkpoint-limit/),
the hosted checkpoint coordinator ignores SIGXFSZ so a file size limit
can return EFBIG. The limit remains in force. A failed tile write,
sync, link or close stops acceptance before credit and triggers a
best-effort TLS close on connected workers. An anonymous inode is
discarded on failure before linking. Failure after linking can leave
a complete file visible with uncertain durability. Preserve the job,
roster, policy history and original external job ID for recovery.

For [tile restore failures](qualification/dec28/cm5-restore-abort/),
an unreadable or invalid record stops the map before any restored credit
or new dispatch. The coordinator discards its private staging buffer and
attempts TLS shutdown on all connected workers. Missing records remain
pending work. The host filesystem and policy store remain trusted.
Shutdown delivery, storage availability and rollback protection are
outside this check.

During new enrollment, a failed local job claim, revocation record write
or roster publication also triggers a best-effort close. A coordinator
that cannot persist a newer authenticated revision during work must
[end the session](qualification/dec28/cm5-policy-write/) because its
in-memory floor may already exceed the durable one. The abstract socket protects one
Linux network namespace only. Workers may already have consumed start
grants before the conflict. A losing coordinator cannot release the
winner's claim by closing its own socket.

The [hosted tile completion check](qualification/dec29/cm5-completion/)
assumes a trusted executable, callbacks and driver libraries. A new local
shared work page belongs to one child and its supervisor. The supervisor
checks the range before staging input and requires both a timely zero
exit and the child's final release store before accepting success.
A compromised child could forge this store. Result verification and
independent admission policy remain necessary. No new remote authority
or native device mapping follows.

The [Linux probe and tile launcher](qualification/dec31/cm5-streams/)
replaces descriptors 0 and 1 with a checked null device after installing
the work page and optional board claim. It trusts the local device
namespace. Descriptor 2 remains a diagnostic channel. Keep it separate
from inputs and results. Trusted callbacks and libraries can still
access the supervisor account's other resources.

The Linux [CM5 board reservation](qualification/dec29/cm5-claim-owner/)
is separate from the job claim. The trusted single supervisor checks
its process ID, socket cookie and latest local readiness before
hardware dispatch. It must serialize access to its descriptor table
through fork. The cookie identifies a kernel socket and carries no
remote authority. The supervisor and its descendants share one PID
and network namespace. A forked child can delay release by retaining
a reference. Malicious local code, PID reuse across surviving
descendants, namespace changes, physical device admission and DMA
containment remain outside this cooperative check.

At [collection](qualification/dec31/cm5-collect/), a timely complete
hardware probe or tile must still have the supervisor's board claim.
Hardware and Vulkan tiles also depend on the original local readiness
generation. The supervisor serializes readiness, launch and collection.
These checks do not detect transient replacement restored before reap,
revoke a submitted operation or provide distributed fencing. The
generation is private to one process. It carries no network authority.

The [credential lifetime checks](qualification/dec26/cm5-expiry/) also
trust the system wall clock on every Linux participant. Clock rollback
can extend authority. These checks cannot recall a submitted device
operation. With [CM5_CRL](qualification/dec26/cm5-revoke/) the Linux
supervisors additionally trust the direct issuer, signed full list,
local filesystem and management delivery of updates. A stale host may
accept an unexpired list until its next update deadline. An operator
who can roll back both a checkpoint directory and the list can undo
local rollback protection. Policy file reads and checkpoint syncs can
block the event loop. At a [TLS session boundary](qualification/dec28/cm5-policy-expiry/)
the supervisor checks credential dates again after signed policy
processing. This cannot prevent expiry immediately after the check.
No kernel capability is minted or withdrawn by
these credential checks.

The hosted TLS coordinator [stages a complete map](qualification/dec28/cm5-publication/)
until the final certificate and policy check. Fresh maps use the retained
chains of all contributors. Maps containing restored tiles require the
whole roster. The coordinator, its process memory, verifier callback and
checkpoint storage remain trusted. Approval precedes a synchronous copy.
It cannot fence other machines or retract previously persisted tiles.
On denial at publication, restore authorization or policy distribution,
the coordinator attempts one nonblocking TLS shutdown per connected
peer before exiting. The [mixed guest withdrawal tests](qualification/dec28/cm5-withdraw-publication/)
check both sides of the first publication. Stream closure gives no
proof of remote termination or delivery of the new list to a worker.
During work, the coordinator rechecks the peer after verifying a tile
and before accepting it. [Active withdrawal tests](qualification/dec29/cm5-withdraw-acceptance/)
cover the gap on CPU and software Vulkan. A failed session check
attempts the same shutdown. A peer leaves the shutdown list before
its TLS handle is freed, including between individual finish messages.
One peer may already have finished when another is denied.
The native Ethernet gateway [refreshes authority after signing](qualification/dec29/cm5-terminal/)
before writing END or RETIRE on the private QEMU stream. It keeps
the original deadline. This check relies on the host's policy files,
clock, gateway and socket routing. A policy change between the check
and the write cannot recall a command. The TLS send path can deny
confirmation even when the board has already finished. Preserve the
unconfirmed slot until the launcher establishes teardown independently.
The test-only malformed frames have no dispatch authority and rely on
the board rejecting them.

The [mixed fleet restart lab](qualification/dec29/cm5-fleet-restart/)
trusts the local supervisor to kill and reap disposable QEMU processes,
the issuer to provision fresh epochs only after fencing, and the same
host filesystem to retain the roster, tiles and policy floor. A spent
start prevents reuse of that grant. It cannot stop an already running
owner or establish that a remote machine has failed.

The [offline checkpoint tool](qualification/dec29/cm5-checkpoint-stream/)
has read access to job results and write access to a private destination.
It trusts stable operator-controlled paths and cooperating local writers.
The export lock covers the source snapshot only. The operator must fence
all copies, protect confidentiality, authenticate the current job digest
independently, and preserve the authoritative revocation floor. Import
validates framing, roster checksum, job and digest. The coordinator
still validates tile checksums and the execution profile. The format
has no fields for launch permits, credentials or policy state. A malicious
source can disclose data through payloads or omit work.

The [SSH delivery test](qualification/dec29/cm5-ssh/) adds OpenSSH,
the receiver account, its login shell and trusted forced command to
the data transfer boundary. The remote key holder supplies only bytes
and a fixed request name. The receiver chooses the job, profile, digest
and destination independently. File ownership and authentication rely
on the Linux hosts. A valid receipt is an authenticated channel response.
It confers no grant and cannot establish exclusive ownership. A malicious host
can forge its own receipt. The loopback test shares one administrator,
including credential creation and both storage endpoints.
The same key can [verify a fenced copy](qualification/dec29/cm5-reconcile/)
using an empty request. This reveals whether the configured job matches
its fixed digest and can briefly contend for its export lock. Each check
reads at most one bounded checkpoint. Protect the account against repeated
requests and revoke access before regrant. A match describes current data
only. It cannot prove durable storage or authorize restart.

The [recovery command](qualification/dec29/cm5-sync/) grants a separate
key the ability to request synchronous writeback of one pinned job.
It holds the checkpoint lock through validation and all sync calls.
Its file descriptors and I/O can temporarily block other work. The
operator must fence all writers, protect every path ancestor and limit
access to the recovery window. Trust the host filesystem and device
to implement sync correctly. A successful response grants no execution
authority and cannot rule out prior storage errors.

The [v4 transfer profile](qualification/dec29/cm5-confirm-transfer/)
requires explicit operator selection on export and import. The header
and roster checksum domain must match the selection. The stream carries
no completion evidence. Even a fully restored job needs a new challenge
and response from each worker in the replacement epoch. A missing
response leaves that slot unconfirmed. The test-only coordinator pause
requires CM5_NATIVE_RESTART_TEST and is excluded from normal builds.

The [six-map native format](qualification/dec29/cm5-native-transfer/)
uses the same v4 roster with a distinct stream tag and tile layout.
The trusted supervisor selects the workload independently of the roster.
The Linux transfer process handles saved results only. It has no role
in seL4 capability distribution, link key provisioning or board fencing.
Restoring a full set still requires fresh signed retirement responses
from parked boards.

The [pinned gateway profile](qualification/dec29/cm5-native-lists/)
requires v4 completion, policy synchronization and a policy selector
before consulting the start transaction. It pins the operator and
previously delivered signed lists independently. The coordinator
pins its outgoing list. These checks depend on trusted issuance,
fresh policy history and an externally enforced executable selection.
They do not protect against a hostile Linux supervisor or credential
rollback to a different gateway. The host still sees job data, link
credentials and first-packet captures. The crash-enabled coordinator
is a test executable. Board authority and DMA assumptions are unchanged.

The [version 3 pool protocol](qualification/dec26/cm5-sync/) gives the
coordinator authority to deliver an additional signed list to each
connected worker before a map. It has no file-write authority on the
worker. Both local and received policy must permit work. A worker
acknowledgement binds a slot, map and digest to its TLS session. It
does not attest to execution. Delivery can be withheld. By default
workers lose the received list on restart. With [CM5_CRL_STATE](qualification/dec26/cm5-state/)
the worker can persist two verified signed lists in a private directory
and a valid delivery can trigger a write there. This adds trust in the
service environment, storage, locking, clock and exclusive operator
control of the path. Restoring old files or omitting the variable can
undo rollback protection. Operators own freshness and offline recovery.
Synchronous writes can stall the worker or prevent acknowledgement.
The [local worker claim](qualification/dec28/cm5-worker-claim/) relies
on Linux abstract socket binding in one network namespace. Its name
exposes a certificate fingerprint to local socket inspection. A process
in that namespace can reserve the name first and deny service. The
socket never listens or authenticates a worker. Only updated supervisors
with persistence enabled take the claim. Another host, namespace or
leaf certificate can bypass this local exclusion.

The [worker command clock](qualification/dec28/cm5-command-clock/)
uses the local monotonic clock after reading the first plaintext byte.
It does not measure time buffered in TCP or TLS, delay before that
read, or the coordinator's remaining budget. Expiration closes the
stream at the next check. The worker cannot retract a device command
already sent or stop an in-flight callback through this check.

The [combined admission tests](qualification/dec27/cm5-combined/)
use a separate policy directory for the coordinator and each worker.
The coordinator trusts the issuer, the etcd quorum and its history,
etcdctl, its own credential directory and the sole authorized writer
of each start key. The roster name and checksum domain distinguish
local and synchronized list delivery before the coordinator requests
a start. Quorum admission limits cooperative starts per epoch. It
cannot stop an old owner. Fence all old processes and device access
before regrant. Neither a timeout nor a worker acknowledgement proves
fencing. The Linux quorum test and Arm cold boots are separate labs.

The [coordinator policy grant](qualification/dec29/cm5-start-policy/)
adds a startup comparison against a digest selected by the trusted
issuer. The coordinator derives it from its locally authenticated DER
snapshot. Grant equality and creation of the start record share one
etcd transaction. This checks a particular signed list even when both
local policy inputs have been rolled back. It depends on fresh issuer
state and retained quorum history. It cannot detect rollback of those
authorities, guarantee a current list after startup, or constrain a
hostile coordinator holding the credentials. Local policy persistence
precedes admission and can advance even on an unsuccessful attempt.
Worker grants and device authority are unchanged.

The [scoped worker extension](qualification/dec29/cm5-worker-lists/)
optionally binds both locally authenticated list digests to a single
worker start. The issuer must independently know the expected operator
and delivered bytes. An older but internally consistent restored pair
cannot satisfy a different digest pair in the quorum. The name of a
list or its revision alone cannot select the grant. This decision
covers the startup snapshots only. It neither authenticates the
worker binary to the quorum nor protects a compromised supervisor's
credentials. Ordinary per-map policy checks and fencing still apply.

The [worker grant profile](qualification/dec28/cm5-worker-permit/)
extends this trust to each persistent worker, its enrollment marker,
launcher, private etcd client credentials and client binary. A worker
role can read its grant and write its exact start key. etcd read/write
permission includes deletion. A hostile supervisor can erase its own
record or ignore the profile. The issuer must retain trustworthy history,
scope each role separately and prevent rollback. Supervisor death or
client timeout can leave a consumed start. A grant authorizes one
supervisor launch under a leaf certificate across cooperating clients.
It does not bind a particular job, attest a device or revoke running
work. Membership and map policy checks still apply.

The [v2 worker marker](qualification/dec28/cm5-bind/) adds the
coordinator leaf fingerprint to the issuer comparison and worker TLS
verification. A valid certificate under the same CA and role cannot
substitute for the enrolled leaf. The launcher must enforce v2 and
protect the policy directory. The pin cannot distinguish processes
sharing that certificate and key, restrict the coordinator to a single
job, or contain a compromised supervisor with direct credential access.

The [worker race harness](qualification/dec28/cm5-worker-race/)
deliberately makes two copies of a disposable identity. Its test TCB
includes the host, KVM, QEMU, guest Linux kernels, initramfs builder,
guest PID 1, TCP relays, issuer, voters and pool binaries. The relays
see timing, endpoints and encrypted bytes and can stall either client.
The guests receive their worker key and a scoped etcd client key.
They receive no issuer, voter or coordinator private keys. The harness
trusts serial logs and checks the start record independently through
the lab administrator. This tests cooperative admission across separate
kernel instances. It provides no evidence of hostile guest containment
or physical device isolation.

The [six-guest variant](qualification/dec28/cm5-worker-fleet/) adds
the ARM cross toolchain, sysroot, native ARM etcd client and QEMU TCG
to those dependencies. ARM certificate checks rely on a timestamp
supplied by the trusted initramfs builder. Binary pins rely on
cooperative worker reporting. A hostile guest can lie about its
binary or copy credentials. The single host can inspect every key.

The [v3 mixed fleet](qualification/dec28/cm5-fleet-scope/) also trusts
the issuer to choose consistent job IDs, epochs and certificate pins.
The worker and coordinator consume separate starts. A profile mismatch
can spend a start. In the [bound Linux worker](qualification/dec28/cm5-fleet-ready/),
scope agreement and the first signed policy precede the local compute
probe. Session validity is checked again before acknowledgement.
This process ordering assumes a trusted launcher and worker. It cannot establish physical
GPU identity, correct execution or fencing. The linked
[workload profile](qualification/dec28/cm5-fleet-limits/) bounds the
Linux supervisor's requests by map, tile, stage and input format.
The [stencil validator](qualification/dec28/cm5-exact/) derives the
expected words from each map and offset. The coordinator still
chooses among permitted tiles and can duplicate work across workers.
The test keeps the checkpoint and revocation state on one host.

The [worker loss harness](qualification/dec28/cm5-fleet-cut/) controls the
VM processes, serial logs and network relays. Its partial reply hook belongs
to the test build. Killing a local process establishes termination only
for that VM. A spent grant prevents another cooperative start but cannot
fence a running partitioned worker. Require independent fencing before
provisioning a replacement. Retry is limited to pure computation.

The [voter restart test](qualification/dec28/cm5-fleet-store/) trusts the
host filesystem to retain the current data directories through process
death. It checks member identities, election term and worker key records.
An administrator who can replace the store with an earlier snapshot can
still invalidate the one-use property.

The [Vulkan variant](qualification/dec28/cm5-fleet-vulkan/) also trusts
the lab shader build, guest Vulkan loader, Mesa lavapipe, LLVM and
serial dispatch checker. The coordinator compares the returned field
with its local integer reference. Matching pixels establish output
correctness for this input. A worker could compute those values on
another backend. The consoles cannot attest to physical GPU use.
The [probe binding](qualification/dec28/cm5-probe-binding/) assumes
a trusted single-job supervisor, compute child, Vulkan loader and driver.
The worker checks shader bytes and driver-reported identity on each
compute launch. Equal or forged identifiers cannot distinguish devices.
The binding is local to the process. It adds no network authority, DMA
containment or reservation of a GPU between launches.
Following a [terminal rejection](qualification/dec28/cm5-terminal-rejection/),
the TLS worker retires locally even if the coordinator ignores the error.
Shutdown notifications to other workers are best effort. A lost error
receipt can still be treated as connection loss and a compromised
coordinator can continue assigning work to other admitted workers.
This change does not fence the whole job or erase prior checkpoints.

On a [corrupt TLS result](qualification/dec28/cm5-invalid-reply/),
the hosted coordinator attempts one nonblocking TLS shutdown per
connected worker, including the sender. The same response applies to
a mismatched header, an unknown status or surplus plaintext detected
in the record. Rejection precedes checkpointing that tile. Other
verified tiles can already be durable. A relay can lose the notification
and a hostile worker can ignore it. No new worker authority is issued.

The original [native start test](qualification/dec27/cm5-native-permit/) also
trusts the Linux launcher, its coordinator executable, private working
directory and local logs. Only the coordinator receives the grant
profile path. The launcher waits for its confirmed start and listening
port before booting six boards and provisioning per-boot keys. All host
processes run under one UID. Removing environment variables does not
prevent that UID from reading files. The seL4 children receive work
through their existing local gateway path. They cannot independently
validate an etcd decision or fence a prior launcher.

The [bound start and recovery tests](qualification/dec28/cm5-native-bind/)
extend this trust boundary to six gateway clients of etcd. The issuer
pins both TLS leaves for each worker and provisions separate worker roles,
policy directories and grant paths. The launcher supplies each gateway
its own path. The shared host UID can still read all six credentials.
Board boot and UART provisioning remain trusted launcher operations.
The [v2 gateway](qualification/dec28/cm5-native-peer/) requires a
consumed grant, TLS with the pinned coordinator and a validated first
policy list before opening the board socket or reading the private boot
pipe. The certificate authenticates the peer. The
[v3 gateway](qualification/dec28/cm5-job-scope/) additionally requires
agreement on the enrolled job and launch epoch inside TLS. The issuer,
launcher, credential storage and both programs remain trusted. A holder
of the private keys can fabricate scope fields. They provide neither
remote attestation nor per-request authorization. The separate
[stencil checks](qualification/dec28/cm5-native-limits/) run at the
trusted gateway before board submission. They bound the map, stage,
tile geometry and exact periodic inputs. They cannot detect
duplicate assignments across workers or
a gateway bypassing its own checks. The
[quorum executable](qualification/dec28/cm5-strict/) rejects missing
launch configuration before opening sockets. Keep the separate
diagnostic executable away from operational board endpoints and keys.
The trusted launcher controls which image runs. The worker grant
cannot enforce board isolation against a compromised launcher, prove
remote process death or constrain physical DMA.

The [native restart test](qualification/dec27/cm5-native-restart/) uses
the same trust boundary. Its test-only coordinator dies after syncing
the first tile and before crediting it. Linux must reap the coordinator,
all gateways and all boards before the test issuer changes the grant.
The checkpoint directory and separate revocation state stay on the
same trusted filesystem. New boards receive fresh link keys. Their
per-boot histories start at map one unless the trusted launcher
provisions a verified completed prefix. Recovery of a durable tile
does not exclude duplicate execution of uncommitted work.

In the [two-crash test](qualification/dec27/cm5-twice/), the issuer
retains the first verified checkpoint in memory and checks it byte
for byte after the second crash. It verifies additional tiles against
the second set of board keys before granting another restart. Both
replacement coordinators use the same trusted beta identity with
separate epoch records. The issuer and its storage must survive.

The [later-map restart lab](qualification/dec27/cm5-later/) trusts
the local issuer to check every prior signed result and checkpoint file
before provisioning the count of completed maps. The bootstrap channel
and fresh signing keys have the same authority as before. A tagged
prefix in the private slot word can select the first allowed map from
two through six. No request on Ethernet can set this value. The parent
starts with no ranges and requires the exact next map. It never starts
with map six completed. Ordinary boots retain the old slot word. An
old parent rejects a tagged bootstrap as an out-of-range slot.

The [partial-map lab](qualification/dec27/cm5-sparse/) derives the
remaining tile positions from the checkpoint directory. The local
issuer checks every saved payload against signed worker exchanges
and an independent stencil calculation before granting restart.
The trusted launcher uses the coordinator's ascending offset order
to choose each slot's first map. A slot with no assignment in the
partial map can start on the following map. A slot with no work left
receives mode 0x5043 and a zero prefix through the private channel.
This parked parent rejects both work and END. No completion credit
or child dispatch is permitted on that link. The Linux launcher
must reap the parked board. On a [v4 recovery](qualification/dec28/cm5-retire/)
the signed RETIRE request terminates only this parked link. Its
response attests acceptance by the parent. The parent clears the
in-memory signing seed before enqueueing that response and returns
to park. Neither response nor refusal proves process death, complete
key erasure or fencing.
The six TLS participants and the QEMU host remain trusted as above.

The [Arm cold boot test](qualification/dec26/cm5-arm-disk/) gives
each worker guest write access to one disposable ext4 volume through
the existing blk_virt and VMM path. The host creates, assigns and reads
the backing files. Guest root can replace the contents and the host can
restore old disks. Slot directories catch accidental swaps only. The
test trusts both ends and the lab clock across orderly reboots.

The [mid-map withdrawal test](qualification/dec26/cm5-rotate/) gives
the Linux coordinator a staged signed update and permission to replace
its local list. The CM5_ARM_ROTATE hook controls when this happens.
Each worker retains the prior list. The coordinator can refuse results
before publication but cannot undo work or recall data already sent.
Only pure, retry-safe operations are in scope.

In the [mixed Vulkan fixture](qualification/dec26/cm5-sel4-vulkan/)
the Linux guest holds a single slot key. Its kernel can read the key
and forge console receipts. Trust the disposable test host, its CA,
coordinator and reference calculation for the experiment. The host
checker detects inconsistencies between captured logs, without
attesting the executables. Mesa and LLVM run inside the guest with
no new device mappings, IRQs or seL4 capabilities. The larger initrd
uses ramfs within guest memory. Exhaustion can still kill the worker.

## Arm child-spawn test response boundary

In retained context profiles 14, 17 and 18, root allocates a separate MCS
context and moves its cap into parent slot 84. Slot 48 must be empty.
The trusted parent can bind, unbind and read consumption on this
context. It retains its own TCB authority. The child has neither the
context cap nor scheduling control. The parent must serialize reuse,
suspend the old TCB and detach it before revoking the pool. Reuse
carries scheduling history across children. Keep the sequence within
one trust domain. Serial measurements depend on the trusted parent
and root, and omit CPU charged to other contexts.

Ethernet profile 14 retains one child context per board for the four
probes and the assigned tiles. Before accepting each result the parent
checks cumulative whole microseconds against 10,000 plus elapsed guest
ticks divided by 6,250 (62.5 MHz). Overrun ends participation. Only the
trusted lab serial collector should receive the per-generation charges.
They reveal workload timing and are absent from the signed tile replies.
No allowance survives a board restart. See the
[six-board measurements](qualification/dec28/cm5-native-budget/).

In profiles 17 and 18, for generations 1–100 the parent polls for a completion for up to two
guest seconds after the serial probes. Expiry requires suspension before
revoking frame access. The parent discards the result, unbinds the
context, revokes the allocation pool and checks stale slots. Profile 18
intentionally stalls child 50 and inspects its poisoned word only as
fault evidence. Only this expected timeout permits continuation. The
deadline depends on the parent receiving CPU and cannot interrupt a
blocked peer probe. [QEMU evidence](qualification/dec28/trace-child-timeout/)
does not establish general sandbox supervision.

Linked tile workers separately use the same bounded wait with fresh
child contexts. On expiry the parent skips result acceptance and
checks pool revocation before sending a failed tile response. The
[signed Ethernet test](qualification/dec28/cm5-child-deadline/)
relies on this parent to report honestly. Remote verification of a
failure packet cannot independently establish local revocation.

The test parent controls the child CNode, page mapping and TCB. The
notification badge identifies completion. The response remains untrusted
and mutable until the parent unmaps its child mapping and removes the
child frame slot. Only the parent then maps and checks the five words.
This relies on the single mapping and lack of child authority to create
aliases. The ledger records the initial grants. It cannot prove current
access. Root checks the fault badge, address and direction on the TCB
presented by the parent. The parent is trusted to present the correct
thread. No general sandbox, DMA or kernel proof follows from this
[test](qualification/dec24/child-handoff/README.md).

The [native stencil test](qualification/dec26/cm5-native/) adds one
request and one reply inside the same frame for generations 1 through
100. The child may overwrite the entire frame. The parent keeps its
output pointer, tile offset and length private, checks the response
metadata after withdrawal, and copies only its own expected range.
The [reply check](qualification/dec28/cm5-tile-reply/) also requires
every active word to equal the stencil of the private input and all
unused words to be zero before the first copy. This check applies
to the linked boards too. It relies on exclusive frame ownership.

The [standalone CPU map](qualification/dec29/cm5-native-publication/)
uses 30,716 bytes of private parent staging for all 16 replies. No child
has a mapping of that array. The parent copies to the application only
after the last successful teardown. The application shares the parent
domain and must supply distinct, non-aliased storage and exclude concurrent
readers during the final copy. Range checks cover virtual overlap and
wraparound. They cannot detect a second mapping of the same frames.
The linked boards still return a single tile to their gateway.
The terminal child fault tests check a read at the first staging address
and a write at the last word. They do not enumerate other mappings.
A separate test image invokes the nameserver, serial and log-drain
slots from each replaceable child. Parent checks for absent slots are
independent of the child-reported syscall results. Neither mechanism
can establish the full contents of an arbitrary child CSpace.

The [five response words](qualification/dec28/cm5-response-revoke/)
must match before tile validation. A bad magic, physical address,
pattern or generation goes through the same teardown path as a bad
payload. This rule covers replaceable generations. The separate
generation-zero fault probe stops on a bad response. A correct
response does not prove how the child obtained its values.
After a tile validation failure, the linked Ethernet parent suspends
the child, revokes the generation pool and checks for stale slots before
sending a terminal FAILED response with no result data. Authenticated
sessions sign this response and clear the stored seed. The gateway
closes the session. Retrying is safe for the pure stencil operation.
The launcher remains responsible for destroying the failed board.
It verifies each whole map against a separate local calculation before
the next step. The parent, test image, serial service and launcher
remain trusted. No new endpoint, shared mapping or device grant is
introduced. In particular, the test has no network admission path.

The [six-board variant](qualification/dec26/cm5-native-pool/) is a
different test image (CHILD_SPAWN_TEST=13). Root grants serial receive
to child_spawn_parent using the existing test receive policy. That
parent can read all input on the board's private simulated UART. Never
mix this channel with a management console. The child receives no
serial endpoint. The parent checks the fixed request and current
sequence before dispatch and the reply fields after frame withdrawal.
The [UART gateway](qualification/dec28/cm5-uart/) checks all decoded
result bytes against the private request before forwarding them over
TLS. A mismatch terminates the gateway and allows reassignment of the
pure tile. This detects corruption but provides no proof of execution.
The local gateway and QEMU control the input bytes and can see or
forge results. Linux holds the slot certificate and is trusted to bind
that identity to the correct board. The reported digest identifies the
gateway executable. It does not attest the board. Sequence numbers
restart on boot. There is no durable replay protection or authorization
for third-party clients. Network or UART exposure outside the private
test host is unsupported.

The [native range history](qualification/dec26/cm5-parent-ranges/)
is private to the parent. It uses 200 bytes for the current map,
interval count and 24 pairs of 32-bit endpoints. The parent checks
the private request before copying inputs or allocating a generation.
The [fixed-frame checks](qualification/dec26/cm5-padding/) require
zero unused input words even for session termination. The Ethernet
gateway checks unused response bytes and [recomputes active stencil
values](qualification/dec28/cm5-signed-value/) from its private request
before copying any output. A mismatch terminates that worker. The
coordinator independently checks the intended map, including on retry.
A signature alone says nothing about the sender's choice of payload.
The [policy recovery test](qualification/dec28/cm5-barrier/) trusts the
local launcher to reap every old process before admission, the issuer
to renew all seven grants and the host to preserve checkpoint files.
Local process exit establishes no fencing guarantee for a remote node.
No additional mapping, device access or capability is granted. History
is local to the board and boot. Generic diagnostic sessions permit
arbitrary packed samples in a valid disjoint range. For v3 jobs the
trusted launcher provisions [AOS_LINK_STENCIL](qualification/dec28/cm5-board-scope/)
on each working board through the private UART. This requires the
matching parent, launcher and gateway. The parent checks the periodic
input and exact partition on its private copy before recording the
interval. The coordinator still checks the result against the intended
workload. A malicious launcher can select diagnostic mode or supply
an incorrect prefix. No remote attestation is provided.

The [Ethernet fixture](qualification/dec26/cm5-ethernet/) uses
CHILD_SPAWN_TEST=14. Only net_pd receives IRQ 64, NIC registers and
the DMA region. Only net_virt spans the driver and client queues.
Root grants child_spawn_parent the native client 2 frame, a badged
net_virt attach endpoint, a send-only wake capability and a receive-only
notification. The parent can see all traffic delivered to this client
and submit arbitrary frames. It has no serial receive grant. Its children
receive neither the network mapping nor the network capabilities.
The gateway certificate authenticates the Linux process. The last hop
uses unencrypted Ethernet on a dedicated private QEMU socket. The
headers and sequence checks cannot authenticate the peer. The test
captures contain synthetic inputs and outputs. Do not attach these
links to a shared network or use them for tenant data.

The [compute parent probes](qualification/dec26/cm5-parent-faults/)
compile one terminal load or store into each test image. Root installs
the mode-specific fault badge directly on the native client's TCB and
waits for faults instead of serving the child installer. Only this
test variant intentionally faults after the last tile. The observed
denials cover the five tested addresses in the parent VSpace. No
probe attempts a device-initiated transfer.

The [signed Ethernet image](qualification/dec26/cm5-auth/) additionally
enables the existing private serial receive policy for child_spawn_parent.
Only that parent receives the bootstrap input. Its C and Rust code, the
serial PD and transfer page, private UART, Linux launcher, QEMU and the
gateway are trusted for keys and slot identity. The parent gets a 64 KiB
stack. Children have no signing or provisioning endpoint. The driver
and virtualizer can see, drop, inject or delay frames. Only signed
in-order frames are eligible for processing. This check relies on
trusted memory isolation and cannot withstand a device able to write
parent memory. Captured keys are public. Private seeds may remain in
trusted buffers until process or board destruction. Never expose the
bootstrap UART or restore a snapshot containing used key material.
The authenticated Ethernet lab launcher checks all six bootstrap
requests and four startup charges per board before generating link
keys. A [probe refusal](qualification/dec28/cm5-budget-refusal/) stops
the cohort. This relies on trusted local serial logs. The launcher
connects all six private UARTs and checks each Linux SO_PEERCRED PID
and UID against its unreaped QEMU child and the launcher user before
generating link keys. It sends on those same connections. The
[UART fault runs](qualification/dec28/cm5-uart-identity/) cover local
listener substitution. The launcher trusts the host kernel, its own
PID namespace, QEMU and the lab filesystem. This check cannot identify
firmware or physical boards. Provisioning after the check is sequential
and can still fail partway through. Destroy
the entire cohort and its temporary keys on failure. The check does
not cover previously issued coordinator grants or TLS credentials.
No provisioning or revocation protocol for physical machines is implied.

In the [PL011 pressure test](qualification/dec25/trace-status-reply/README.md)
the requester checks STATUS reply metadata and raw words before narrowing
them. Only the expected success and bad-slot shapes are admissible.
The test still trusts the serial service to report true counter values,
and trusts the measured image and launcher. A diagnostic line alone
cannot authenticate an image or prove that every reply was checked.
Other users of generic IPC still need protocol-specific reply checks.

In [Arm receive pressure](qualification/dec25/trace-irq-refills/README.md),
the test requester also challenges the driver with malformed STATUS
envelopes. It requires BAD_ARG, eight raw words, zero cap metadata and
zero length and payload. This covers the returned words only. It does
not inspect service memory or establish confidentiality of valid status
counters. The optional lab binding uses the existing UART notification.
It changes the scheduling context available to the driver and requires
separate temporal isolation evidence before deployment.

### Standalone UEFI preparation environment

The [private installer](qualification/dec31/usb-boot/) boots a separate
Linux administrative system from an unsigned GRUB EFI application.
Its build host, receipt and archive selection, firmware, boot device,
Linux drivers, initramfs, local keyboard, display, Dropbear and SSH
operator are trusted. This environment can see real devices on a physical
host. Neither a local administrator nor the remote root shell is confined
by the menu. Use an isolated management machine and network. Firmware
trust, Secure Boot, unattended revocation and tamper detection on boot
are outside this test. Media contain a reusable private host key and an
authorized public key. The single-use enrollment of the virtual management
launcher does not apply. Rebuild with fresh keys after loss or rotation.

The [wired installer](qualification/dec31/usb-realtek/) also trusts
phylink, the Realtek PHY and r8169 modules, NIC firmware and any devices
they probe. Drivers may bind devices before the SSH eligibility check.
Only a sole non-loopback eth0 reporting PCI 8086:100e or 10ec:8168
can receive the static installer address at startup. This is a one-time
configuration check. PCI IDs cannot authenticate the management segment.
Keep every port physically isolated throughout boot and operation.

The two payloads and raw digests live inside the same initramfs. Trust
their provenance before building. The [packaging checks](qualification/dec31/usb-capacity/)
use the provision verifier, zstd, GPT, partition and FAT tools on the build
host. They bind the private staged archives to the supplied receipt.
The receipt and build account must be trusted. USB serial confirmation and the advisory
writer lock help prevent operator errors. They cannot authenticate a
physical reader or exclude another root process. The writer copies only
the selected diagnostic disk. SSH credentials and the Linux installer
are absent from that payload. There is no new seL4 device grant.

The optional [USB console reader](qualification/dec31/usb-gateway/) adds
Linux usbserial and ftdi_sio to this management environment on root request.
Adapter identity is operator inventory, not authentication. The console
stream is untrusted and may contain private boot logs or terminal controls.
Only a physically receive-only connection can exclude signals back to
the target. Root can replace the reader and change tty settings.

The [detached USB collector](qualification/dec31/usb-monitor/) retains up
to two 1 MiB segments across operator disconnects. USB snapshots use a
fresh collector UUID for the cursor namespace. The segments, listener
and identity are under Linux root control. Readers require liveness and
a stable session. A restart discards buffered data. Record a gap and
start a fresh private archive after any collector or adapter loss.

### USB-installed admission pair in QEMU

[USB placement](qualification/dec31/usb-pair/) uses a separate, explicitly
labelled emulator menu. It binds the PC99 challenge disk and Arm virt
control disk to independent known hashes. The latter still requires the
pinned Arm virt boot ROM. These are different machines and inputs from
the PC and Raspberry Pi diagnostics. The temporary operator is root in
the installer. Booting the two resulting USB backings transfers no SSH
key to the runtime managers. Each runtime manager receives a fresh key
and its own diagnostic channel. Both reject the installer identity.
The test host remains privileged over QEMU, credential staging, channels,
placement, the journal and the storage namespace. A retained descriptor
and before/after hashes detect replacement or persistent change at those
checks. They cannot exclude a malicious host or transient substitution.
A journal receipt describes a previous operation. It does not grant
permission to launch it again or demonstrate crash recovery of its state.

### Experimental Arm primary UART handoff

In the separate release-kernel lab only, serial_pd receives the uncached
primary PL011 page at 0x09000000 on virt or UART10 at 0x107d001000 on
Pi 5B. This replaces the second UART mapping. There is no IRQ or DMA
grant. The loader and firmware are trusted to relinquish the device
before PD startup. The kernel must have printing disabled. Runtime
queues, controller and admission rights follow the QEMU Arm admission
port above. The entire serial peer, cable, boot chain and launcher are
trusted. Any sender can issue management commands. The readiness marker
is framing only. Never expose this lab port to an untrusted link.
No hardware deployment or exclusive physical ownership is established.

[Single-UART SSH lab](qualification/jan01/primary-ssh/) adds the Linux
agentos-primary process, its host and terminal configuration to this trust
boundary. The dedicated arm-runtime management VM, its root operator and
both local sockets have full control authority. The program accepts an
already configured read/write FD, forwards boot bytes only to the diagnostic
collector and permits one request at a time on the separate control socket
after the boot markers. Peer credentials identify the expected local UID
and manager PID, assuming a trusted host and fresh session. Markers and
XOR cannot authenticate the board or protect against resets, PID reuse or
a compromised manager. A lost response leaves execution uncertain. Never
reuse the session after failure. The read-only agentos-uart path and
existing two-UART profile remain separate.

The [primary manager-loss test](qualification/jan01/primary-loss/)
uses the trusted host as the independent QEMU fence. A manager exit
or serial disconnect alone cannot establish worker termination. The
operator journal requires cooperative current writers on one private
Linux filesystem with directory locking and O_TMPFILE. The 4,096-request
limit applies to both unconfirmed and completed intents. Host compromise,
rollback, journal replacement or writers ignoring the advisory lock can
invalidate the evidence. The lock serializes local file publication only.

The [SSH setup USB job](qualification/jan01/usb-progress/) adds an
explicitly bidirectional FTDI path on the dedicated Linux option 5
manager. Trust the manager kernel, USB stack, root operator, cable,
boot firmware and target. A USB serial string identifies inventory only.
Boot messages and XOR cannot authenticate the target. The console reader
remains read-only. Its advisory lock and the single-use job guard cannot
restrain root or prevent electrical traffic during reset. Power loss
destroys the manager's volatile claim. A timeout, crash or lost channel
does not establish retirement. Independent target fencing is required.
