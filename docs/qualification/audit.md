# Execution and authority audit

Scope is the default AArch64 descriptor, the listed test variants and the two
PC99 configurations. Source baseline `5f075df625a694821f4a8c4b5c04f180344bd787`.
The [results](results.md) distinguish historical, baseline and candidate
evidence. [Acceptance](acceptance.md), [decisions](decisions.md) and
[operations](runbook.md) use the same M numbers. Paths below are repository
relative. This is a composition audit. It does not certify every optional
build flag, call site, peripheral or retired service.

## Boot and boundaries

```text
host operator and build machine              privileged, outside seL4
  Makefile -> cargo xtask -> cross linker -> signed PD bundle + root
    | QEMU virt loader.elf + agentos.img       | PC99 ELF pair
    | kernel/loader                           | UEFI -> GRUB Multiboot2
    +-------------------- seL4 ---------------+
                         BootInfo
                     initial task
             untyped, ASID, IRQ, scheduling
                /           |            \
         native PDs   management PDs    VMM + vCPU
         EL0 C/V       EL0 C/V          EL0 C/V -> EL1 guest
             \           |               /
                  kernel IPC, notifications
        separately granted pages below each interface
```

The kernel executes on both paths. There is no host Linux ABI, native Unix
process tree or FreeBSD kernel patch in this boot chain. Generic PC99 stops at
five PDs. The VMX path adds a distinct VMM composition. The platform source
authority is [DESIGN](../../DESIGN.md) and the binding [TCB](../TCB.md).
The build also compiles ELFs absent from the descriptor. A successful link
of legacy snapshot, WASM or remote services establishes no boot authority.

```text
private host socket -> cc_pd -> vm_manager -> guest_vmm_* -> guest execution
                          |-----------------> direct privileged VMM endpoints
native client <-> private net slots <-> net_virt <-> net_pd <-> bus 16
guest virtio traps -> VMM backend ------^    |
                         |                   +-> bounded VNET graph / peers
                         +-> blk_virt -> virtio_blk -> host storage
                         +-> console queues -> CC / serial path
PD page -> log_drain -> serial_pd -> operator             plaintext
kernel faults -> root fault endpoint       fault_handler has separate ring
host QMP -> entire emulated machine including kernel, memory and all tenants
```

Arrows denote trust and data flow. Local CPtrs are meaningful only within
their CSpace. Endpoint badges identify installed grants. An endpoint call
synchronizes control and reply, while a notification can coalesce. Queue
indices, descriptor offsets, lengths and bytes cross trust boundaries and
must be checked again by the consumer. Queue ownership survives a lost
wakeup. Stop producers, drain or discard pending descriptors, revoke old
grants and initialize new pages before reuse. A VMM must emulate guest
virtio registers at a faulting IPA. Mapping a host BAR there would bypass
the mux.

## Composition and capability ledger

Read `kernel/agentos-root-task/{agentos.toml,src/system_desc_aarch64.c}`
together with the special grants in `src/main.c`. The following groups cover
the 15 default names. Optional test and x86 owners are identified separately.

|Principal|Effective authority and inputs|Consequence and limit|
|---|---|---|
|Firmware, bootloader, SDK, signer, host, QEMU, QMP, external image cache|Choose executable, VM state and devices, read console and memory|Can replace the entire environment. Bundle verification starts inside trusted root. Development keys and direct boot do not attest firmware or root.|
|seL4 and initial task|Kernel objects, initial untyped, device regions, CNodes, VSpaces, TCBs, scheduling control, IRQ, fault/reply and derived caps|System-wide trust. Root builds mappings and can retain control. Failure midway through setup can yield a partial system. Count and identify every PD.|
|nameserver, log_drain, fault_handler|Discovery endpoint, combined producer mappings and serial output, separate private 2 MiB fault ring respectively|Can confuse discovery, read or forge diagnostics, or suppress observations. Ring liveness alone cannot prove every fault was delivered.|
|serial_pd, serial_virt, operator_session|PL011 and IRQ 33, channel queues, bounded observation and operator input respectively|UART access crosses tenants. Inspect pages should remain read-only. Early root diagnostics bypass the drain.|
|net_pd, net_virt|Host virtio-net and configured IRQ 64, raw transport and all class queues plus VNET policy respectively|Mux sees peer traffic. A device cap alone does not confine DMA.|
|virtio_blk, block_pd, blk_virt|Host block transport, block service and shared class queues respectively|Backend can corrupt shared storage. Verify media assignment and ranges per request. No durable fencing in this path.|
|entropy_pd|Service endpoint without RNG device in default virt|Unavailable is the expected response. Do not derive production secrets here.|
|guest_vmm_primary, vm_manager, cc_pd|Assigned RAM, vCPU, virtual GIC, device frontends and pool, lifecycle calls, command transport with IRQ 50 and direct VMM grants|VMM controls its entire guest. CC can bypass manager-only policy. Well-known development token in xtask/src/cmd_test.rs is unsuitable for a network boundary.|
|Optional secondary VMM, x86 runners, display, GPU and input paths|See src/system_desc_x86_64.c, src/x86_host_pci.c and TCB for EPT, firmware, queue and display owners|Distinct variants change the privilege graph. No framebuffer or shared peripheral claim from the base media.|
|Native Rust pair, cap lender/borrower and child test parent|Test-specific IPC, network queues, subset mint, parent CNode and TCB, scheduling and ASID capabilities, private untyped and installer endpoint|Parent is privileged within this test. Child receives one signal derivative and one writable frame as endowments. This is not a production sandbox manager.|
|Lab controller, etcd members, gateway and evidence owner|Controller mTLS client, process handles, QMP, raw migration stream, CC and shared TCP endpoint|Host processes are inside the experimental TCB. A privileged host user can bypass Raft, inspect secrets or resume a paused VM.|

## Execution paths and evidence

