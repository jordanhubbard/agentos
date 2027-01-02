# agentOS — Current System Design

**Design baseline:** v0.11.0

**Reviewed:** 2027-01-02

**Status:** Authoritative architecture and implementation design

### Release review for 0.11.0

The [offline receiver test](docs/qualification/jan02/offline-targets/)
distinguishes three decisions. The host authenticates the received
setup and target images. The Linux installer takes local confirmation
before writing each USB file. After shutdown the host checks the held
files again, boots the PC copy twice and reads the Pi payload through
Arm virt. A positive keyboard receipt alone cannot establish target
startup. All disk identities in this test belong to disposable files.
The external Daemonarchy renderer handles presentation. Device access
and confirmation remain with the installer.

The [SSH client](tools/management/OPERATOR.md) checks the host identity,
root UID and reviewed boot in the session that starts an administrative
action. The management VM, its host and the authorized operator can
inspect sensitive data. A boot UUID identifies the manager session.
It cannot authenticate an attached UART device. Revocation affects
new logins. Rebooting the enrolled image restores the embedded key.

The default root descriptors, IPC contracts, queue layouts and kernel
sources are unchanged from v0.10.0. The opt-in PC99 pressure build
changes the admission client's loop count. The [native slot probe](docs/qualification/jan02/cm5-slot-audit/)
temporarily copies and deletes child capabilities in a diagnostic build.
It grants no additional production authority. The [fence recovery lab](docs/qualification/jan02/cm5-fence-cut/)
distinguishes a recorded assertion from physical exclusion. The earlier
migration timing results remain specific to the tested Arm profile.

### Installer monitoring

[Private SSH setup](docs/qualification/jan01/ssh-monitor/) now rehearses
USB handoff in QEMU. A separate Linux manager relinquishes the PC disk,
then collects two display snapshots during a read-only boot. The host
controls QMP and relays pixels through a virtual USB adapter. A second
channel observes an independent Arm virt machine. The SSH operator has
root authority over the manager. Neither the manager nor this simulated
capture path is a trusted measurement of physical hardware. The Pi disk
is verified as data and has no resident SSH service.

The [USB placement client](docs/qualification/jan02/usb-enrollment/) accepts
the private option 5 enrollment and an independent host file digest for
one explicit management boot. This authenticates the Linux manager.
The UART endpoint remains unauthenticated.
The [private operator archive](docs/qualification/jan02/no-com-enrollment/)
packages the SSH and placement clients separately from keys and media.

An [optional PC boot fixture](docs/qualification/jan02/pc-consent/)
checks two UEFI console keys within one timer window before loading the
fixed PC diagnostic. Its operator controls local startup only. The
remote PC admission build still depends on COM1.
A [QEMU display relay](docs/qualification/jan02/pc-consent/OBSERVER.md)
lets the SSH manager observe the armed screen and final marker. Only
the separate test harness has keyboard control.
[Menu option 6](docs/qualification/jan02/keyboard-consent/) packages this firmware path with the ordinary Pi diagnostic for the keyboard installer. It verifies refusal and startup from the received USB copy. Options 4 and 5 retain automatic PC startup and separate SSH management.
[Option 7](docs/qualification/jan02/ssh-local-keys/) adds the local PC startup check to the separate SSH station. The harness relays the prompt before key input and verifies two subsequent display samples. The SSH station has no QMP endpoint.

### Release review for 0.10.0

The [hosted installer](docs/qualification/dec31/install-menu/) takes line
input and delegates to the existing provision guardian. It creates files
in a private staging area. It cannot select a device. The PC99 survivor
and Pi admission payloads have separate firmware and message contracts.
Neither contains the external management VM. That VM grants the pinned
operator administrative authority, including access to diagnostic data.

The [migration controller](docs/qualification/dec29/live-deferred-drain/)
can wait for block progress after a first busy retry. A generation hint
only schedules another cut. The VMM still checks export state and the
controller still requires storage and network withdrawal before dispatch.
The trial assumes compatible Arm machines and trusted external fencing.

The [mixed worker profile](docs/qualification/dec31/cm5-field-recovery/)
moves verified tiles across Linux VMs. The coordinator trusts checkpoint
storage. Each worker keeps its own address space and device. Host process
controls do not establish native seL4 isolation. The diagnostic changes
grant no new default device frames, IRQs or shared queue mappings.

### Composition boundaries

Read the default device composition and VNET sections
separately from the experimental management and migration paths below.
The release review retains the existing device owners. Hosted workers,
SSH administrators and QEMU controllers sit outside the seL4 capability
boundary. See the [job recovery rules](tools/cm5-pool/README.md),
[paired timing limits](docs/qualification/dec26/trace-idle/) and
[Linux poweroff checks](docs/qualification/dec26/cm5-poweroff/).

