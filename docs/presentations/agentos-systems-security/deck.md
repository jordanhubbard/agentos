# agentOS: Operating Systems as Capability-Scoped Services

Audience: operating-systems implementers, virtualization engineers, and
security reviewers.

Central claim: a guest operating system should be a replaceable,
least-authority component of the machine—not the machine's trusted center.

For operating-systems implementers, virtualization engineers, and security
reviewers: make each guest OS a replaceable, least-authority component rather
than the machine's trusted center.

> Speaker notes: This is a technical argument, not a product launch. Separate
> source-backed current behavior from gates still under qualification and from
> roadmap architecture on every page.

---

## 1. Host authority contains guest kernels

**Current architecture**

seL4 runs the host hypervisor. Hardware drivers, services and VMMs run in
isolated host user space with explicitly granted capabilities.

Linux and FreeBSD kernels have kernel privilege inside their own VMs.
They have no host kernel authority over those drivers or services.

Each agent, service and VMM receives explicit authority. Scoped AArch64 and
Intel Debian tests now destroy and recreate guests in the same image, with
fresh handles and preserved disk witnesses. That is not yet a claim about
every guest type or physical platform.

> Speaker notes: Do not use numbered rings. On AArch64, seL4 is EL2,
> agentOS PDs are EL0, and guest kernels are EL1 in guest VSpaces.
> Source authority: `CLAUDE.md`, `AGENTS.md`, and
> `kernel/agentos-root-task/`.

---

## 2. Which components must be trusted?

**Current invariant**

- Guest kernels may be compromised.
- Native agents may be compromised.
- Device services may fail independently.
- Capabilities must decrease as they are delegated.
- No guest receives host device access merely because its driver knows the
  protocol.

**Non-claim**

The current development tree has not completed a production security
evaluation or side-channel analysis.

> Speaker notes: Lead with the negative path. The security value is containment
> after compromise, not a promise that Linux, FreeBSD, drivers, or agents have
> no vulnerabilities.

---

## 3. What seL4 enforces

**Current mechanism**

```text
seL4
  |
  +-- root task: initial objects and capability distribution
       |
       +-- policy/services: named IPC contracts
       +-- VMM domains: guest execution and emulated devices
       +-- agent domains: application-specific authority
```

The root task distributes initial capabilities. Policy belongs in dedicated
services. Every cross-domain operation is intended to be an explicit IPC
contract.

> Speaker notes: Show the contract headers and system description during a live
> talk. Avoid saying “formally verified OS”: seL4's verified kernel properties
> do not automatically verify agentOS services or VMMs.

---

## 4. How clients request service

**Current direction with implemented contracts**

The external lifecycle vocabulary is create, destroy, status, list, attach,
detach, snapshot, restore, migrate, and configure. Device and system services
have versioned C wire contracts and capability requirements.

**Boundary**

Contract presence, implementation presence, host tests, and target proof are
different evidence levels. The project records those distinctions rather than
treating a header as runtime proof.

> Speaker notes: Source authority lives under `contracts/`,
> `kernel/agentos-root-task/include/contracts/`, and `tests/`. Do not claim
> every lifecycle opcode has equivalent target maturity.

---

## 5. Virtual I/O without surrendering the device

**Current architecture under target qualification**

```text
guest virtio queue
   -> VMM queue validation + GPA translation
   -> net_virt / blk_virt / serial_virt PDs over shared queues
   -> agentOS-owned host backend
```

The guest sees a standard virtual device. The VMM validates descriptors and
translates guest physical addresses. A generic service owns the real backend.
Console uses a separate serial_virt PD. A native Rust PD reaches the same
canonical NIC through its own client page beside a live Ubuntu guest.

> Speaker notes: The key security distinction is emulation versus passthrough.
> Cite the virtio host tests and target evidence specifically.
> AArch64 display/input now have separate guest-visible qualification; physical
> GPU ownership and performance require additional evidence.
> Detailed current and target diagrams: `docs/security-architecture.md`.
> Each VMM maps only its own network and block client pages. The native client
> maps a third network page; driver transfers use a fourth. Target fault probes
> verify forbidden accesses. Virtualizers retain broader mapping authority.
> The native proof qualifies raw Ethernet/ARP, not a production network stack.

---

## 6. VNET routes change independently of NICs

**VNET v2 on AArch64**