* **Root** uses `src/boot_manifest.c`, `ut_alloc.c`, `ep_alloc.c`,
  `pd_vspace.c`, `pd_tcb.c` and `main.c` to check a signed manifest and
  ELF digests, retype objects, map images, stack and IPC buffers, populate
  CSpaces, install handlers and resume threads. `cap_accounting.c` records
  grants, not all subsequent delegations. Default MCS budget/period in
  microseconds is 10000/1000000, CC 1000/10000 and VMM 25000/100000.
  Priority, extra refills and special cases vary by descriptor. This is no
  schedulability proof. Shared caches, bandwidth, IRQ service, mux queues
  and synchronous calls can delay unrelated clients.
* **Native** follows `tests/child-spawn/parent_pd.c:run_generation` and
  `child_pd.c:pd_main`. The parent creates a private runnable domain from
  the embedded page with a fresh VSpace and CNode. It checks a zero gift
  page, writes two words and generation, unmaps, delegates, consumes the
  pool down to a failed 16 KiB allocation, queries its own serial slot
  under that pressure and waits for a badged signal.
  The child uses its own frame cap and returns address and complements.
  Parent checks the response plus absent nameserver and serial slots,
  suspends, unmaps, revokes the dedicated pool and queries stale slots.
  Repeat 100 times. A final failed mint tests rollback, then root installs
  the one-shot fault handler and checks badge, direction and withheld VA.
  The installer trusts the parent to supply the intended TCB. The serial
  endowment ledger is self-reporting. The last fault is terminal until
  reset. Separate Rust and network variants exercise IPC and peer I/O.
* **Serial** follows `kernel/agentos-root-task/include/contracts/serial_contract.h`
  and `services/serial-mux/serial_pd.c:serial_dispatch`. The original PL011
  handlers ignored caller identity on an open slot. A client could interfere
  with another client's output or close its slot. High severity, high
  confidence, P0. Root mints distinct caller badges. The new dispatcher checks
  the whole badge and length before slot access and clears unused reply words.
  The generic unpacker also narrowed the opcode and byte count. In the
  [Arm regression](dec24/serial-header/README.md), a noncanonical CLOSE
  changed an owned slot. Medium severity, high confidence. The PL011
  decoder now checks the wire header before dispatch. Other endpoint
  codecs require individual review before applying this label convention.
  High severity and confidence for receive starvation under sustained
  input. An unbounded loop could block diagnostic RPCs. The [bounded RX
  probe](dec24/serial-overflow/README.md) covers visible software loss
  and recovery. A stuck MMIO operation or IRQ storm can still delay calls.
  A caller reusing its own badge and index still has no generation check.
  Shared staging let a writer corrupt another caller's output without
  invoking IPC. Opening a slot exposed physical input and permitted baud
  changes. High severity and confidence, P0. [Per-PD pages](dec24/serial-pages/README.md)
  and [explicit grants](dec24/serial-authority/README.md) retain the Arm
  client layout. Deploy root and driver together. Mixed versions are unsafe.
  A single caller could exhaust all open slots and prevent diagnostics
  during failure. High severity and confidence, P0. [Badge limits and
  reservations](dec24/serial-quota/README.md) bound each caller and retain
  root and collector capacity. Multiple callers can still fill the rest.
  Before tenant admission, mediate output through the frontend or add
  generation-tagged handles and authenticate the output origin.
  Repeat M2/M3 denial tests after upgrades.
* **Guest** follows `guest-profiles/buildroot.toml`, `xtask/src/cmd_fetch_guest.rs`,
  `platform/guest-vmm/guest_vmm.c`, `platform/net-virt`, `libvmm`,
  `services/command-console` and `services/vm-manager`. Boot profile pins
  kernel, DTB and initrd. Guest interrupts and emulated MMIO drive queues.
  CC login and command reply cross the console transport. The handoff
  workload validates one split TCP response, RAM files, shell and time,
  then QMP terminates the entire board. Independent VNET gates exercise
  guest creation and replay. Whole-board teardown cannot establish
  reclamation of a single VM. See `platform/guest-vmm/arm_recreate.c`.
* **Trace** uses `platform/include/platform/{authority,log_ring,fault_ring}.h`,
  `services/log-drain/log_drain.c` and `platform/inspect`. v3 repurposes
  an untrusted word as a modulo-2^32 count of incomplete writes. The drain
  uses configured slot identity. This SPSC page carries at most 4079 bytes.
  A producer can lie, overwrite its counters or omit events. Loss location,
  ordering across producers and partial-line recovery are approximate.
  Serial is plaintext. The lab events use host monotonic offsets within
  a run, separate from guest uptime. No global clock or tamper resistance.
* **Distribution** uses `xtask/src/qualification/{handoff,quorum,placement}.rs`.
  Transactions compare owner plus run identity and phase. The controller
  reaps source before releasing destination. Three ephemeral members share
  one failure domain. The VNET graph, CC retry cache and legacy snapshot
  code provide neither durable VM ownership nor replication. No production
  node enrollment, upgrade, persistent remote agent or native VM migration
  channel was found in the active descriptors.

## Findings and remediation

Status concerns the whole objective. Severity, confidence and priority
follow each status. The linked paths above and [test ledger](results.md)
identify evidence. [Acceptance](acceptance.md) defines the rejection oracles.