The [NixOS generation trial](docs/qualification/dec24/nixos-kernel/README.md) preinstalls both closures on a private EFI disk. Guest root selects the generation and boot marker across planned S5 shutdowns. The two writes are independent.
The [offline GRUB trial](docs/qualification/dec24/grub/README.md) requires guest shutdown before modifying a disposable EFI slot. The single-vCPU PCI model now provides a private mode 0 PIT channel 2 countdown for polled calibration. It adds no IRQ or physical I/O access.
The [Linux ARM installer launcher](docs/qualification/dec24/arm-poll/README.md) makes io_uring setup unavailable to its AAVMF QEMU child. Startup sampling is passive until a deadline or injected pause. Only the host harness can query the private monitor.
The [ownership arbiter trial](docs/qualification/dec24/arbiter/README.md) gives a fifth management VM the only non-admin owner write role. It checks durable intent and both custody proofs after loss of both controllers and the elected voter. One Linux host still controls the disk lock, network listener and VM launches. Explicit reverse binds are restricted to the fence-lab image by build configuration.
The [live-source fencing trial](docs/qualification/dec24/resource-fence/README.md) moves the disk and public listener into separate Linux VMs. A worker cut off from management retains data links. Each server must withdraw access before publishing its proof.
The [launcher death trial](docs/qualification/dec24/launcher-loss/README.md) isolates the lifetime of the five surviving management VMs, two voters and pending SSH clients from their direct launcher. A test subreaper observes and cleans up on the same host.
The [guest fencing trial](docs/qualification/dec24/guest-fence/README.md) routes two seL4 boards through independent worker lanes. The replacement cold boots against the same remote volume while the live stale board loses block and HTTP access.
The [live resource lab](docs/qualification/dec24/live-fence/README.md) uses separate worker credentials for Ethernet and write-through disk access. A local controller must observe both resource grants before admitting the restored writer. Interrupted grants can leave the guest unavailable.
The [single-active-guest QEMU profile](docs/qualification/dec28/receiver-block2/README.md) met the five-second application deadline in three fenced Buildroot transfers. It reserves 2% of the receiver core for each of three block services by reducing the idle guest reservation. The narrowest margin was 12.352 ms. These opt-in reservations require an idle second slot and carry no physical timing guarantee.
The [local crash experiment](docs/qualification/supervisor.md) separates emulator custody from the supervisor to verify process death before releasing capacity or admitting a cold restart.
The [direct v7 recovery lab](docs/qualification/volume.md#controller-loss-after-direct-v7-pre-copy) seals the final guest state in supervisor scratch and gates a fresh execution on retirement of the old provider and absence of prior activation intent.
The [split placement test](docs/qualification/volume.md#split-placement-for-direct-v7-pre-copy) adds a second controller loss. A surviving Linux observer checks the staged fences and private seal before promotion and refuses a further execution after recovery admission.
The [retained gateway profile](docs/qualification/volume.md#retaining-a-guest-download-across-controller-loss) keeps a private network endpoint under the observer so a recovered guest can finish an existing TCP download.
The [preboot option](docs/qualification/volume.md#preboot-a-recovery-spare) assigns the reserved third slot to a blank observer-owned receiver while the source still runs.
[Direct spare restore](docs/qualification/volume.md#direct-restore-into-the-prebooted-spare) loads the sealed RAM component into isolated guest frames and checks them again before import.
The [postcommit RAM check](docs/qualification/volume.md#recovered-ram-before-writer-admission) validates the paused recovery receiver's v7 frame order and hashes resident RAM again before requesting a destination writer. It relies on the trusted observer and exclusive access to the backing file.
The [guest scheduling experiment](docs/qualification/standby.md#guest-callback-scheduling-during-direct-recovery) correlates shell and child CPU ticks with the recovered download. It changes only the test workload when explicitly requested.
The [custodian replacement lab](docs/qualification/custody.md) records a local inventory on quorum and tests a fresh process at three cold recovery boundaries.
The [quorum authorization lab](docs/qualification/roles.md) scopes each replacement identity and tests reader and publisher rotation.
The [three-voter Linux lab](docs/qualification/roles.md#voter-transport-separation) gives each voter separate API and peer keys. It tests offline replacement during a full store outage.
The [resident board trial](docs/qualification/runbook.md#balancing-with-a-fixed-resident) considers both boards’ QMP RAM reservations when moving one between equal logical hosts. Its [capacity transaction](docs/qualification/runbook.md#capacity-revision-faults) binds both reservations to the moving board’s ownership changes. The resident remains under local control.
The [pair release test](docs/qualification/runbook.md#reclaiming-a-retained-pair-reservation) uses a fresh process to reclaim RAM after certified local exit and voter restart. The release process cannot infer exit from ownership or elapsed time.
The [expiry scenarios](docs/qualification/runbook.md#pair-recovery-after-cooldown-expiry) bind release to a verified exit and the observed cooldown state. Ownership persists when the cooldown expires.
The [pinned raw export](docs/qualification/runbook.md#export-the-two-verified-diagnostic-disks) stages the PC99 and Pi 5B diagnostics together in regular files for offline preparation. Neither image installs cluster services.
The [offline UEFI inventory and writer](docs/qualification/runbook.md#usb-firmware-inventory-and-diagnostic-installation) run on a separate provisioning machine before the target boots. They use firmware services to inspect or populate removable diagnostics. A [separate read-only verifier](docs/qualification/runbook.md#fresh-uefi-disk-check) compares the installed disk to embedded records on a new firmware boot. The HP and Pi media still lack a native cluster service.
The [HP and Pi admission kit](docs/qualification/runbook.md#hp-and-pi-admission-media) pairs the Full HD desktop diagnostic with a Pi 5B build of the local Arm workload. The host checks a matching FAT, reader, U-Boot binary and payload before SD export. The emulator exercises the Pi loader's wrong-board refusal. No physical cluster service is included.

The [reviewed archive path](docs/qualification/runbook.md#expand-the-reviewed-admission-archive) pins the outer tar before extraction and reuses the EFI enrollment digest for the inner kit. Only the host rehearsal reads the bundled Pi 4 test tree. Raw disk publication follows both board checks.

The [portable admission lab](docs/qualification/dec21/archive-lab/README.md) uses that same expanded desktop for host-supervised cluster trials. Its Arm peer boots separate reviewed QEMU virt media. The Pi disk remains outside that cluster.

The [local Arm admission profile](docs/qualification/dec21/arm-flood/README.md) runs six Microkit PDs. The controller alone has the admission call channel. Each worker calls its own passive service. The manager stops the worker and service together before acknowledging eviction. It has no network membership or persistent ownership.

The optional [QEMU Arm admission port](docs/qualification/dec21/arm-port/README.md) adds a PL011 driver and a serial forwarding PD. A local operator controls the same manager through a private socket, bounded sDDF queues and the controller's protected calls. Worker code receives no serial queue or MMIO mapping. This profile requires host supervision through QEMU exit.

The [Arm quorum lab](docs/qualification/dec21/arm-authority/README.md) binds a one-use START to a host-side etcd decision over a pinned image, worker and epoch. The supervisor trusts the local serial reply for retirement. The [reconciliation suite](docs/qualification/dec21/arm-reconcile/README.md) withholds START on timeout. A delayed grant can commit when quorum returns. A durable dispatch claim prevents a second permit even if the first reply is lost. The supervisor holds every credential and socket, so the experiment does not establish independent machine identities. A [Linux guardian](docs/qualification/dec21/arm-cleanup/README.md) reaps local descendants and removes private lab scratch after supervisor loss.

The [Arm cold replacement lab](docs/qualification/dec21/arm-fence/README.md) treats UART disconnection as uncertain execution. Only the local supervisor can certify that its original QEMU child has exited. The next board requires the matching exit record and a fresh proposal. It starts with empty worker counters. The [consecutive crash case](docs/qualification/dec21/arm-repeat/README.md) binds each replacement to its own child and requires a fresh election and exit record after the first replacement dies. It preserves controller history in the same store. Running state is lost. The [operator loss cases](docs/qualification/dec21/arm-operator/README.md) move the connected UART to a disposable process. The surviving custodian holds the QEMU handle and controller credentials.

The [expanded portable kit](docs/qualification/dec21/portable-arm/README.md) packages the worker controller alongside the PC99 and Arm cluster disks. Each worker suite stages a pinned pair of FAT media and U-Boot, verifies the payload before accepting management traffic and keeps the disk read-only. These are separate emulator profiles. The worker image cannot host the managed Linux guest.

The [disk membership lab](docs/qualification/runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery) boots the expanded PC99 disk and a separate ARM virt FAT disk. U-Boot checks the ARM loader and image before entry. In managed mode it probes PCI only, leaving the MMIO block device to the agentOS driver. The Linux supervisor retains admission, credential and process custody. Cold recovery starts a fresh Buildroot guest with a verified copy of the previous volume.

For installed membership and gateway profiles, the [enrollment check](docs/qualification/dec23/enrollment/README.md) binds a client certificate and boot media to the node name at admission. The lab retains the records across a restart of all three voters within one supervisor lifetime.
The [cold supervisor lab](docs/qualification/dec23/cold/README.md) keeps the operator outside the recurring launcher. A leased grant and both retired generations are compared at reservation. Ownership and replay markers outlive the lease. The local operator retains the voter directories and controls recovery.

During [supervisor loss](docs/qualification/runbook.md#disk-lab-without-a-checkout)
an outer Linux process retains the boot files and their expected hashes.
Only after local process exit, renewed authority, quarantine and media
verification may a replacement boot. The portable runner uses this same
path with two pinned ARM virt profiles and one PC99 disk.
The [witnessed recovery trial](docs/qualification/custody.md#cold-service-after-a-witnessed-release)
uses a separate owner generation to boot from frozen storage after
verified local process loss. The original activation stays consumed.
The [dedicated runner](xtask/src/qualification/lab.rs) fixes the
desktop digest for all four suites and both guardian entry points.
Only the trusted Linux account should invoke its internal helper roles.
The [desktop rehearsal](docs/qualification/runbook.md#full-hd-desktop-rehearsal) binds a full-HD PC99 variant to a distinct boot partition. The host checks emulated SATA and NVMe traffic while booting read-only USB. This changes no target authority.
Linux noninteractive board and TAP test launchers [bind direct children to launcher lifetime](docs/qualification/runbook.md#direct-qemu-launcher-loss-on-linux). ARM target acceptance checks the entire service transcript, including output through an independent serial slot.
The [Linux per-board gateway](docs/qualification/roles.md#confined-per-board-gateways) receives neither QMP nor the ARM operator console. The supervisor claims each pause or guest creation once on quorum before acting.
The [managed supervisor recovery lab](docs/qualification/roles.md#managed-supervisor-loss) reopens the three voter directories only after local process fencing. A cold replacement consumes a verified private disk copy under a new generation.
The [recovery observer](docs/qualification/roles.md#authority-after-a-managed-supervisor-crash) replaces voter and client credentials before reopening the store. Temporary principals perform quarantine and disk publication separately.
Each [temporary recovery client](docs/qualification/roles.md#confined-recovery-clients) executes under Linux filesystem and socket restrictions. The observer checks publication directly on quorum before replacement boot.
The [Linux lab guardian](docs/qualification/runbook.md#linux-lab-cleanup) owns temporary files and reaps descendants if the launcher or scenario dies. It has no role in admission or quorum decisions.
The [receiver scheduling experiment](docs/qualification/standby.md#receiver-scheduling-and-native-ipc) shortens refill periods on selected services while preserving their CPU reservations. Optional C and Rust test PDs exercise IPC during guest activation without a network attachment. Default scheduling is unchanged.

The [serial pressure verifier](docs/qualification/dec26/trace-blend/)
checks the root's scheduling receipts. An additional experimental
binding, priority override or short-period configuration invalidates
an ordinary run. The paired pressure profile also requires the expected
refill counts and rejects conflicting parent and serial reservations.
These checks establish consistency of the captured configuration.
They cannot identify the scheduling context used on every IPC.
The [busy storage trials](docs/qualification/receiver.md#retry-after-an-in-flight-block-write) vary only the host delay before retrying a refused cut. Source execution resumes after each refusal. Admission still requires a newly validated export.
The [lifecycle notification lab](docs/qualification/notifications.md) uses a separate authenticated stream for each reader generation. Its observer receives a bounded subset of host lifecycle events.

[December 20 lab profiles](docs/qualification/arm-checkpoint.md) separate the native
AArch64 image, the five-PD Pi diagnostic and single-guest export.
The [stopped receiver](docs/qualification/receiver.md) imports RAM, register,
interrupt and queue state into fresh seL4 objects without running the guest.
The [RAM copy path](docs/qualification/standby.md#overlapping-frozen-ram-dumps-with-verification) overlaps sequential QMP dumps with ordered SHA-256 readback while the guest is stopped.
The [fenced v7 pre-copy lab](docs/qualification/receiver.md#file-backed-v7-pre-copy) can also read guest frames from private Linux host storage while the source runs. Only the final stopped scan can enter admission.
The [direct sweep](docs/qualification/receiver.md#direct-sweep-timing) overlaps patching with ordered source hashing and a separate paused receiver readback. This optimization runs in the trusted host controller.
The [paused receiver scan](docs/qualification/receiver.md#final-receiver-backing-scan) optionally reads the final v7 guest frame contents through the same local backing descriptor. QMP still supplies the post-import frame map and control state. Only a full match can proceed.
The [planned v7 validation path](docs/qualification/receiver.md#planned-parallel-validation) overlaps two reads of the paused guest. After the ownership change, the controller checks owner, cooldown and audit in a single etcd read transaction before granting a writer.
The [replacement controller](docs/qualification/controller.md#revision-bound-claims) binds activation to the exact owner, audit and cooldown revisions. A timed-out claimant receives no dispatch. The supervisor retains any existing claim and permanently closes an empty slot.
The [local supervisor crash experiment](docs/qualification/supervisor.md#consumed-activation-slots) keeps the consumed activation record across a board supervisor crash. A surviving custodian verifies local process death and disk custody before releasing the reservation.
The [published custody inventory](docs/qualification/custody.md#consumed-slot-after-custodian-loss) lets a fresh process complete reservation cleanup even after the subreaper dies. The original voters, Linux host, private disks and credential administrator must survive.
The [independent witness](docs/qualification/custody.md#witness-before-custodian-publication) can instead inventory a stopped process tree while a receiver is still alive. A surviving subreaper checks termination before publishing that observation for conditional release.
The [installed pair observer](docs/qualification/dec23/cold/README.md#independent-live-observer) pins a launcher and both QEMUs while alive. After operator loss it can publish a proof only when all three handles show exit and reap and the quorum still names the same owner and pair.
The [installed monitoring service](docs/qualification/dec24/installed-service/README.md) keeps a confined pair running across monitor loss and quorum restart. The monitor role reads a health receipt and requests a new probe. Only the administrator issues a drain.
The [per-node custody experiment](docs/qualification/dec24/node-agents/README.md) runs a separate confined worker for each installed board. The surviving worker handles probes while the Linux subreaper verifies emulator exit and the controller replaces its peer.
[Worker credential replacement](docs/qualification/dec24/node-agents/README.md#credential-replacement) removes the lost identity’s quorum role before retirement. The issuer checks the fenced token and enrollment revision before giving the role to a distinct certificate identity.
[Issuer recovery](docs/qualification/dec24/node-agents/README.md#recovery-after-issuer-loss) records authorization with the enrollment. Under one trusted administrator, a fresh process can distinguish a missing grant from an existing one after voter restart.
[Competing issuer processes](docs/qualification/dec24/node-agents/README.md#competing-rotation-issuers) must acquire a non-expiring quorum claim for the pending change. Only its holder may complete that change. The local harness tests conditional release after a confirmed exit at a quiescent point.
The [in-flight grant test](docs/qualification/dec24/node-agents/README.md#grant-interrupted-in-flight) also retains the claim through client death and voter restart. Recovery reads the role from each endpoint before deciding whether another grant is needed.
The [protected receiver](docs/qualification/receiver.md#post-fence-ram-repair) retains a checked source RAM image until the local handoff ends. It can repair RAM once on the same isolated receiver before granting execution.
The [receiver loss experiment](docs/qualification/receiver.md#receiver-loss-after-import) retires a paused receiver and its volume service before creating a new pair. The controller retains the guest handoff and its isolated network peer across the process change.
The [pre-grant loss trial](docs/qualification/dec24/live-cold/README.md) cold boots from verified disk only while the trusted controller can prove local process exit and the quorum confirms no storage grant or dispatch. It loses guest RAM and active connections.
The [grant-loss trials](docs/qualification/dec24/grant/README.md) revoke the
local disk key after killing the paused receiver. The recorded grant alone
blocks frozen restart, even before dispatch intent.
A surviving local supervisor can instead [retire a paused grant](docs/qualification/dec24/grant-recovery/README.md). If intent is already recorded, [cancellation](docs/qualification/dec24/intent-cancel/README.md) also requires uninterrupted control before the first resume, child exit and storage revocation. A replacement cannot infer nonexecution from the log.
The [reserved variant](docs/qualification/receiver.md#reserved-receiver-after-import) pays for a third board during source execution. It transfers the frozen guest to that paused board only after retiring the first destination and rechecking the fence.
The [parallel option](docs/qualification/receiver.md#parallel-spare-transfer) overlaps spare RAM and disk staging and then runs both final RAM readers together. The controller joins the workers before advancing either barrier.
The [storage loss experiment](docs/qualification/receiver.md#storage-service-loss) keeps the imported guest paused while its NBD backend fails. It checks the failed read, retires the board, rechecks ownership and uses a separately admitted spare. The controller can copy rescue RAM during the frozen source sweep.
A [paced retry experiment](docs/qualification/receiver.md#paced-fp-context-export-retries) changes only host wait intervals after a resumed FP-context refusal.
The [v7 block drain experiment](docs/qualification/receiver.md#vmm-block-drain-observations) lets the trusted controller poll a VMM generation before requesting another suspension. It changes neither the exported guest state nor the conditions for admission.
The [quorum timing check](docs/qualification/receiver.md#quorum-transaction-exit-waits) records the local exit wait and validates the direct transfer transaction sequence through dispatch intent.
Optional [guest shell counters](docs/qualification/receiver.md#guest-shell-counters-on-direct-migration) sample the HTTP job within the controlled Buildroot workload.
Its [private relay](docs/qualification/standby.md#cumulative-download-acknowledgement-and-receiver-scheduling) correlates download acknowledgement and close with callback startup and optional host CPU measurements.
The [live FP diagnostic](docs/qualification/receiver.md#live-fp-state) exposed
loss of Q0 through Q31, FPCR and FPSR during independent v5 handoff.
The v6 positive control restricts capture to a fixed probe loop.
The [v7 experiment](docs/qualification/receiver.md#address-independent-el0-handoff)
accepts aligned AArch64 EL0 cuts without a workload signature and checks
register state on the guest TCB before activation. An asserted unmasked
virtual timer at source capture requires another suspension attempt.
The [IRQ retry probe](docs/qualification/volume.md#source-interrupt-retries)
observes the source GIC shadow during a stopped v7 export. It varies
only the host wait after resuming an occupied source. The controller
cannot clear a pending interrupt or admit a cut using this hint.
An [optional timer wait](docs/qualification/volume.md#v7-timer-maintenance)
uses the first successfully handled virtual timer maintenance fault
after a refused source resumes. It provides timing evidence inside the
existing private QEMU boundary. It grants no access to the receiver.
Console RX and TX share a level interrupt. The emulated device retains
the queue cause when the virtual GIC already holds the interrupt. The
Arm MMIO acknowledgment callback reasserts any outstanding level after
the previous list slot is released. See [console checks](docs/qualification/volume.md#console-interrupt-coalescing).
The [supervised clock profile](docs/qualification/volume.md#guest-clock-under-supervised-timer-pressure)
preserves the guest's initial monotonic sample through worker loss.
The supervisor compares the guest process counters after recovery.
The clock evidence is diagnostic and never authorizes ownership.
An [optional Linux test process](docs/qualification/volume.md#guest-timer-pressure-and-fin-loss)
exercises timer wakeups across the cut. A private relay fault can
withhold a single FIN acknowledgment. The observer compares TCP
sequence numbers locally and exports aggregate retry timing.
The [offline loader](docs/qualification/receiver.md#retain-and-inspect-a-complete-v7-guest-cut)
can also check the original v7 guest cut on a fresh board. It runs a
bounded register-transfer routine without activating the workload.
The [direct pre-copy archive](docs/qualification/receiver.md#archive-a-staged-direct-v7-transfer) can also reconstruct that guest-only package from the paused receiver before ownership transfer.
The snapshot carries no authority to write or run. Kernel-mode cuts,
untrusted workloads and physical migration remain unqualified.
The [planned live series](docs/qualification/dec21/live-migration/README.md) checks bounded pre-copy, retained TCP, disk visibility, timer progress and ownership before dispatch under concurrent guest writes.
The [ARM live repair series](docs/qualification/dec24/live-repair/README.md#synchronous-startup-results) checks one full RAM repair on a paused QEMU receiver before commit. Timing evidence applies only to the measured Buildroot profile on one Linux host.
The [management guest](docs/qualification/dec21/management/README.md) provides an out-of-band SSH root shell for EFI and runtime diagnostics. Only the ARM virt runtime profile attaches the private command UART.
The [staged v7 recovery trial](docs/qualification/receiver.md#staged-v7-register-recovery)
allows one pre-admitted spare after a damaged register readback.
The controller reaps the rejected board and verifies the original
fence and reservation before importing the same cut on the spare.
This trial requires a surviving controller and an intact local cut.
The [bounded reload experiment](docs/qualification/receiver.md#reload-after-two-rejected-register-banks)
can reuse the vacated reservation after both receiver processes have
exited. A one-use quorum transition from staged-1 to reloading-1
prevents the earlier commit path. The trusted controller verifies
a private snapshot against the fenced cut and boots a fresh board
with an isolated NIC. Only matching readback and target-2 ownership
allow connection and execution. No lease expiry enables a restart.
When both reload and retention are requested, the controller
[publishes a second copy](docs/qualification/receiver.md#retention-during-reload)
of the fenced cut before corrupting the test receivers. The recovery
copy stays in scratch. The retained copy survives scratch cleanup
and supports stopped inspection only. Both depend on trusted local
storage and can be lost together.
The [import mailbox](docs/qualification/receiver.md#receiver-publication-order)
can carry the next request as soon as the VMM publishes a response.
Import and re-export retain their own completion status locally.
In [v7 storage recovery](docs/qualification/volume.md#recovery-state-integrity),
the isolated receiver samples the stopped guest again after ownership
commit. Only the trusted FP capture stub receives guest CPU time during
this check. The controller verifies the translated timer, CPU, FP,
device and interrupt state, then scans guest RAM before granting writes.
The [timed recovery experiment](docs/qualification/volume.md#timing-recovery-from-a-storage-grant)
overlaps private checkpoint file preparation with storage retirement.
A direct transfer keeps the RAM descriptor pending until custody checks
pass. The optional shorter VMM scheduling period preserves its CPU share
and leaves the guest's period unchanged.
If clean suspension attempts run out before fencing, the controller
reaps both receivers, checks the resumed source and releases the
cancelled owner and its spare reservation in one transaction.
The [v5 receiver](docs/qualification/queue-cut.md) validates posted writable
buffers, restores the console receive cursor and checks network identity.
It rejects occupied hardware interrupt slots. The separate
[independent execution experiment](docs/qualification/execution.md) starts
the transferred Buildroot shell in a fresh seL4 VMM. The
[prepared receiver](docs/qualification/standby.md) can overlap blank
board startup with source execution while keeping the receiver isolated
until ownership commit. An optional third 2 GiB slot keeps another
blank receiver paused through the first receiver’s staged loss. Only
the surviving receiver may activate after fencing. The private
[HTTP relay](docs/qualification/standby.md#timing-the-split-http-transaction)
records bounded timing metadata for this guest after commit. Whole-board handoff
remains a separate control. These profiles do not change
the release descriptor or qualify physical deployment.
The [post-v0.8 qualification audit](docs/qualification/audit.md) records
the tested variants, authority matrix, failure modes and source boundaries.
The [rebuild procedure](docs/qualification/runbook.md) fixes diagnostic image metadata and remaps compiler paths. The [qualification ledger](docs/qualification/results.md) is separate from
the release record. Its UEFI media install only the generic PC99 diagnostic.
Only that diagnostic build lets root paint a fixed startup pattern through
the firmware framebuffer after manifest verification and five successful
TCB starts. The [PC99 service diagnostic](docs/qualification/runbook.md#pc99-service-diagnostic)
adds a sixth PD. Its distinct pattern requires a badged completion report
after 128 entropy service calls, client suspension and deletion of both
client endpoint slots. Root trusts the signed test client to count replies.
The [revocation profile](docs/qualification/runbook.md#pc99-revocation-diagnostic)
keeps the client blocked until the service slot is deleted. Before painting
32 bars, root requires a report of a failed retry and independently checks
a badged kernel fault for an unmapped user write. Neither profile gives
the client display access. See [the authority limits](docs/TCB.md#pc99-revocation-diagnostic).
The [survivor profile](docs/qualification/runbook.md#pc99-survivor-and-portable-kit)
adds a lower-priority client with one private page at the same numerical
address. The first client cannot write there. Root measures consumption
on the first client's scheduling context and checks the second client's
progress before and after the fault. This is a short diagnostic protocol
with external timeout and no in-place domain reuse.
A separate [PC99 recreation test](docs/qualification/runbook.md#pc99-client-recreation-gate)
brings up the same signed client three times in a fixed 2 MiB reserve.
Root checks an allocation refusal, revokes the reserve, checks slot
clearance and retypes the full region between launches. A second
client tests stale and absent authority before each service batch.
Its final port read must fault. The [trust boundary](docs/TCB.md#pc99-bounded-recreation)
includes the signed test clients and external host. Only the standalone
QEMU test uses this profile.
See the [display test and limits](docs/qualification/runbook.md#pc99-display-check).
Its three-member control store and whole-board QEMU handoff are host tools.
The [offline boot installer](docs/qualification/runbook.md#install-the-two-boot-environments-offline)
creates new target-sized regular files for the PC99 and Pi diagnostic
compositions. It regenerates the GPT for the selected PC disk geometry
and retains the Pi firmware partition. The build host verifies the
boot partitions before publishing the pair. Node enrollment, durable
workload storage and membership remain outside these images.
The [diagnostic UEFI writer](docs/qualification/runbook.md#verified-body-before-boot-header) holds the enrollment page until it has compared the flushed body with every packed record and every expected zero. A separate host check hashes the entire installed disk.
The [flush error tests](docs/qualification/runbook.md#firmware-flush-faults) distinguish retained enrollment from an uncertain final header. Even two successful firmware flushes and a matching header read establish only the observed bytes.
The portable kit bundles the two compressed disks, their receipt and a
pinned U-Boot reader for ARM virt. It is published only after rehearsal
from a private copy. The reader loads and checks bytes from the Pi FAT
partition. The actual Pi firmware path is still a hardware gate.
The [compact replica](docs/qualification/dec28/compact-rebuild/) uses
the original GPT identifiers and enrollment receipt to reconstruct the
exact kit accepted by the EFI verifier. Fresh measurements stay in the
outer evidence directory. Ordinary provisioning retains independent GPT IDs.
The [portable admission lab](docs/qualification/dec26/portable-cold/)
can also restart local membership from its pinned PC99 disk and a separate
empty Arm virt image. Its Linux operator retains the voter directories,
credentials and process custody across cold launches.

The [ARM diagnostic supervisor](docs/qualification/arm-checkpoint.md#supervised-fault-probes) checks two kernel faults, requires progress against a budgeted CPU-bound child and suspends that child during the worker IPC test. It retires the worker’s service access, checks a write fault against a preallocated successor’s private page and transfers a cleared service slot to the successor on a separate channel. A separate budgeted collector reads bounded observer events by protected call. The [collector pressure test](docs/qualification/arm-checkpoint.md#continuous-collector) exercises CPU interference from this reader. The [network rollback suite](docs/qualification/runbook.md#candidate-image-rollback) keeps the host controller fixed while replacing complete AArch64 images.
The opt-in [Intel early console](docs/qualification/arm-checkpoint.md#intel-early-console-follow-up) mirrors bounded output to the existing guest serial endpoint.
The [Intel PCI profile](docs/qualification/pci.md) boots the Rocky 9.9 installer and NixOS media with guest-only console, block and network functions. Both have interactive probes. [Installed roots](docs/qualification/dec23/guest-disk/README.md) use private writable disks and externally supplied kernels and initrds. The SSH probes trust per-run host keys and use a separate loopback forward from management. The [Rocky and NixOS EFI trials](docs/qualification/dec24/disk-efi/README.md) start GRUB from an appended FAT partition and load the installed kernel and initramfs without external boot blobs. The [Rocky kernel trial](docs/qualification/dec24/rocky-kernel/README.md)
keeps two guest kernels and a fixed GRUB selector. It verified a new
initramfs with the console driver and a return to the original kernel
on the same disk. Physical acceptance remains open.
The [cold EFI transfer](docs/qualification/dec24/efi-transfer/README.md) requires an acknowledged guest shutdown before the supervisor retires the local launch path. A new VMX process boots the verified receiver disk. The original process, guest RAM, TCP sessions and device state do not resume.
The [EFI fencing test](docs/qualification/dec24/efi-fence/README.md) removes the source NBD grant under the provider I/O lock before disk copy. A retained client must fail before transfer and after destination shutdown. The local supervisor remains trusted.
The single-vCPU PCI guest can request ACPI S5. The VMM parks the guest and reports through seL4. A separate driver notification reports dual-media initialization on the qualification board. [PCI details](docs/qualification/pci.md#poweroff-and-secondary-disk-qualification) describe the authority and shutdown boundary.
The [writer experiment](docs/qualification/writer.md) resumes a periodic guest disk writer across two independent, same-host AArch64 seL4 boards. It requires private host access to both VMMs and disks.
The deployed VMM cannot export an individual guest to another host.
The [PL011 transmit path](docs/qualification/dec24/trace-uart/README.md) bounds blocked flag reads, reports partial FIFO acceptance and preserves configuration on a busy timeout. Serial enqueue does not guarantee delivery.
The Arm serial service gets 5 ms per 500 ms. The [ordinary child test](docs/qualification/dec25/trace-ordinary/README.md) gives its requester 2.5 ms per 250 ms. Each retains 1% with a separate scheduling context. Explicit receiver and pressure profiles keep their own reservations.

The [spawn helper](libs/pd-support/child_spawn.c) creates a fresh
scheduling context for each child with 10 ms per second. The first
budget becomes available again on replacement. Repeated creation can
therefore spend more than 1% across a sequence of children. The
[Arm pressure measurements](docs/qualification/dec28/trace-child-budget/)
use the trusted test parent's existing context caps to quantify that
effect. Aggregate tenant admission would need to account for launches
and replenishments across generations. The parent holds scheduling
control in this test. The child receives no such capability.

The [serial cost report](docs/qualification/dec28/trace-words/) separates
the time available after STATUS returns from measured publication cost.
It preserves each boot’s original limits. Reordering stores cannot repair
a latency target already missed by IPC return on the same schedule.
The [requester handoff trial](docs/qualification/dec28/trace-admission/)
includes the scheduling delay before STATUS and full generation time.
Its instrumented images are excluded from ordinary qualification.

In the [retained context test](docs/qualification/dec28/trace-context-reuse/),
root configures one context outside the child pool and withholds
scheduling control from the parent. The trusted parent suspends and
unbinds each child before revocation. The next child inherits the
remaining scheduling budget on that context. This profile covers
sequential replacement only. Ordinary launch policy is unchanged.

The [Arm UART input test](docs/qualification/dec24/trace-donate/README.md) checks two interrupt-driven bursts. The driver recognizes the dedicated notification by badge before interpreting message length.
The [PL011 virtual port label](docs/qualification/dec26/serial-labels/)
shows the full decimal port number on nonzero ports. Port zero remains
raw. Neither label nor payload proves sender identity.
The PL011 service now binds each open slot to the full caller badge and
checks [the full IPC header](docs/qualification/dec24/serial-header/README.md) before dispatch. Arm diagnostic clients share
the output stream. Each has its own [staging page](docs/qualification/dec24/serial-pages/README.md).
Only designated test images grant input or configuration to specific callers.
The driver [limits each receive pass](docs/qualification/dec24/serial-overflow/README.md) and reports software drops independently for each subscribed slot.
The [open limit](docs/qualification/dec24/serial-quota/README.md) counts
all ports together per caller badge and reserves capacity for diagnostics.
The child test checks peer
responses while its own object pool is exhausted.
The [child authority reader](docs/qualification/dec28/trace-short-span/)
checks the complete formatted delegation report in serial order. It
requires one child, a frame and notification, total two, zero dropped
entries and no saturation. The independent root fault message can
interleave with the report after handler installation. These checks
establish consistency of the recorded claims. They cannot enumerate
the capabilities held by a running child.

The [serial timing probe](docs/qualification/dec24/serial/README.md)
separates elapsed IPC, validation and publication, and notification time
for each mode’s slowest sample. These intervals include time off CPU.
The [paired image](docs/qualification/dec24/trace-rank/README.md) also reports the phases of the individual request that sets p99 in each mode. The host checks generation order and ties against all 100 samples. This diagnostic adds no authority or new clock reads.
The [short-period stress image](docs/qualification/dec24/peer-pressure/README.md)
uses 5 ms per 500 ms for both the test parent and serial service.
The [collector scan trial](docs/qualification/dec28/trace-chunk/) keeps
the original guest code in production. Paired replay now reports how
many ticks would need to disappear from each traced batch if direct
measurements stayed fixed. It recomputes combined ranks by generation.
Only the unmodified observations determine the cost verdict.

The [STATUS diagnostic](docs/qualification/dec28/trace-call-spans/)
times allowed and denied calls separately within each batch. The
requester records only local counter differences and publishes totals
after generation 100. No service counters or new capabilities cross
the boundary. Its extra clock reads exclude it from cost qualification.

The label “short” refers to the original one-second scheduling period.
The [paired trace experiment](docs/qualification/dec24/trace-paired/README.md)
uses one notification for two records in a finite producer. The existing
collector and normal notification policy are unchanged. Both 30-boot
profiles missed the tracing cost targets. In [three diagnostic boots](docs/qualification/dec24/trace-phases/README.md),
most batch time elapsed before notification. The breakdown includes
ordinary service work and does not isolate the extra cost of tracing.
The [in-place paired writer](docs/qualification/dec28/trace-pair-span/)
kept both releases and met batch and combined limits in three QEMU
boots. Direct costs failed in each. The writer remains experimental.
The [30-boot combination with a shared STATUS call](docs/qualification/dec28/trace-span-call-series/)
met every cost limit in two boots. The qualification tool now reports
which boots missed each limit, retaining failed launches separately.
The [paired requester and serial refill trial](docs/qualification/dec28/trace-dual-eight/)
reduced the number of retried calls in the observed sample, yet more
deliveries exceeded 25 ms. The stock schedule remains in use. Replay
requires exact scheduling records and rejects conflicting records with
extra whitespace.
The [retry observer](docs/qualification/dec28/trace-retry-clock/)
uses the pinned kernel's release comparison to separate time until
eligibility from first wake lag and subsequent delays. It runs only
in private host diagnostics and grants no new authority to the PDs.
The [20 ms requester trial](docs/qualification/dec28/trace-request20/)
kept the same 4% CPU share. Shorter waits came with more retries and
higher total delay. The stock requester retains 2 ms every 50 ms.
Pilot replays now check all six limits with the same integer rank
comparisons used by the full campaign.
The [fixed STATUS receiver experiment](docs/qualification/dec28/trace-idle-call/)
rejected a corrupt idle counter but missed direct cost targets in
every trial. The normal receiver stays unchanged. Qualification now
rejects conflicting PL011 records with damaged separators and parent
failures alongside claimed STATUS success.
The [scheduler probe](docs/qualification/dec24/trace-scheduler/README.md) counted release queue and idle events during both plain and traced requests. Its host access is confined to disposable diagnostic runs.
The [role-specific probe](docs/qualification/dec24/trace-identity/README.md) correlates release enqueue events with three fixed scheduling binds inside a single private QEMU process. No protection domain gains register or scheduler access.
The [release wait probe](docs/qualification/dec24/trace-wait/README.md) pairs queue entry with wakeup and dispatch around the direct call. In three private QEMU boots, both the requester and serial service exhibited release waits over 25 ms. Host times include QEMU descheduling.

This document describes the implemented system and its supported composition
boundaries. It replaces the original March 2026 vision document, which remains
in Git history. Review and update this design for every release, including
patch releases, following [the release protocol](docs/RELEASES.md).

`DESIGN.md` is the architecture authority. [TCB.md](docs/TCB.md) is the binding
inventory of device, IRQ, guest-execution and shared-memory authority, including
revision-specific qualification limits. Wire and queue headers define the
actual interfaces. These sources must agree; resolve discrepancies before
shipping. [ROADMAP.md](docs/ROADMAP.md) records future work, not implemented
behavior. [CHANGELOG.md](CHANGELOG.md) records release changes.

## 1. Purpose and execution model

agentOS is an I/O and isolation operating system built on seL4. It owns host
devices in separate user-mode protection domains (PDs), multiplexes their I/O
through explicit queues, and runs Linux and FreeBSD behind emulated virtio
devices. Native application PDs can consume the same virtualizer contracts
without booting a guest OS. There is no host POSIX userland requirement.

QEMU supplies hardware stand-ins for development and qualification. Bare metal
is the deployment target. A QEMU result qualifies the recorded composition;
it does not establish support for every physical board or device.

Describe privilege in terms of the host:

| Component | Host privilege and authority |
| --- | --- |
| seL4 | Only host kernel-mode component; enforces capabilities, address spaces, scheduling, IPC and guest-execution mechanisms |
| Root task | Host user mode with initial object-allocation and capability-distribution authority |
| Drivers and virtualizers | Isolated host user-mode PDs with explicitly granted resources; drivers hold their assigned hardware capabilities |
| VMMs | Host user-mode PDs with authority over their assigned guest execution and memory |
| Guest kernels | Kernel privilege within their own VMs, with no host kernel authority over PDs or devices |
| Guest applications | User privilege within their guest OS |

On AArch64, seL4 runs at EL2, host PDs at EL0, and guest kernels at EL1 in
guest address spaces. On x86 VMX compositions, guest ring 0 is distinct from
host ring 0. Host user mode still carries consequential authority when a PD
holds device, memory or guest-execution capabilities.

## 2. System composition and boot

The build selects a board, guest profiles and optional services. The root task
loads the signed embedded PD bundle and starts the configured descriptor set.
It creates private CSpaces/VSpaces, maps authorized memory, installs endpoints
and notification capabilities, and assigns execution resources. Runtime
services implement lifecycle and I/O policy using that delegated authority.

The default AArch64 composition contains 15 PDs:

| Role | PDs |
| --- | --- |
| Foundation and observations | `nameserver`, `log_drain`, `fault_handler` |
| Hardware-facing services | `serial_pd`, `net_pd`, `virtio_blk`, `cc_pd` |
| I/O multiplexing and compatibility | `net_virt`, `blk_virt`, `serial_virt`, `block_pd` |
| Guest execution and lifecycle | `guest_vmm_primary`, `vm_manager` |
| Bounded native client | `operator_session` |
| Entropy API with unavailable backend on QEMU virt | `entropy_pd` |

A dual-guest image adds `guest_vmm_secondary`. Native Rust probes, framebuffer,
input, display and fault-test PDs are selected image variants, not an implicit
part of every build. Generic x86 boot and RISC-V native-PD images have their
own descriptors; the AArch64 count and hardware assignments do not apply to
them. Firmware x86 guest compositions also provision dedicated execution
runners and per-guest resources.

The architecture-specific `system_desc_*.c` files under
[kernel/agentos-root-task/src](kernel/agentos-root-task/src/) define the initial
capability graph. The build's PD manifest must name the same selected PDs.
A compiled source or a contract header alone does not make a service live.

Signed-image verification checks the embedded manifest and each PD digest
before spawn. Vendor and machine-owner trust anchors enforce mismatches.
The explicitly selected development anchor reports mismatches without enforcing
them. This establishes image authenticity under the selected key policy, not
measured boot, attestation, or formal verification of agentOS services.

## 3. Device ownership and virtual I/O

Only the device owners listed in [TCB.md](docs/TCB.md) receive hardware frames
or IRQ handlers. VMMs and virtualizers do not gain host-device access merely
because a guest knows a virtio protocol.

```text
Guest in-tree virtio driver
    |
    | emulated device access in guest address space
    v
VMM: libvmm device backend, descriptor validation, GPA translation
    |
    | private client queue pages and wakeups
    v
net_virt / blk_virt / serial_virt: separate host user-mode PDs
    |
    | driver contract or authorized frontend queues
    v
Canonical host driver / control transport
    |
    v
QEMU hardware stand-in or a separately qualified physical device
```

The guest device is emulated at an IPA that faults into the VMM. Guest DTBs
and the x86 firmware/device model describe those guest devices. They do not
expose the host QEMU virtio transport. Guest payload addresses pass through
bounded GPA-to-host-address translation; a guest address is never assumed to
be a host pointer.

| Class | Implemented path | Boundary |
| --- | --- | --- |
| Network | libvmm virtio-net, client queues, `net_virt`, `net_pd` | Managed VNET ports use the routing graph; ordinary host-backed networking uses the NIC driver |
| Block | libvmm virtio-blk, client queues, `blk_virt`, `virtio_blk` | Slot-badged attachment binds a guest to its assigned media and bounded driver transfers |
| Console | libvmm virtio-console, `serial_virt`, separate CC frontend queues | `serial_virt` is a PD; VMM-side adaptation remains library code. `serial_pd` separately owns diagnostic UART output |
| Optional graphics/input | libvmm virtio-gpu/input, `framebuffer_queue`, `input_virt`; optional `display_ramfb` | Composition-specific queue and device ownership; external consumers use the control contracts |

Each guest maps only its own network, block and serial client pages. The
virtualizer maps the client pages required for its class. Network driver
transfer/DMA pages and block-driver DMA windows remain separate from guest
client pages. Serial contract v2 separates the two VMM clients, native operator
and CC frontend. A compromised mux therefore has broader class authority than
a compromised individual client.

Control calls negotiate attachment and report status. Packet, block and console
payloads travel through shared queues. Wakeups and their retry/notification
protocols are class-specific; use the contract and pump implementation rather
than assuming that an endpoint NBSend is a persistent notification. Badge
checks constrain attachment identities independently of page isolation.

Root grants the NIC driver a send-only notification for host RX.
Driver and client wake bits may arrive together at the network mux.
After a nonempty RAW_RECV reply, the mux owns a read-only view of the
frame until it calls RAW_RECV again on that handle or closes it. The
driver keeps the returned bytes intact across interrupts. When the
FIFO runs out of space it counts a per-client drop. An empty FIFO can
rewind at the next receive. The [ownership test](tests/platform/test_net_host_fanout.c)
delivers a second packet before the consumer loads the first one.
The driver acknowledges MMIO status before draining the used ring.
On ARM the virtio network device keeps a single level asserted for
queue and carrier causes while its virtual IRQ occupies a list register.
The [receiver experiment](docs/qualification/standby.md#receiver-network-irq-timing)
checks this path in a reconstituted single-vCPU guest.
The [receiver scheduling experiment](docs/qualification/dec24/guest-period/README.md)
reserves 36% for primary guest execution in 10 ms periods and 3%
for each network service in 20 ms periods. Initial allocation and subsequent configuration
use the same per-client contract. Ordinary images retain their
existing scheduling parameters.

## 4. VNET v2 routing and durable intent

VNET lives inside `net_virt` and introduces no hardware-owning PD. Its bounded
IPv4 graph contains VRFs, subnets, router interfaces (RIFs), ports, allowed
source prefixes, neighbors and routes. Routes reference RIFs independently of
guest NIC identity. Ports bind already provisioned queue identities to RIFs.
Deleting a VNET port does not destroy a guest NIC or retire its queue generation.

The C `agentctl` controller stores desired state on the host and reconciles it
through the operator-authorized CC relay. Root mints CC's management badge;
guest queue badges cannot query or mutate policy. The v2 control protocol stages
and validates a complete graph before atomic commit, checks revisions and
owner/generation, and supports idempotent reconciliation after lost replies.

The controller persists intent with a process lock, validated snapshots,
fsync and atomic replacement. Runtime neighbors and pending packets are volatile.
Queue detach and attach discard those caches and frame references while keeping
the desired topology. Fresh queues must resolve neighbors again.

`VNET_MANAGED_BOOT=1` quarantines guest queues until policy arrives. The controller
can replay intent after controller or target restart. Guest destroy/recreate
uses the existing lifecycle path and fresh queue bindings, independently of
routing intent. Port administrative state, start-connected intent and current
binding/carrier are separate states.

The graph is bounded to 96 records and the current provisioned queue set.
Addresses may overlap across VRFs. Forwarding includes IPv4 next-hop resolution,
TTL/checksum handling and source-prefix enforcement.
Stateless IPv4 ACLs attach to ports, RIFs and VRFs in either direction.
Source authorization precedes ingress policy. Delivery requires every
applicable list to allow the packet. Decision counts are revision-scoped.
Fixed DHCP reservations bind explicit source grants to a port. Local DNS A
records bind to a RIF. Both use existing queues and the durable graph.
Physical uplinks, NAT, dynamic DHCP pools, DNS forwarding, IPv6, overlays,
dynamic routing and HA remain outside this
release. Legacy networking remains the default without managed boot or an
explicit boot graph. V2 replaces the v1 API and boot layout, requiring rebuilt
callers and converted policies. There is no automatic v1 import.

[VNET.md](docs/VNET.md) defines the object model, complete CLI, migration,
authorization, recovery and packet-processing limits.

## 5. Guest lifecycle and operating-system profiles

External tools use the framed CC control API. CC validates its connection's
authority envelope and public guest handles, then calls `vm_manager` for dynamic
lifecycle operations. The manager binds each configured slot to its coordinator
and validated returned guest identity. A public handle is not a backend slot
or an authority capability. CC retains some direct VMM capabilities, so the
actual descriptor, not a simplified routing diagram, defines its authority.

VMM coordinators own their guests' execution objects, memory mappings and device
state. Suspend/resume changes guest execution without lending authority over
another guest. Managed destruction retires the guest's execution, RAM and private
queue capabilities. Supported reconstruction paths allocate fresh backing and
reject stale public handles. Capability retirement, retained disk identity and
reset of volatile emulation state have separate assertions.

[Guest profiles](docs/guest-profiles.md) are declarative host-side inputs:
pinned kernels/media, placements, DTB or firmware choices, acquisition recipes,
boot interactions and acceptance steps. Rust tooling validates and compiles
bounded target manifests. The target does not interpret TOML. Scenarios compose
profiles; changing guest distributions does not create a new host driver stack.

The default AArch64 release scenario pairs pinned Debian with FreeBSD 15.
Debian acceptance checks systemd's active `multi-user.target`. FreeBSD acceptance
checks normal boot flags and a console login after rc startup. Both run declared
SSH terminal, identity, filesystem/process, network and package checks. FreeBSD's
DVD root and bounded writable RAM mounts remain ephemeral live media.

The [compute pool fixture](docs/qualification/dec26/cm5-sel4/) places one
Linux worker behind the primary VMM. Its private QEMU link terminates at
net_pd. The guest process authenticates to the external coordinator with
a disposable slot credential. The guest kernel retains access to that key.
TLS membership conveys no seL4 capability. Native compute admission and
accelerator isolation remain outside this test.

Hosted coordinators verify a full map in private storage before copying
it to the caller. [MPI rank zero](docs/qualification/dec28/cm5-mpi-output/)
trusts the MPI group and checks both local and remote tiles.
The [TLS coordinator](docs/qualification/dec28/cm5-publication/) also
rechecks contributor authority before publication. A rejected map leaves
the caller's array untouched. The final copy requires exclusive access
and can be interrupted by a crash.

The [TLS workers](docs/qualification/dec28/cm5-request-frame/) check
for surplus decrypted bytes in the final record of each command before
acting on it. This includes policy changes and gateway retirement.
Commands can span records. This check does not establish when a peer
sent a subsequent record.

An idle worker can wait 120 seconds for the first command byte.
After reading it, the [worker deadline](docs/qualification/dec28/cm5-command-clock/)
covers the rest of the header, the tile input and the response.
Receiving the header no longer starts a new 30-second interval.
Policy reception and finish admission use the same rule. The
coordinator measures its own deadline independently.

The [TLS coordinator](docs/qualification/dec26/cm5-members/) requires
one DNS role per leaf and a different public key per role. It keeps each
successful enrollment across socket loss. A checkpointed job publishes
its ordered certificate fingerprints and a [random job ID](docs/qualification/dec26/cm5-job-records/)
before dispatching work. V2 binds both tile and revocation records to
that ID. Whole-directory clones share an identity and still need external
fencing. V1 jobs require their original executable. On restart
the coordinator checks its own certificate before listening and each
worker's credential before sending a welcome. Initial enrollment trusts
the job CA. The roster cannot determine how many physical boards hold keys.
The Linux TLS pool [checks certificate dates](docs/qualification/dec26/cm5-expiry/)
again at work boundaries and [after signed policy refresh](docs/qualification/dec28/cm5-policy-expiry/).
A stopped worker can lose authority during an
assignment. Only pure work can be retried after its connection closes.
The [signed list profile](docs/qualification/dec26/cm5-revoke/) adds
local revocation checks to both sides of TLS. A checkpointed coordinator
persists the latest verified list number and digest. The management
environment must deliver fresh lists independently to every member.
Policy refresh and application verification can block. The TLS runtime
[checks elapsed time again](docs/qualification/dec26/cm5-deadlines/)
before dispatch, execution and result acceptance. A retry can overlap
with work that already started on a disconnected worker.

The [persistent worker profile](docs/qualification/dec28/cm5-worker-claim/)
claims its TLS leaf certificate before restoring policy. Linux prevents
two participating supervisors in one network namespace from holding
the same claim, even with separate state directories and coordinators.
Other hosts and network namespaces need independent fencing.

For [issuer-controlled starts](docs/qualification/dec28/cm5-worker-permit/),
a persistent Linux worker checks its enrolled leaf and consumes one
etcd epoch under that fingerprint before probing devices or connecting.
The coordinator's grant remains independent. A stopped participant can
retain authority after consumption. No expiry or automatic takeover
follows a lost response. The operator must fence before regrant.

The [v2 worker profile](docs/qualification/dec28/cm5-bind/) binds the
start transaction to a specific coordinator leaf and checks that leaf
during TLS verification. A supervisor cannot spend a different
coordinator's grant with its current enrollment. A TLS mismatch after
consumption leaves the epoch spent. The same coordinator can still
request different jobs within its existing service authority.

The [two-kernel race](docs/qualification/dec28/cm5-worker-race/)
exercises that start transaction from two independent x86 Linux
guests with the same certificate. Their local locks are independent.
The losing guest must see an already consumed grant before any
coordinator traffic. The winning guest supplies one slot in a six-worker
CPU job. All machines and voters in this regression share a host.

The [mixed worker run](docs/qualification/dec28/cm5-worker-fleet/)
gives each of the six slots its own Linux kernel, worker certificate
and scoped start grant. The host coordinator pins the AArch64 and
x86-64 worker binaries by slot and checks one distributed stencil
against a serial reference. Jobs exchange tiles over TLS. Each worker
keeps its own address space and executes its native instruction set.

The [v3 Linux fleet](docs/qualification/dec28/cm5-fleet-scope/)
consumes one coordinator start before listening and one start per
worker before device probes. The TLS hello binds the shader digest,
job ID and launch epoch. The worker checks the returned job and epoch
before accepting policy or tile traffic. This extends admission across
both architectures without transferring local kernel capabilities.

The [bound Linux workload](docs/qualification/dec28/cm5-fleet-limits/)
declares a finite sequence of map profiles in the linked application.
Each supervisor checks map, stage, partition and input format before
launching a tile. A single worker accepts at most 144 stencil tiles
or 48 Mandelbrot tiles per session, even with a faulty coordinator.
The coordinator still owns assignment across workers and result credit.

The [mixed compute run](docs/qualification/dec28/cm5-fleet-vulkan/)
applies the same grant check to a CPU map followed by a Vulkan map.
In the [v4 Linux fleet](docs/qualification/dec28/cm5-mixed-confirm/),
map completion and worker finish acknowledgements are separate outcomes.
If one worker dies mid-reply, a peer may finish its pure tile. The
coordinator still exits 3 with the dead worker's bit unconfirmed.
An acknowledgement only records protocol completion. Physical fencing
requires independent evidence.
The [Linux readiness barrier](docs/qualification/dec28/cm5-fleet-ready/)
defers the driver and shader probe until the live coordinator,
launch scope and first signed policy have passed validation.
With one driver manifest absent, all six workers may join TLS but
the failed worker cannot acknowledge readiness. No map can start.
A failed probe still spends its
grant, so replacing the driver alone cannot authorize another start.

The [worker loss tests](docs/qualification/dec28/cm5-fleet-cut/) separate
retry within an authorized map from admission to the next map. A surviving
ARM worker can recompute a pure tile after an x86 worker dies mid-reply.
When signed policy synchronization is enabled the coordinator checks for
every connection before distributing the next revision. A known gap stops
the map and triggers best-effort TLS shutdown on surviving connections.
Connections can still fail during distribution.

[Optional protocol v4](docs/qualification/dec28/cm5-confirm/) separates
verified map output from worker finish confirmation. Six independently
challenged TLS streams share one final deadline. A signed Ethernet
gateway acknowledges only after the board returns a valid terminal reply.
The coordinator trusts that gateway. A missing acknowledgement leaves
the slot unconfirmed even when every tile is correct. Operators remain
responsible for fencing before reuse.

[Native v4 quorum recovery](docs/qualification/dec28/cm5-quorum-confirm/)
binds the selected wire profile to the worker enrollment, grant values
and saved roster. Start keys remain shared across versions to prevent
epoch reuse. Recovery can verify every saved tile while returning
unconfirmed slots. A parked board has no assigned work and rejects the
end command. The [retirement exchange](docs/qualification/dec28/cm5-retire/)
lets a parked parent close its signed session without a tile dispatch.
The gateway [rechecks coordinator authority](docs/qualification/dec28/cm5-retire-policy/)
after waiting for a denial and before sending retirement. Revocation cannot
recall a command already sent or fence a disconnected board.
The distinct reply grants no computation credit. Missing or invalid
replies leave that slot unconfirmed. The local test launcher reaps each old process before
moving checkpoint state to the next launch.

On [loss of the voter majority](docs/qualification/dec28/cm5-fleet-store/),
a worker cannot infer the outcome of its start transaction from a local
copy of the key. It must stop on timeout. Only a confirmed comparison
against the current grant and start record establishes prior consumption.

The [mixed Vulkan experiment](docs/qualification/dec26/cm5-sel4-vulkan/)
uses a one-vCPU Linux guest as one of six workers. Mesa executes the
shader on its CPU. Each VM logs its own tile ranges and attempts. A
host checker compares those records to the coordinator's credit for
each worker. Reissuing a pure tile recovers the result after board loss.
The failed VM and its private state are discarded.

A [late completion](docs/qualification/dec26/cm5-late/) keeps the
worker connected. Its Linux supervisor must reap the child before it
reports expiry. A clean exit observed too late grants no authority to
publish data or admit a worker. The coordinator can reissue only the
affected pure tile within the existing one-retry budget.

Hosted Vulkan workers must [verify a full shader dispatch](docs/qualification/dec26/cm5-shader-admission/)
before joining or rejoining. The application supplies inputs and expected
words without seeing topology. A passing vector gives no guarantee for
other inputs. The coordinator independently verifies returned tiles before
credit. This check assumes trusted local executables and drivers.

The separate [native CPU fixture](docs/qualification/dec26/cm5-native/)
links the stencil application into a test parent and its pure transform
into a one-page seL4 child image. The parent schedules one tile at a
time, withdraws the child mapping before checking the reply and revokes
the allocation pool between generations. A local notification completes
each assignment. There is no network endpoint in the child.

The [six-board native pool](docs/qualification/dec26/cm5-native-pool/)
connects that handoff to a Linux coordinator through six trusted gateways.
Each gateway terminates one mutually authenticated TLS connection and
owns one private QEMU UART socket. The parent accepts bounded stencil
requests via serial IPC, spawns a fresh child per tile, withdraws the
frame and revokes the child pool before returning the result. No capability
crosses the network. This test runs six independent seL4 kernels on one
host. Native Ethernet admission and device assignment remain unqualified.

The [native range check](docs/qualification/dec26/cm5-parent-ranges/)
keeps up to 24 disjoint intervals per map inside each parent. A new
sequence number cannot authorize a second execution of an overlapping
range there. Moving work to a different board after a lost reply can
still cause a second execution.

An [Ethernet test image](docs/qualification/dec26/cm5-ethernet/)
replaces each UART data connection with a private QEMU Ethernet link.
The same parent uses native client 2 through net_virt and net_pd.
The UART records independent receipts. A host verifier reconstructs
every expected Ethernet frame and checks captures on all six links.
The last hop still depends on trusted local gateways.

In the [parent isolation suite](docs/qualification/dec26/cm5-parent-faults/)
each board completes the network workload before a compiled forbidden
load or store. Root checks the resulting seL4 data fault directly on
the parent. These test images terminate after the probe.

The [signed Ethernet variant](docs/qualification/dec26/cm5-auth/)
adds per-boot Ed25519 identities to this final hop. The trusted launcher
provisions each parent through a private UART and its gateway through an
anonymous pipe. The parent authenticates the private copy of a request
before dispatch. Each reply is bound to the same slot and transport
number. The standalone diagnostic gateway requires a verified exchange
before joining the TLS pool. Signatures leave synthetic inputs and
results visible on the wire.

For Ethernet work the [gateway checks authority and the tile deadline](docs/qualification/dec28/cm5-dispatch-policy/)
again after frame preparation and before sending the execution request.
The board still trusts its gateway. Policy changes after dispatch cannot
cancel the child or prevent duplicate execution after a lost reply.

In the [v3 native profile](docs/qualification/dec28/cm5-job-scope/)
each Linux gateway consumes a separate one-use grant tied to its worker
identity, coordinator certificate, job and launch epoch. The coordinator
checks the scope digest in hello and the worker checks the coordinator's
scope in welcome. Checkpoint identity stays stable across epochs. The
quorum and restart targets [require grant configuration](docs/qualification/dec28/cm5-strict/)
in the executable. Omitting launch inputs cannot select diagnostics.
The separate diagnostic build permits unbound board access. The
[gateway authenticates the live TLS peer](docs/qualification/dec28/cm5-native-peer/)
and checks the first signed policy before opening its board socket.
It probes board readiness before acknowledging that policy. All six
acknowledge the signed revocation
policy for each map. Recovery requires fresh grants even for gateways
with no remaining tiles. These checks run outside the seL4 boards.

The [bound native gateway](docs/qualification/dec28/cm5-native-limits/)
enforces six CPU maps of 2,303 points. It independently partitions
each map into 23 tiles of 96 words and one of 95. Only a complete
tile matching the [periodic stencil](docs/qualification/dec28/cm5-exact/)
can reach the board through its work request path. The Linux fleet
uses the same check with its own map size. Both reconstruct the halo
from the initial sequence even on retry or restart. On a v3 launch
the trusted host also selects [fixed stencil admission](docs/qualification/dec28/cm5-board-scope/)
through the board's private bootstrap. The seL4 parent reconstructs
the complete tile before changing its range history or starting a child.
Even a gateway with a valid signing key cannot substitute a shifted
range or different packed samples in this mode. A compromised gateway
can still withhold work or duplicate an allowed tile across boards.

On Ethernet the gateway [checks every result byte](docs/qualification/dec28/cm5-signed-value/)
against its private tile before forwarding. A wrong value closes that
worker's stream. The coordinator can retry a pure tile once on a different
worker. A missing member still blocks the next synchronized policy round.
In the [six-board recovery test](docs/qualification/dec28/cm5-barrier/)
all five completed maps survive this refusal. After local teardown a
freshly authorized cohort restores them and runs only the sixth map.

The [gateway loss test](docs/qualification/dec26/cm5-unacked/) cuts the
trusted gateway after it verifies a native result and before it forwards
that result to the coordinator. The scheduler may run the same pure tile
on another board. Native executions and coordinator credits are counted
separately. A retry cannot establish exclusive ownership of writable state.

The [native restart exercise](docs/qualification/dec27/cm5-later/)
combines signed Ethernet with one-use etcd admission. After a coordinator
crash the local issuer requires all old processes to be reaped and checks
the saved work before issuing a resume epoch. The replacement provisions
each fresh board with new keys and the number of complete maps. That
board accepts its first assignment only for the next map. The coordinator
revalidates checkpoint contents and dispatches the missing tiles. The
exercise covers a cut after the first saved tile of each of six maps
on one host. The [partial-map tests](docs/qualification/dec27/cm5-sparse/)
also check a noncontiguous checkpoint and a fully saved job. When
there are fewer remaining tiles than boards, the launcher determines
each board's starting map separately. A board with no work remaining
rejects both tile requests and completion. Physical fencing and
independent storage remain separate.

The VNET routing fixtures are two Linux kernels booted into initramfs shells.
Their routing proof is separate from Debian/FreeBSD multi-user acceptance and
does not establish FreeBSD VNET routing. Historical managed Debian and scoped
Intel receipts establish reconstruction for their named compositions, not for
every guest or FreeBSD reconstruction.

## 6. Observability, native PDs and security boundaries

AArch64 logging uses a private 4 KiB ring per participating client, read-only
root-supplied identity/configuration, and a send-only drain notification.
`log_drain` alone maps the combined log region and drains to the serial driver.
The PL011 mux accepts up to 319 bytes per call from the root-configured
collector badge so each formatted line fits in one request. Other writers
retain the 256-byte limit. Upgrade the driver and drain together. A stalled
UART can still emit a partial line, and debug output outside the mux is
outside this serialization boundary.
With a confirmed open slot and no pending loss report, the collector
[formats the tagged line in its TX slot](docs/qualification/dec25/trace-slot-output/README.md).
It waits for the write reply before reusing that space. During channel
setup or loss reporting it keeps the next line in a private buffer.
Ring version 3 counts incomplete appends in the second header word and
preserves the page size. A notification prompts a bounded scan. The drain
attributes the reported count to the configured slot. Upgrade all producers,
root and drain together. The counter can wrap or be falsified by a writer.
Caller-provided text remains untrusted. Bounded draining and fault probes do not
establish lossless delivery or fairness under arbitrary malicious load. Other
architectures retain their documented reduced paths.

The root task publishes immutable boot observations with read-only client
mappings. CC and the native `operator_session` expose bounded observations;
they do not turn the observer into an allocator or grant it guest/device caps.
The fault handler has a private ring and a qualified storage/liveness test;
that test alone does not establish automatic crash recovery.

The native Rust test composition exercises real seL4 IPC, a private bounded
heap/executor and a native network client through `net_virt`. Separate tests
check unauthorized mapping faults and coexistence with a live Linux guest.
These are scoped native-client proofs, not a production host network stack or
a general POSIX personality. The host simulator and retired WASM/service code
are not the booted platform architecture.

The root task, drivers, muxes, VMMs and privileged control services remain
security-sensitive. seL4 enforces their configured authority; it does not
verify agentOS service logic, device firmware, the emulator, or every DMA and
side-channel assumption. Formal seL4 claims depend on the architecture and
kernel configuration. No blanket formally verified OS claim follows.

`entropy_pd` reports unavailable on the current QEMU virt composition because
it has no entropy device frame. A successful API rejection test is not an
entropy source. Measured boot/attestation and stronger recovery guarantees
need their own implementations and evidence.

## 7. Architecture and evidence matrix

The [v0.8.0 release](https://github.com/jordanhubbard/agentos/releases/tag/v0.8.0)
selects source `619652b34fa9458338fd69514773a86a167ce992`. Its attached
[receipt](https://github.com/jordanhubbard/agentos/releases/download/v0.8.0/receipt.json)
binds `make test-host`, `make gate`, `make demo-test`, and asset hashes. The
unchanged SDK baseline ships with its original v0.7.0 provenance archive.

| Scope | Evidence and limit |
| --- | --- |
| AArch64 OS and virtual I/O | Release gate: boot, host tests, guest net/block/console, authorization, observations, image verification, capability and fault-ring checks |
| ARM64 v7 source block service periods | [Private QEMU trials](docs/qualification/receiver.md#source-storage-scheduling) vary refill cadence during fenced guest pre-copy. The normal boot profile is unchanged. |
| VNET routing/control | Release gate: real CC/seL4 CRUD and two Linux fixtures; TTL 63, independent route edits, isolation, carrier, reboot/replay and reconstruction with fresh queues |
| Debian/FreeBSD multi-user | Release `make demo-test`: concurrent authenticated SSH and every declared functional assertion; ephemeral FreeBSD root |
| Generic x86 | Dedicated root-task/PD boot and signed-image checks; distinct from VMX guest execution |
| Intel VMX guests | Opt-in firmware/runner composition with dated userspace, device, SMP, persistent-storage and recreation receipts in [TCB.md](docs/TCB.md); not newly requalified hardware by the v0.8.0 guest gate |
| RISC-V | Native PD boot, no Linux/FreeBSD guests. The legacy local SDK skipped RISC-V in the release gate; supplemental boot, image and trust-anchor tests passed using the attached four-board SDK. Do not treat a skip as proof |
| Graphics/input and physical systems | Named optional-composition receipts retain their dates, source and limitations; no universal physical GPU or board claim |

Host tests establish logic and layout, source lint constrains configurations,
and target tests establish only their asserted behavior. OS claims require
`make gate`; guest-distribution claims additionally require their focused tests
and `make demo-test`. A stub VMM boot proves neither guest startup nor I/O.

## 8. Maintenance and extension rules

Update contracts before callers. New I/O must follow device owner, queue mux,
VMM emulation, guest description, host output assertions, and guest-visible
qualification. Keep ownership changes in [TCB.md](docs/TCB.md), practical steps
in the [developer guide](docs/DEVELOPER_GUIDE.md), and the architecture here.
Museum services listed in TCB.md must not be extended or silently reintroduced.

Every release preparation must review this entire design against the selected
source and evidence, update the baseline version/date, reconcile README,
roadmap and developer guidance, and commit the result through the release PR.
For a patch without architectural changes, explicitly record that the existing
design was reviewed for that patch. Update evidence scope rather than promoting
older receipts to a new revision. This is a required editorial release step;
the current Rust release tool does not automatically validate architectural
prose. Published tags and attached narratives remain immutable. Corrections
land on main and enter a later release.