Operators manage IPv4 routing domains, subnets and router interfaces through
the durable controller. Port bindings connect existing guest queues to that
graph. Route CRUD preserves guest NIC identities and addresses.

Managed boot quarantines guest queues until policy arrives. Controller replay
restores topology after an OS restart. Guest reconstruction attaches fresh
queues and restarts neighbor resolution.

**Qualification boundary**

Two Linux initramfs fixtures check routed TTL 63, live route edits, isolation
and reconstruction. Debian/FreeBSD multi-user acceptance runs separately.
Physical uplinks, NAT, IPv6 and HA remain outside this release.

> Speaker notes: `docs/VNET.md` defines migration from v1 to v2 and the bounded
> 96-record graph. Rebuild callers and convert policies. The operator envelope
> and root-minted CC badge authorize changes. `net_virt` owns no hardware frame
> or IRQ. `make gate` includes real CC CRUD and both guest fixtures. The final
> checked release receipt binds the exact edition's results.

---

## 7. Guest boot acceptance reaches multi-user

**AArch64 release acceptance**

One agentOS image creates pinned Debian and FreeBSD guests through CC-PD and
`vm_manager`. Acceptance checks normal guest startup before functional SSH
sessions with terminal, file, process, network and package operations.

**Boot state is an explicit assertion**

Debian must report an active systemd multi-user target. FreeBSD must boot
without its single-user flag and record a console login after rc startup.
The harness rejects rescue and installer shells.

> Speaker notes: The focused FreeBSD gate is `make e2e-freebsd15`. The release
> also requires `make demo-test` on the exact checked revision. FreeBSD's DVD
> root and RAM-backed writable directories remain ephemeral. SSH alone and
> PID 1's argument string alone do not establish multi-user startup.
> Historical evidence: the default scenario passed
> at `67c2fe04`; see `debian-default-scenario.json`. Release integration remains
> pending, and managed Debian reconstruction is a separate proof.
> September 22: the Ubuntu/FreeBSD reconstruction scenario additionally passed
> locally and in hosted CI at `c2a25050`, including peer survival, fresh Ubuntu
> handle 3 and concurrent authenticated SSH after recreation. See
> `docs/evidence/2026-09-22-release/dual-recreation.json`.

---

## 8. Initial control authority comes from the shipping descriptor

**Generated from the default AArch64 system table**

```text
vm_manager -- slot 11 --> guest_vmm_primary
cc_pd      -- slot  5 --> guest_vmm_primary
cc_pd      -- slot 10 --> vm_manager
```

Dynamic lifecycle requests use the manager. CC also retains a direct VMM
endpoint: routing policy alone does not remove that capability.

> Speaker notes: `make topology-report TOPOLOGY_PDS='cc_pd vm_manager
> guest_vmm_primary'` compiles `system_desc_aarch64.c` with the default primary
> guest selection. The full generated Mermaid output is retained in
> `docs/evidence/2026-09-22-release/control-topology.mmd`. This is a focused
> initial-capability diagram, not all queue mappings or a live traffic trace.

---

## 9. Memory identity is not an API

**Current mechanism**

Guests use conventional guest-physical windows. VMMs map the same frames at
distinct host virtual addresses and translate virtio descriptor addresses
through bounded GPA helpers.

This separation enables:

- per-guest VSpaces;
- non-overlapping host mappings;
- descriptor bounds checks;
- future migration and snapshot work without embedding host addresses in the
  guest ABI.

> Speaker notes: Source authority:
> `platform/include/platform/guest_memory_layout.h`,
> `platform/include/platform/vmm_guest_ram.h`, and virtio GPA helpers. State
> exactly which devices have completed translation.

---

## 10. Failure is part of the protocol

**Current mechanisms**

- malformed or out-of-range requests return contract errors;
- console input is bounded and backpressure-aware;
- CC host frames use explicit framing and retry state;
- guest lifecycle operations have explicit states;
- release gates distinguish host simulation from target behavior.

**Retained lifecycle rejection trace**

```text
scenario guest recreated: retired=2 fresh=3 peer=1;
concurrent authenticated SSH and stale-handle rejection passed
destroyed and invalid guest handles rejected
```

> Speaker notes: Exact message bodies from `baseline.log`, lines 906–907,
> core `c2a25050`; the xtask prefix is omitted and the first line wraps here.
> Ubuntu's retired handle is rejected while the surviving FreeBSD peer and
> fresh Ubuntu both authenticate. This is a scoped lifecycle failure path,
> not proof of recovery from arbitrary VMM or driver compromise.