|Goal and status|Failure and boundary|Correction, alternative, dependency and risk|
|---|---|---|
|1 Partial · critical/high/P0|Stale delegated objects or a stuck IPC server can impact peers across reuse. Constructor has broader authority than its child.|Require per-generation parent pools and supervisor revocation, or fixed boot slots. M2 needs independent peer deadline and allocation accounting. Recycling live mappings would corrupt peers.|
|2 Enforced and tested for named probes · critical/high/P0|Wrong descriptor, broad CC grant or DMA can bypass VSpace enforcement. A compile-time grant report can drift.|Diff grants against runtime observations, reduce direct CC paths, retain badge checks. M1–M4 negative probes before changing clients. Removing direct calls can break lifecycle.|
|3 Partial · high/high/P0|Full rings, malicious payloads or stalled serial hide faults and disclose activity across tenants.|Retain bounded producer pages, add supervisor sequence and ACL collector, or disable payloads. M3 needs saturation, provenance and target timing before enabling more events.|
|4 Blocked by equipment · critical/high/P0|Firmware can leave DMA active before root. PC99 device isolation, interrupt remapping and reset groups are unknown.|Offline removable media first, then one inventoried board. Keep devices disabled until M1 and M4. Firmware variation may require a new port.|
|5 Partial · high/high/P1|Unsupported CPU, fw_cfg length, boot or block protocol can lead to rescue or corruption across the VMM boundary.|Pin unchanged images and qualify one profile at a time. Reject unsupported media or qualify a smaller upstream artifact. M4 load and negative I/O require new hardware evidence.|
|6 Partial lab only · critical/high/P0|A partition or stale retry can create duplicate owners. A trusted controller can bypass all store policy.|Require durable authenticated per-node agents and external fencing before M5. Manual cold restart after confirmed isolation is the fallback. Losing quorum must sacrifice availability.|
|7 Missing at guest granularity · critical/high/P0|Outer migration copies unrelated PDs and secrets. A shared disk or external switch can diverge even if RAM succeeds.|M6 requires an explicit VMM state format and write fence after M5. Keep whole-board copy lab-only. Reconstructing from durable state loses volatile progress.|

CI inputs include `.github/workflows/ci.yml`, `dual-guest-qualification.yml`,
`sdk-candidate.yml` and `ubuntu-live-nightly.yml`. Local runs do not assert
hosted CI success. The test mechanism and the admitted composition must
travel together when reproducing any claim.

### December 21 update to finding 6

[Sequential ARM storage recovery](volume.md#roles-during-sequential-loss)
uses separate client credentials, exact worker keys and a peer-checked
admission socket in the Linux test harness. See
[scope.rs](../../xtask/src/qualification/quorum/supervisor/linux/storage/scope.rs),
[isolate.rs](../../xtask/src/qualification/quorum/supervisor/linux/storage/isolate.rs)
and [admission.rs](../../xtask/src/qualification/quorum/supervisor/linux/storage/admission.rs).
The [initial placement service](volume.md#initial-controller-placement)
now performs the privileged initial transactions. The limited client
can still request the allowed sequence and submit false local
receipts. Only the observer builds images in the dual trial. The
workers can write their evidence and private scratch. They remain
trusted for truthful QEMU and storage events.

The [observer](../../xtask/src/qualification/quorum/supervisor/linux/storage/decisions.rs)
now owns the retirement, writer and activation transactions in the dual
trial. Both workers have read-only quorum grants. The same placement
service handles cancellation and release after exhausted export attempts.
See [recovery evidence](results.md#observer-mediated-recovery) for
permission denials, lost replies and the original cancellation failure.
Ordinary etcd write grants would leave the compare conditions unenforced.

The observer, Linux host and bootstrap keys remain privileged. A
compromised observer can forge decisions. Worker-supplied evidence
can misrepresent local activity even with a valid peer PID. Impact
remains critical with high confidence and P0 priority. Move checks
to independently managed hosts and repeat denial and partition tests
with independent fencing before relying on remote admission. Losing
the observer or its host can still prevent recovery.

### Follow-up on gateway authority

|Finding|Boundary and impact|Risk and confidence|Remediation and verification|
|---|---|---|---|
|Connected monitor inherited by the gateway before exec in 9fd1149652|A compromised gateway could control the entire assigned emulator outside its permit protocol. Host socket restrictions did not remove the existing descriptor.|High severity, high confidence, P0 in the supervised emulator lab|Keep monitor custody in the supervisor. A proxy would add parsing and policy surface. Require Linux procfs, per-incarnation quorum consumption and [leak and withdrawal checks](runbook.md#test-supervisor-monitor-custody). The new handshake requires matched supervisor and worker builds. ARM operator CC moved separately below.|
|ARM operator descriptor in [the gateway](../../xtask/src/qualification/quorum/membership/gateway.rs) at f8218912bf|A compromised worker could bypass admission and use the guest root console. A grant withdrawn after the worker read could still run.|High severity, high confidence, P0, Linux gateway to supervisor|Retain CC alongside QMP, consume guest issue once, and [test descriptor leaks and revocation](runbook.md#test-supervisor-console-custody). Requires procfs and matched binaries. A scoped target capability remains preferable for independent hosts. Supervisor compromise still bypasses policy.|
|[Managed supervisor loss](roles.md#managed-supervisor-loss) after grant consumption|An interrupted launch can leave a durable reservation, stale credentials and an uncertain disk. A blind retry could duplicate writes.|High severity, high confidence, P0 between controller, voters and writable guest storage|Use an independent local exit observer and conditional quarantine. [Kill the supervisor](runbook.md#kill-the-managed-supervisor) and reject changed claims and disk corruption. Requires Linux subreaping and intact private voter directories. Retaining a slot sacrifices availability. Remote storage fencing and a separate recovery identity remain open.|
|Managed recovery at ee53709771 reused the failed supervisor's client trust|A copied controller or root key could write after the original process tree was reaped. The observer could use one administrative identity for both decisions.|Critical severity, high confidence, P0 at renewed client and voter listeners|[Rotate before reopening](roles.md#authority-after-a-managed-supervisor-crash), test all retired clients, inject stale root trust and grant exact keys per operation. Requires intact local voter state and host custody. Losing the new keys or interrupting offline rotation can prevent recovery. Independent recovery hosts and online rotation remain open.|
|Temporary recovery clients at 687cc8efda shared a directory with root keys|A client compromise could read a stronger credential and exceed its exact role. A false publication receipt could trigger premature replacement boot.|Critical severity, high confidence, P0 at the observer to client boundary|[Confine each request and confirm quorum state](roles.md#confined-recovery-clients). Test extra credentials, inherited descriptors, skipped revocation and changed disk metadata. Requires Linux gateway filters and a trusted launcher. Administrative commands and the observer retain broad authority.|

### PC99 full-HD and storage exposure

High impact, high confidence in the lab coverage gap, priority before
physical trials. A USB-only test without other disks can miss writes to
internal media, and the HP has no confirmed early console. The
[desktop test](../../xtask/src/qualification/media/desktop.rs)
now requires two disk probes, stable scanout and zero guest write and
unmap counters plus a byte comparison. A real identical-sector rewrite
must fail the counter check. See [observations](dec21/desktop.jsonl).
This is partial M1. Internal devices use synthetic contents and small
capacities. Bootable EFI volumes can change boot order. USB serial,
early DMA, firmware boot entries and the real framebuffer remain
unqualified. First physical trials require a separate plan and
authorization for media writes. Keep internal drives disconnected or
firmware-disabled where possible and retain original boot settings.

### Linux direct launcher and target evidence

High confidence, high priority. A timed-out board gate left an orphaned
QEMU in a separate process group, retaining guest state and host resources.
Linux now terminates direct noninteractive test emulators on launcher loss.
The qualification worker uses the same post-fork check. Group teardown
alone missed that boundary. A general subtree still needs the existing
guardian. [Loss procedure](runbook.md#direct-qemu-launcher-loss-on-linux).

High confidence, high impact on validation. A root-only success sentinel
could pass the ARM contract checker. The real TAP client also used a
short serial frame and skipped the slot checks on open failure.
[Target tests](../../tests/TARGET_TESTS.md) now exercise the deployed mux
contract and require the complete transcript. The exact record names
create a maintenance dependency. Review both sides together. This
reduces false passes on trusted serial capture. It confers no authority
to trust arbitrary serial producers.

### M6 retry pressure

High confidence in the observed misses, high priority for the
five-second callback target. A controller that suspends a guest too
frequently can exhaust the cut budget before a pending write drains.
The primary risk is availability at the storage handoff boundary.
Keep all write and interrupt guards. Require rollback and subsequent
source progress when every cut is refused. The [offline verifier](../../xtask/src/qualification/receiver_series.rs)
checks trusted local observations. It cannot establish remote storage
fencing, prove a producer recorded every attempt or authenticate a log.
The opt-in diagnostic changes no guest ABI or kernel authority.

### M6 source storage latency

A long refill interval can leave an accepted request outstanding while
the host retries export. This risks exhausting the retry budget or
missing the callback deadline. High impact, P1, high confidence in
measured delays and moderate confidence in scheduling as the cause.
The boundary is between the three storage services and guest VMM.
Compare [source periods](receiver.md#source-storage-scheduling) with
fixed CPU shares and check cancellation when the provider never
releases during retries. This requires the private ARM64 MCS image.
Shorter bursts may hurt throughput. Keep the current default until
mixed workload and deadline evidence supports a change. Retain the
option to cancel safely even if availability suffers.

### M6 parallel staging

An early return after a failed disk operation can leave an unobserved
RAM worker. A successful disk check can also conceal a damaged receiver
seed if the controller skips the worker result. Critical impact, high
confidence, P0 between the controller and the staged receiver. The
[opt-in trial](receiver.md#stage-a-disk-while-rereading-a-seeded-receiver)
joins both jobs, checks the paused, isolated destination and rechecks
the frame map. Reject late seed corruption while retaining staged
ownership. Serial validation remains available. The experiment needs
private memory backing and a trusted local controller. Thread overlap
can add contention. It cannot fence a remote controller or hostile host.

### M6 persistent guest writes

A single refresh below its page cap can still leave a large frozen
delta. Repeating forever can hold storage reservations. Critical
impact, high confidence, P0 on the source to standby boundary.
Bound running refreshes to three when a convergence target is set.
On repeated excess, verify the source, cancellation and capacity
release before reporting success. On admission, recheck the full
frozen memory digest. Exercise both [pressure paths](receiver.md#repeated-ram-refresh-under-guest-writes).
A page that changes back between reads remains invisible. The controller
cannot infer link speed, deadline compliance or hardware dirty rates
from tag observations. These limits cover guest RAM only.

### M6 stock application state

A PID can be reused and progress in an unrelated process can hide
lost application state. High impact, high confidence in the coverage
gap, P1 across guest scheduling, memory and descriptor restoration.
Require birth ticks as well as PID and compare a stream digest with
the result computed from the instance ID and both inputs. With a
held storage write, require the same checks on the source after
cancellation. The [stock trial](receiver.md#stock-application-stream-across-a-direct-cut)
needs BusyBox, procfs and the existing shell. A malicious guest can
forge console responses. These observations provide no attestation
and cannot authorize a transfer.

### M6 monotonic clock evidence

A backward step between uptime probes could break guest deadlines.
High impact, high confidence in this observation gap, M6 priority.
The [Linux sampler](receiver.md#linux-monotonic-clock-during-direct-transfer)
checks the guest syscall interface on both owners and counts observed
regressions. Its control page is inside guest memory. Trust the test
guest and controller for these measurements only. Sub-sample excursions,
real-time clock adjustments, suspend time, SMP skew and host downtime
remain outside this check. The new profile adds CPU load. Compare the
original network gate separately before making performance claims.

### M6 readback before import

Earlier RAM validation lengthens the interval in which a faulty or
privileged host could change the paused seed. High impact at the
controller to receiver boundary, high confidence in the exposure,
M6 priority. Keep the descriptor open and bind the readback to its
device and inode. Compare the full frame map again after disk staging.
Require a matching independent receiver export before commit. Test
corruption [before and after readback](receiver.md#concurrent-quorum-staging-and-paused-ram-verification).
These measures detect accidental changes under a trusted controller.
A malicious emulator or controller could forge both observations.
Leaving the original serial path enabled by default avoids depending
on overlap where the host cannot schedule both operations.

### M6 retry pressure

Short waits may repeatedly suspend a guest before it has time to
leave the kernel or drain outstanding work. High impact on availability,
medium confidence in frequency, M6 priority. The controller requires
a resume acknowledgement and limits suspensions to twelve. Revert to
the default schedule by omitting AOS_FP_BACKOFF. Check the
[cancellation path](receiver.md#bounded-early-fp-context-retry)
for preserved source FP state, clock progression, disk challenge,
released reservation and absence of destination execution. The
injected withholding test exercises controller exhaustion. It cannot
estimate how often the VMM itself will reject twelve real cuts.

### M6 source stop concurrent with receiver verification

A failed receiver check can coincide with successfully revoking the
only writer. High impact, high confidence, M6 priority. Keep the
receiver isolated and join the reader before returning either
failure. Require an unchanged file identity and frame map and
independently compare all final bytes after the delta. A privileged
host can still change a frame after its read. An obsolete difference
can be repaired by the delta, while a persistent discrepancy must
fail the complete frozen digest or subsequent VMM export check.
The [damage test](receiver.md#read-the-previous-ram-pass-during-source-stop)
covers an earlier corruption. It makes no claim of automatic recovery
from loss of the only current source. Preserve the serial option.

### M6 repair after detection of a damaged online image

High severity at the trusted host to receiver boundary. A partial
repair could carry obsolete bytes into a new writable guest.
High confidence in the failure mode, M6 priority. Only permit
[one full replacement](receiver.md#rebuild-a-damaged-ram-image-from-the-fenced-source)
after a complete digest mismatch on the isolated prior image.
Reject file I/O errors, changed frame maps, storage denial failures,
a second mismatch or disagreement with frozen source QMP. Retain
the source fence until the ownership protocol authorizes the new
writer. All hash checks assume the emulator and controller are
trusted. Suspected defective memory, corruption of the authoritative
source and failure of both machines require separate recovery.

### M6 retained RAM verifier

High severity at the privileged host boundary. A stale or writable
memory mapping, wrong child identity or early source loss could admit
invalid guest state. High confidence in the risk, M6 priority.
[Exercise source termination](receiver.md#source-emulator-loss-with-retained-host-memory)
with and without prior spans and with retained memory damage.
The verifier runs under the controller account, has read access
to full board RAM and must remain trusted. The mapping checks
do not sandbox the process or protect against host compromise.
A shared memory file cannot independently establish source integrity.
The strict fallback is to stop before commit. Physical host failure,
controller restart and loss of the retained descriptor remain separate
recovery problems.

### Retained file aliases during recovery

High impact, high confidence, M6. In the host recovery path,
[the verifier](../../xtask/src/qualification/handoff/checkpoint/backing.rs)
checks its own private mapping. Another writable descriptor could
invalidate the backing contents during or after a sequential read.
Digest comparison alone cannot establish continued immutability.
[Linux stop-sealed](receiver.md#kernel-seals-for-retained-board-memory)
requires full file seals before starting QMP verification. Test a
stale writable mapping and a post-seal byte flip. An outstanding
mapping blocks progress. Refuse activation in that case. The original
stop-witness path retains the old trust assumption. No mode protects
against an untrusted Linux kernel, controller or pre-seal substitution
of all evidence. Anonymous memory adds host pressure and is volatile.

### Diagnostic loader could jump on an incompatible board

High priority and confidence for boot reliability. The archived
[Pi 4B model log](dec21/pi-board/legacy-abort.txt) shows a successful
payload match followed by a jump to 0x10000000, an abort on a BCM2712
address and a restart. This was a local QEMU trial. The boundary is
between trusted firmware and the board-specific Microkit loader.
[Media recipe](../../boards/rpi5/media.mk) now gates the jump on a
Pi 5B revision after validating the payload. The [SD test](../../xtask/src/qualification/arm/sd.rs)
requires an explicit refusal on another model, and the capture checker
requires both the detected board and selection marker. Provisioning
rejects the older Pi partition. Rebuild old pairs before use. The
risk on a real Pi is refusal if mailbox discovery or environment
initialization fails. Preserve the original card and collect the
console, without forcing a manual jump.

### Direct injection bypassed ARM boot media checks

High confidence, high validation priority, medium impact for emulator
qualification. An absent loader on disk could previously go unnoticed
through every supervisor restart. The [installed path](../../xtask/src/qualification/provision/installed.rs)
checks a private desktop capture, builds pinned ARM firmware and runs
six FAT fault cases before admitting members. The [launch path](../../xtask/src/qualification/arm.rs)
requires ordered firmware, loader and runtime markers. Corruption must
stop before the application jump. The direct suite remains useful for
faster process tests but gives no ARM disk evidence. A compromised
host or console can still replace the firmware or forge output. A
different compiler may cause a safe refusal. Reproduce the pinned build
before updating any hash. Physical boot needs separate console capture.

### Replacement boot identity could drift during recovery

High severity and confidence for the lab recovery boundary, priority
before using disk-backed restarts. The earlier direct boot experiment
could not detect substitution of an installed disk. The
[observer](../../xtask/src/qualification/quorum/membership/gateway/guest/loss.rs)
now retains boot inputs and [compares](../../xtask/src/qualification/provision/installed.rs)
them across generations. Require no second launch or disk publication
after a changed boot file. The alternative is independent external
attestation and fencing, still required for hostile hosts. Fixed
profiles constrain upgrades. Same-account writers could race the file
checks. No decision survives loss of the whole lab host by construction.

### Installer authority and media selection

Critical impact, high confidence, priority before physical use.
Selecting a disk by enumeration order could overwrite the HP system
drive. The [writer](../../boards/installer/install.c) requires one
matching whole-device marker, geometry, usable firmware methods, a
zero scan outside that marker and stable enrollment. It cannot prove
that firmware exposes all disks, detect lying storage, prevent a
concurrent writer or authenticate the operator. A prepared marker is
public and copyable. Physical identification and authorization remain
separate gates. Prefer disconnected internal storage on a dedicated
provisioning host. Require the [fault suite](runbook.md#usb-firmware-inventory-and-diagnostic-installation)
and full readback again for changed firmware, sector sizes or new
layouts. Identical bytes after shutdown alone do not establish absence
of writes. The [QMP checks](../../xtask/src/qualification/provision/efi/monitor.rs)
cover guest operations at the emulated block interface only.

### M6 direct RAM scan and callback deadline · partial

High impact on availability, high confidence for the tested lab
profile, priority before a timing claim. The
[direct sweep trials](dec21/hash-pipeline/README.md) exercise
handoff/checkpoint/precopy.rs and checkpoint.rs under the Linux
controller. A correct RAM transfer can still miss the guest deadline
after repeated export refusals and the post-dispatch TCP exchange.
Moving the digest to a worker adds scheduling and buffer pressure
inside the same trusted process. Queue depth bounds memory in flight
but supplies no temporal isolation.

Keep the two full reads, final freeze and storage guards. Preserve the
sequential version as a comparison via the parent revision. Next
measure context retries and the download ACK, close and reconnect
intervals separately with pinned host resources. A tighter retry loop
can starve the guest needed for a valid cut. Require three fresh
matching workload profiles with every callback under five seconds,
the same integrity and refusal tests, then repeat on independent
hosts before considering physical support. Do not count an early
dispatch as application progress.

### M6 repeated suspension accounting · partial

High availability impact, high confidence for the AArch64 clock
profile. The final stop interval in isolation omits earlier vCPU
interruptions on refused cuts. The [replay checker](../../xtask/src/qualification/receiver_series/context.rs)
now sums the rejected intervals separately from requested waits
and the accepted stop. It validates the observed policy across
the controller trace and receipt, including a real changed wait
before granting retry coverage. The host clock and controller
remain trusted. A forged transcript can still misrepresent a run.
Keep the five-second gate open until a complete series passes.

### ARM turnover on removable diagnostics

M2 remains partial, high severity and high confidence. A client retaining
its endpoint after withdrawal could corrupt the next worker's service
state if the observer relied on caller-supplied epochs. The
[diagnostic](../../boards/rpi5/probe.c) checks static channel identity
and clears the slot. [Controls](dec21/arm-turnover/README.md) exercise
overgrant and omitted reset. Revocation depends on a trusted observer,
and debug serial is shared. Before admitting tenants, exercise endpoint
revocation, pending sends, untyped reclamation, identifier reuse and
complete frame inspection on repeated native destroy/create cycles.
Require no old access, no residue and bounded progress for an independent
client. Treat static partitioning as the fallback until those pass.

### Concurrent event corruption and direct ownership replay

High confidence, P1 for qualification evidence. Concurrent formatters
sharing a local log could splice JSON fragments. Eight concurrent writers
reproduced a parser failure. The host now serializes one complete line
before one append and retains per-event data sync. A short write or
storage error aborts the caller. Quarantine truncated logs. Use local
private storage, since the test covers neither remote filesystems nor
power loss. A single trusted collector would add queue and failure
handling obligations. This fix changes the host harness only.

The migration runtime compares restored components before activation,
but the offline timing checker accepted a changed receiver CPU digest.
The [ownership checks](../../xtask/src/qualification/receiver_series/ownership.rs)
now independently reconstruct the commitment on direct clock evidence.
A replay failure invalidates the measurement. It cannot stop a previously
activated guest. The quorum, storage fence, controller and raw evidence
remain in the trust boundary. Require a separately authenticated audit
store before relying on this history across administrative domains.

### M6 coupled retry delays

High confidence in observed delay, P1 for application availability.
Under the previous context policy, seven busy disk refusals could
push the first otherwise short CPU retry to 411 ms. The direct
[split experiment](receiver.md#direct-clock-retries-by-refusal-reason)
separates counters while preserving the cap, eligibility checks and
fence. The released-write trials reached dispatch but exceeded the
callback limit. Repeated short waits may also consume the attempt
budget before a slow backend drains. Keep the original default.
A readiness notification could reduce polling, but would need to
distinguish a backend completion from guest queue retirement and
would still require a fresh suspended-state check.

### M6 stale block readiness

High confidence, high impact if used as authority, P1 for availability.
Host backend completion can precede virtio retirement. An idle device can
also accept more work before suspension. The [v7 experiment](receiver.md#vmm-block-drain-observations)
checks a per-refusal signal from the VMM response pump and repeats the
full export predicate after suspension. A malformed generation fails
closed. The first fault injection showed that an early controller error
could bypass explicit standby cancellation. Route that error through
source verification and reservation release and test both hold modes.
The observer shares the lab controller's trust in Linux and private RAM.
For physical hosts a bounded authenticated control channel with equivalent
freshness and cancellation tests would be required. Keep this host
optimization opt-in until application timing and eligibility are reliable.

### M6 final RAM verification and staged failure

High impact, high confidence in the local measurements. The final QMP
dump consumed 387–403 ms in three ordinary clock trials. The optional
[receiver scan](receiver.md#final-receiver-backing-scan) removes the
temporary frame dumps. It retains a full post-import read and checks
the current frame map against the validated boot layout. A stale file
descriptor, changed mapping or malicious emulator could undermine
readback. Keep QMP as default and run both paths together to check
the shared-backing assumption on each emulator revision. A host with
access to both paths remains trusted. Replacing readback with a seed
digest would miss post-import damage.

A mismatch after source teardown must keep the staged owner fenced
and prevent execution. The diagnostic checks a denied write and
receiver death before failing. P1 availability risk remains until a
durable recovery image and independent admission survive this point.
The test-only byte flip requires the isolated controller's full RAM
access. Never expose it as a tenant operation.

### M6 bounded repair after source exit

High severity, high confidence on the lab path. A guest frame corrupted
between final seed verification and activation previously forced an
outage even if the rest of the machine remained intact. The optional
[protected profile](receiver.md#post-fence-ram-repair) retains a private,
synced source copy and rewrites RAM only once while the same receiver
is paused and the controller still owns the staged transfer. Both
quorum reads must match the original cut. Lost authority, damaged
control state, a second mismatch or an unreadable copy must preclude
activation. Test both backup damage and repeated receiver damage.

This adds a full plaintext guest image to local scratch, extends source
pause and increases storage pressure. Keep it disabled by default.
Destination storage, the host, QMP, trusted VMM and controller remain
inside the same failure domain. P1 recovery work still requires
independently available storage and a verified restart protocol across
loss of the receiver process or physical host. Restarting from a bare
RAM image could duplicate a writer or lose device state.

### M6 loss of the imported receiver

High impact and high confidence in this QEMU failure path. Repairing a
frame in place requires the receiver to survive. Replacing a dead process
without retiring its provider or checking the original fences could leave
an old writer or commit a stale image. The optional
[replacement experiment](receiver.md#receiver-loss-after-import)
injects SIGKILL before commitment. It waits for receiver and provider
death, checks the original cut, verifies the private inputs, boots a
separate receiver with a new volume and repeats verification. The first
attempts exposed an incorrect assumption in volume revocation that the
source lived next to the provider directory. Supply the frozen source
path from the controller and keep the replacement directory private.

This single retry requires a living controller, private copies, local
quorum and custody of the peer. It is triggered by the explicit test
profile. General failure detection, partition-safe host fencing and
cross-host failover remain P1. Never treat a disconnected QMP socket as
proof of process death. A failure after the dispatch decision requires a
different protocol because the guest may already have written data.

### Additional receiver before suspension

P1, high confidence on the Linux v7 trial. A warm spare could exhaust
capacity, reuse storage or activate on a stale admission. The
[reserved experiment](receiver.md#reserved-receiver-after-import)
checks contention before boot, distinct processes and backing files,
then slot ownership in both fence reads. The first four runs found
a name collision between the source grant file and the private VM
directory. The corrected layout leaves the grant intact. Killing both
destinations retained staged ownership until lab cleanup. Accept only
a matched admission, both ABI checks, the full writer sequence and
confirmed release. Use cold replacement if the extra capacity cannot
be dedicated in advance. Neither profile retries a committed writer.

### Spare transfer concurrency

High impact, high confidence in the local test path. Starting a writer
while a reader is outstanding could validate stale guest bytes. Retain
the staged owner and disconnected spare through both joins. No worker
owns a QMP connection. The controller checks the paused state, frame
map and imported guest digest before issuing a storage grant. Exercise
[the byte fault](receiver.md#parallel-spare-transfer) and require
the early write probe to fail. Keep the serial comparison available to
separate timing regressions from data errors. External host fencing
remains a separate requirement.

### UEFI writer could commit after late disk damage

High severity and confidence, P1 for deployment. In
[install.c](../../boards/installer/install.c) immediate per-page readback
left a window for later writes to corrupt earlier records or zero gaps.
The host hash caught damage only after firmware had replaced enrollment
with a boot header. Retain both checks and add a full body comparison
after the firmware flush. This costs one extra sequential read per
installation. [The gap fault](dec21/efi-body/README.md) must exclude
commit and reboot must refuse the partial disk.

A hostile firmware or lying cache can still return stale data. Successful
EFI flush calls on emulated USB corresponded to zero QMP flush operations.
Require independent persistence testing, target identification and a
power-loss recovery plan before any physical writer approval.

### A visible boot header can survive a failed flush

High severity, high confidence in the emulator. Before this change a
failed final flush and an unsuccessful header write shared one message.
A success message could also suggest durability on USB. The writer now
reports uncertainty for failed header flush or final readback and limits
the success message to readback. [Both UEFI targets](dec21/efi-flush/README.md)
showed a complete visible disk after an injected final flush failure.
Read and write counts alone cannot distinguish that case. Preserve the
firmware outcome and failed flush count with the digest. Physical cache
and power-loss behavior remain open. Independent recovery media and a
separately authorized sacrificial target are prerequisites for testing
them.

### ARM observer visibility and retention

**Partial, high confidence, P1.** The diagnostic observer used to expose
only aggregate loss and printable outcomes. A delayed reader could not
distinguish a denied replay from a successful handoff. The [bounded
reader](arm-checkpoint.md#diagnostic-audit-reader) now separates read
authority from worker and successor service calls. Retaining a private
copy avoids sharing writable trace pages. The collector joins the TCB
for metadata confidentiality. Its absence cannot stall publication,
but observer call processing can still consume budget. Retention is 16
events and trace loss is observable. Sustained hostile query rates,
external retention and timestamp correlation remain open. Require
bounded service latency under hostile calls and authenticated draining
before using the mechanism outside the diagnostic image.

### Receiver storage failure while paused

High severity and high confidence in the local v7 experiment. The old
receiver-first test retired QEMU before its disk service. A lost NBD
connection can leave a live board with in-memory guest state. Do not
use service death as an ownership fence. The [new control](receiver.md#storage-service-loss)
requires a withheld write, provider death, a failed read on the paused
board, unchanged disk and separate process retirement. Replacement
still requires the staged owner, a private peer, a reserved spare,
matched frozen bytes and both independent destination reads.
Without the spare the controller must withhold commit and dispatch.
This increases recovery capacity and diagnostic cost. Ordinary failure
detection outside the injection path, external fencing, lost-controller
reconciliation and meeting the five-second deadline remain open for
this case. A third board in this experiment is a separate local QEMU
process. No claim of three independent physical failure domains follows.

### M5 / M6 · Commit validation before writer grant

High impact, high confidence, P1 at the controller to quorum boundary.
The earlier quorum.rs verification got three records separately and
checked revisions without binding every payload and lease. A mistaken
privileged write with matching revisions could leave an incorrect audit
predecessor or an expiring owner. The controller could then make a writer
decision using inconsistent evidence. The [new checks](dec21/planned-check/README.md)
exercise the actual mTLS transaction and altered records. Verify each
predecessor, common modification revision and lease scope. Repeating
individual reads would still span snapshots. This change depends on the
etcdctl JSON schema and fails closed on incompatible responses. A failed
read after commitment requires reconciliation and can extend downtime.
External fencing, hostile administrators and durable recovery across
independent hosts remain outside this test.

### M5 / M6 · Ownership changes between validation and activation

High impact, high confidence, P1 at the supervisor to decision worker
boundary. A later write of identical values could satisfy the old claim
conditions despite invalidating the earlier snapshot. The claim in
quorum/decision.rs now compares all three modification revisions. Reading
again outside the claim transaction would retain the race. A timed-out
write may also commit after its caller exits. A conditional retirement
consumes any empty slot without overwriting an earlier claimant. This
trades availability for single-use authorization. The surviving supervisor,
private quorum and durable keys are dependencies. See [fault controls](dec21/readback-outage/README.md).
Physical host fencing and recovery after supervisor failure remain open.

### M5 / M6 · Releasing a reservation after the board supervisor dies

High impact, high confidence, P1 at the custody boundary. Treating a
committed guest with a consumed activation as an ordinary paused guest
would discard the distinction between a lost claim and an unused grant.
The [Linux reconciler](../../xtask/src/qualification/quorum/supervisor/linux/activation.rs)
binds release to the cut, activation value and revision, promotion audit,
old owner and any spare reservation under local process and disk fences.
An ordinary committed cleanup requires the activation key to be absent.
Keeping the reservation indefinitely is safer when custody is uncertain.
Acceptance requires both consumed dispositions, both slot counts, failed
downgrade and replay, and readback across a lost cleanup reply. New
placement after outer custody loss and host-independent revocation
remain unqualified.

### M5 / M6 · Custodian failure with an outstanding reservation

High impact, high confidence, P1 between supervisor custody and the
placement authority. Previously, loss of the subreaper after a consumed
activation left no tested release path. A timer alone cannot prove
exclusion. The [new path](dec21/custody-claims/README.md) requires an
anchored inventory, dead publisher, local process and disk exclusion
and a conditional release by a different principal. It depends on
the original store and trusted Linux host. Loss before publication,
unavailable volumes, external device fencing and restart with a new
owner after a consumed permit remain outside these trials.

### M5 / M6 · Custodian lost before publication

High impact, high confidence, P1 at the observation and release boundary.
A fresh process cannot safely infer prior disk identity and complete
process custody from surviving paths alone. The [witness experiment](dec21/custody-witness/README.md)
keeps an independent record while the parent tree is stopped and
requires actual reaping before verified release. The witness principal
cannot issue a claim or change owner. It depends on a surviving observer,
local kernel and original voters. If these conditions fail, retain the
reservation and deny relaunch. The remaining risk is capacity loss in
the absence of sufficient evidence. Continuous external fencing and
recovery after physical host failure remain open.

### M2 / M3 · Priority of an active diagnostic reader

High impact, high confidence, P1 configuration risk between the collector,
observer and two clients. Read-only audit access still lets a runnable
reader consume CPU and invoke a privileged endpoint. A full-budget reader
at priority 100 [starved the worker](dec21/arm-pressure/README.md).
Keep priority 97 and the 1 ms per 10 ms cap in boards/rpi5/probe.system.
A lower priority alone risks loss under sustained production. For a
deadline-sensitive reader, first account for observer execution and
admit both budgets. Test changes with the bounded and full-budget
variants of make qualification-arm. Their different ELF and scheduling
parameters are confined to the lab. Residual risks include scheduling
interference through the observer, metadata disclosure to the authorized
reader and event overwrite.

### M5 / M8 · Portable disk runner entry points

Medium impact, high confidence, P1 at the developer to lab handoff.
The original package copied the development CLI and trusted the caller
to supply the PC disk identity. A stale shell or a second disk and
matching hash could select a different input. Keep the desktop release
bound to the dedicated lab executable. The existing authenticated
archive procedure is still required. A compromised host can substitute
an executable and its digest together. The [package trials](dec21/disk-runner/README.md)
exercise refusal before staging, disk readback, cluster admission and
loss of the controller. Pin changes require a fresh package and retest.

### M5 · Duplicate numeric ports in the loopback quorum

High confidence, high impact on availability, P1 between the gateway
and the host voter APIs. The [captured failure](dec21/disk-runner/port-failure.jsonl)
preceded the intended boot-disk fault. Per-address socket uniqueness
alone permits overlap in a policy which limits connect by port number.
The existing gateway refused its equal-port case. Reserve six distinct
ports at creation and reject conflicting persisted values on restart.
Avoid silently renumbering a saved member. The bind handoff remains
racy on a shared host. The [tests](dec21/disk-runner/README.md) include
an actual duplicate bind, bounded exhaustion and the recorded endpoint set.

### M7 · Service unavailable after a consumed activation

High impact, high confidence, P1 at the boundary between completed
retirement and a new owner. Reusing a previously consumed permit risks
duplicate dispatch. Cleanup alone left the service down. The
[optional cold path](custody.md#cold-service-after-a-witnessed-release)
requires verified reaping, original evidence, two equal locked frozen
volumes, a known boot chain and a new admission revision. A separate
role makes the decision. Reject reordered transitions and attempts to
change disk or boot inputs. Retain a post-admission reservation on
failure. Depend on the surviving local observer and original quorum.
No automatic retry of ambiguous dispatch or physical host fencing.