---

## 11. Guest architectural faults return to the guest

**Recorded Intel qualification output**

```text
[rt] x86 guest GP read/write handlers and IRET recovery verified
```

The guest handles the injected architectural faults and returns through IRET.
The test checks recovery under the VMX/EPT composition using the qualified SDK.

> Speaker notes: `make gate-x86_64-guest-faults`, clean `fd7d1dcd`,
> `vmm-main.log` line 320 in the September 21 milestone audit. The same log
> records a successful Make gate; target and harness source are unchanged at
> `c2a25050`. This proves the selected architectural fault path, not recovery
> from arbitrary memory corruption, kernel compromise or physical hardware
> failure. The September 22 resource receipt separately covers reclamation.

---

## 12. Observation can use a client with limited authority

**Implemented and target-qualified**

The native operator reads a root-published, immutable boot snapshot and answers
through its own serial queue page. It receives no guest lifecycle, guest memory
or device capabilities.

Seven target fault probes reject access to guest console pages, the CC frontend
page and writes to the snapshot. A bounded roundtrip test returns 128 exact
reports while exercising backpressure.

> Speaker notes: PR #147 and `docs/TCB.md` retain the proof. Snapshot fields
> describe boot observations, not current thread health or free memory. The
> external CC socket still exposes privileged control operations; a read-only
> command on that socket is not a separate authorization boundary.

---

## 13. Diagnostic identity is assigned outside the producer

**Implemented on AArch64**

Root gives each logging client a private ring and read-only configuration.
The drain assigns identities from that configuration and keeps partial lines
separate. Clients notify the drain without a synchronous call chain.

Malformed cursors are rejected, scans are bounded, and full rings drop new
bytes. The producer still controls its own message contents.

> Speaker notes: PRs #148–149 qualify bounded drain behavior, exact UART output,
> and three native access faults. This makes diagnostics more attributable;
> it does not make client statements trustworthy or prove availability under
> notification flooding. x86 logging remains on its reduced boot path.

---

## 14. Evidence has levels

```text
source contract
   -> host unit test
   -> seL4 target test
   -> guest-visible behavior
   -> concurrent authenticated acceptance
```

**Current policy**

`make test-host` is a fast filter. `make gate` checks both stub-boot targets
and guest network, block and console behavior. Guest releases additionally
require focused target tests and `make demo-test` at the exact checked commit.
Functional sessions execute every declared profile assertion.

> Speaker notes: This page is deliberately about epistemology. “Tests pass”
> means little unless the audience knows what layer the tests execute.

---

## 15. Fast desktop proof: workload first

**Deferred workload proof — pinned Debian follow-on**

The original Ubuntu desktop milestone was deferred before v0.2 shipped.
The pinned Debian path now passes console, authenticated SSH and agentOS-owned
VirtIO net/block/console checks. A graphical session carried through that
network path needs separate retained evidence.

Required proof:

- key-only SSH remains the access boundary;
- the desktop and remote-display processes run in the guest;
- a client completes the remote protocol handshake;
- retained evidence contains a non-empty frame or screenshot checksum.

> Speaker notes: The viewer is external to agentOS. This proves a desktop
> workload and network transport. It does not prove virtual GPU, display,
> keyboard, or pointer devices.

---

## 16. Real display virtualization follows the service boundary

**AArch64 guest-visible qualification**

```text
guest DRM / input drivers
       |
virtio-gpu + virtio-input virtualizers
       |
framebuffer + input service contracts
       |
host display/input driver PDs
```

The guest receives standard virtual devices. It does not receive the host
framebuffer, GPU MMIO, or interrupts. External tools consume exported frames
through a documented API.

> Speaker notes: Two independent managed-recreation runs at `adcf5a80` passed
> exact frame pixels, evdev events, held/disconnected-input release and disk
> witnesses in both generations. GUI main includes the tested native IPC
> consumer. These are software QEMU/X11 results, not physical GPU qualification
> or an input-to-render latency claim.

---

## 17. Platform support and guest support

**Architecture-specific qualification**

AArch64 has the Debian/FreeBSD guest acceptance path. Intel VMX/EPT has
separate Linux userspace, device and lifecycle qualification receipts.

RISC-V boots native protection domains with signed image verification.
It does not run Linux or FreeBSD guests. Guest support needs a future
H-extension port and its own execution and isolation tests.

Physical GPU/input, arbitrary x86 hardware and official Omarchy support
remain outside these claims.

> Speaker notes: Keep the generic x86 root smoke distinct from the Intel VMX
> guest tests. The SDK uses an approved scoped CR2 preservation patch; its
> source, recipe and hashes ship together. Two vCPUs do not establish parallel
> execution on two host cores, arbitrary CPU-feature support or physical
> power-loss durability. Read the revision-specific Intel receipt limits.

---

## 18. A transfer has a visible pause

**Three planned Arm transfers under QEMU**

The controller waited briefly on busy storage, then polled if needed.
Each retry still required a fresh cut and exclusive ownership.

Upper bounds through dispatch ranged from 2.52 to 2.73 seconds.
The application replied after 4.20 to 4.64 seconds from the first cut.
The longest sampled disk gap reached 6.11 seconds.

> Speaker notes: This opt-in trial retained trusted storage and network
> fencing. Earlier timing misses stand. These are observations on three
> transfers, with no crash continuity or cross-ISA migration guarantee.


---

## 19. One result from six workers

**The application supplies independent pieces of work**

A coordinator places tiles, checks their results and returns them in
input order. Each worker keeps its own CPU and GPU memory.

A fresh job ID binds checkpoint records to one run. Recovery checks
the roster and rejects an otherwise valid tile from another job.

Arm used TCG and x86 used KVM. Vulkan ran on a software driver.
Physical VideoCore performance and DMA containment remain open.

> Speaker notes: Retrying a pure tile can repeat computation. The runtime
> cannot safely retry arbitrary external effects. A whole-directory copy
> retains the same ID and needs independent ownership controls.

---

## 20. A correct result can still fail qualification

**Serial tracing**

All 600 paired generations met a one-second deadline. Neither collector
met every rate and latency target on any of the six boots.

**Guest shutdown**

A coordinator verified all six steps and then panicked. The harness now
checks Linux poweroff after the application reports completion.

> Speaker notes: These are two experiments. The serial trial retains the
> production collector. A separate watchdog lockup remains unexplained.

---

## 21. What a successful USB write proves

**Private QEMU keyboard trial**

Cancellation left both blank disks untouched. After confirmation, the
host compared each complete disk with its expected digest.

The PC copy booted twice. Arm firmware read 2,825,196 bytes from the
Pi copy and checked the payload hash. The Pi code never ran.

Changing one byte of the reader left both writes successful and caused
the final test to fail.

> Speaker notes: The x86-64 setup VM used KVM. The host retained the disk
> handles through the PC and Arm checks. Synthetic capacities and virtual
> devices leave physical installation and power loss unqualified.

---

## 22. What the SSH operator controls

**Root on a separate Linux manager**

The client pins the host and checks the reviewed boot before opening a
shell or installer. The manager can see sensitive console output.

In two interrupted SSH transfers the client saved no partial frame.
A retry recovered the same frame on each quiet console.

Removing a key denied new logins. Existing shells need separate cleanup.
Rebooting enrolled media restores its keys.

> Speaker notes: An attached UART device does not inherit the manager's
> authenticated identity. Keep credentials and console archives private.
> The trial ran on a single QEMU host.

---

## 23. Releases bind claims to one revision

**Current release mechanism**

```text
plan (read-only)
  -> prepare (declared files only)
  -> check (exact clean commit + gates)
  -> publish (authorized non-forced writes)
  -> verify (read-only remote evidence)
```

The plan names the claims and their gates. Any change to code, policy, gate
selection, or artifacts invalidates the checked receipt.

> Speaker notes: `xtask release` is the sole mutation authority and the Make
> targets are thin entry points. The checked receipt and remote verification
> for this edition are publication evidence created after the deck is frozen.

---

## 24. What expert review can change

Near-term review questions:

- Are capability delegations minimal and revocable?
- Which shared-memory channels need stronger integrity or availability
  arguments?
- Where can a malicious guest consume unbounded VMM or service resources?
- Which virtio translations still assume trusted descriptor structure?
- What target evidence is necessary before migration and snapshot claims?
- Which x86 virtualization primitives belong in common VMM code, and which
  must remain architecture-specific?

The project invites criticism at contract, mechanism, and evidence boundaries—
before those boundaries become compatibility promises.

> Speaker notes: End with falsifiable engineering questions. The intended
> audience should leave knowing where to inspect and what remains unproven.
