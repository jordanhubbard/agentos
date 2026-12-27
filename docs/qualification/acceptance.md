# Qualification contract

Frozen before implementation against 5f075df625. All thresholds here are
engineering targets for this campaign. A suite returning zero certifies its
named probes only. Preserve missing, failed and skipped rows in the ledger.
No permission for disk writes, reboots, production networks or firmware changes
is implied. Test machines are emulated until dedicated equipment is assigned.

|Gate|Required boundary and oracle|Failure injection and rejection criteria|
|---|---|---|
|M0|Clean checkout, SDK identity and hashes, host suite, image digest, automated boot and recorded tool versions|Reject wrong SDK, refused manifest or absent end-of-test evidence. Rebuild from empty output. Record any nondeterminism.|
|M1|Boot the removable image through UEFI in QEMU, then on dedicated PC99 hardware. Within 120 s require GRUB selection, signed bundle verification, five generic x86 PD starts, no root faults, retained serial and controlled termination.|Remove root module or corrupt a signed PD and require refusal. Fail on timeout or wrong PD count. Physical serial and cold reset remain distinct.|
|M2|Run two native domains with permitted IPC. Require kernel-attributed withheld memory, device and service denial, revocation and clean recreation. Crash and exhaust one while the peer completes 100 challenges within 1 s each. No stale authority, payload or resource growth after 100 cycles.|Failed endowment must start no child. A self-report cannot prove protection. Faulting one client must not wedge another.|
|M3|Trace authorized and rejected operations with stable workload generation, bounded queues and explicit loss. Authenticate readers. Exercise malformed frames, revoked handles, saturation and stalled collector. Compare 30 paired instrumented/control runs with median throughput loss below 5% and p99 latency increase below 10%.|Reject wrong badge, cross-ring access, reordered or silent gaps. Require forward progress while drain stalls.|
|M4|Verify pinned guest artifacts, boot unchanged kernel and userland, exercise an interactive challenge, timers, disk and network under one hour of CPU/memory load. Require cross-guest and native denials and physical DMA/reset isolation.|No emergency shell, local loopback substitute for external I/O, or unverified override. Zero data mismatches.|
|M5|Two physical nodes, authenticated membership, bounded resource reservations, serialized ownership epochs and operation IDs. Place and start through the same API. Reconcile after coordinator crash, loss and partition.|No new owner without durable fence evidence. Deny wrong principal, replay, stale epoch, oversubscription and incompatible machine.|
|M6|Stop and copy before considering pre-copy. Preserve RAM, execution, IRQ, clock, device, connection and durable write state through ownership transfer. Require monotonic guest time, matching digests and uninterrupted TCP sequence. Measure observed pause and total time, targets 5 s and 60 s for a 512 MiB guest on a 10 Gbit/s lab link.|Fail before, at and after transfer. No concurrent writers, no automatic restart after ambiguous failure. Reject unsupported devices and nonconverging live copies. Outer QEMU migration is a separate experiment.|
|M7|Sustain a load gap of at least 25 percentage points for three samples, require improvement and capacity after move, cooldown 300 s. Reject a reverse move during cooldown. After verified fencing, cold recover durable state within 120 s, explicitly losing volatile state.|No action on stale telemetry or lost quorum. Detect overload without oscillation. Exercise actual node loss separately from a clean move.|
|M8|24 h mixed traffic, ten upgrade/rollback cycles, storage-full, trace overflow, interrupted publication, restart, leak and invalid compatibility tests. Retain identities, raw evidence and operator recovery steps.|No silent loss, authorization widening, orphan process, leaked reservation or unplanned disk mutation. No release when a required row lacks evidence.|

Sequence M0 → M1 emulator → M2/M3 and M4 → M5 → M6 → M7 → M8.
Physical rows can run later without waiving them.

## December extension

|Probe|Required observation|Refusal or failure|
|---|---|---|
|ARM|Boot native QEMU through signature and live driver checks. Run 128 PPCs, two denials and one lost log write in the separate diagnostic. Verify every FAT file against its source.|Reject ordinary Pi build and QEMU log as physical evidence. Never infer physical boot from FAT checks.|
|Checkpoint|Observe CC suspension, register and ready queue export, RAM token and persisted source write. Fence before destination execution, verify TCP digest, same shell, monotonic uptime, uncached disk read and isolated new write.|Reject corrupt stage, incompatible topology, stale CC session, missing data, CPU or queue state, or changed source. Unassisted idle reconnect remains open.|
|Large initrd|Read all 228806140 bytes, execute pinned trailing userspace, exercise guest network and teardown. Keep distribution gates independent.|Reject excessive size and unrelated DMA selectors. A silent installer fails.|

### Independent stopped receiver

Before allowing any imported guest to execute, require a separate boot of
seL4 and the VMM without an incoming QEMU stream. Reap the source first.
Use the destination's own trusted frame inventory. Reject a deliberately
overlapping queue layout on target before applying state. Require full
readback of 512 MiB RAM, 36 user and 24 system register words via the
destination kernel, five ready split queues across the three new emulated
devices and an unchanged 64 MiB private disk. The test must fail on a
timeout, incomplete readback or any guest activation. Passing this step
does not authorize resumption with missing architectural state.

For v3 require the receiver to remove its guest scheduling context
before declaring readiness. Reject a different counter frequency.
Preserve the original register comparison, then translate CNTVOFF
on the fresh vCPU. Verify that destination counter minus offset at
the new pause instant equals the original frozen guest counter modulo
2^64. Check that CNTV_CVAL survives translation. This tests register
state only. Delivery of pending timers still needs an execution test.

Require the destination VMM to verify the guest-written instance ID at
1 MiB through its own pre-boot block client. Send a mismatched instance
first and require refusal before ownership of libvmm queues. Accept
only after the correct ID and newline match the copied disk.

For v4 check the whole single-vCPU GICv2 software distributor page,
four list register shadow IDs and the ordered interrupt backlog. Keep
fresh interrupt callback bindings. Reject a mismatched distributor
identity and refuse import of any occupied hardware list register
whose active or pending state is unknown. Require matching exported
and re-read interrupt bytes. Never infer an atomic cut or a restored
hardware CPU interface from this comparison.

Offline import must run after the exporting harness exited. Require an
operator-pinned manifest digest and an owner-private input directory.
Read exact regular files, reject incompatible layouts, symlinks, wrong
instances, changed digests and truncation before starting a receiver.
Only attach a private copy to QEMU. Recheck the retained disk after the
test. The command must have no incoming board stream and no source boot.
A host pin checks file identity and grants no execution lease.

### Post-write cold recovery

After the quorum-backed transfer finishes TCP and confirms an additional
durable guest write, kill the running target. Verify source and target
exit. Reject premature recovery and an attempt to resurrect a stale
source volume. Record the fence and complete target disk digest in
quorum, require the digest in the epoch transition, refuse duplicate
claims and release only after verified recovery shutdown. Boot a fresh
Buildroot board from a verified copy on a new network. Require absent
volatile files, both durable tokens, a new write verified byte for byte,
and a working network within 120 seconds. This loss test cannot certify
physical fencing or continuous execution.

### Bounded trace batch experiment

For producer changes require the same returned count, byte contents,
cursors and modulo loss counter as the bytewise implementation for every
starting offset at empty, wrap, short-write and full boundaries. Retain
the malformed cursor, withheld drain and collector failure tests. Compare
30 host pairs before and after and rerun direct and batched QEMU calls
with unchanged notification and timing limits. Host cost alone cannot
qualify target performance.

For loss recovery inject an oversized unterminated record in the operator
PD. After drain require the next complete record immediately after its
trusted tag, with no retained suffix. Repeat under all three client
isolation probes. A loss notice alone is insufficient.

Measure an additional 100 alternating control and traced batches while
the parent pool is exhausted. Each batch must verify 60 authorized status
replies and four bad-slot denials. Collect a separate outcome per call,
with a generation and implicit sequence number. Require exact ordered
collector output, no silent loss and a one-second batch deadline including
ring drain. Report median and p99 batch costs separately. Preserve the
direct per-call measurement and the original M3 thresholds.

Keep the original child test at default scheduling. For the separate
batch variant reserve 2 ms per 50 ms per participant (parent, serial,
collector) and require a collector response within 30 s of startup.
Report any missed 1% trials independently. The one-second limit for
each measured sample remains unchanged.

### Quiescent split queues

Before accepting a stopped import, require the five queues to fit the
pinned MMIO limit of 128 entries. Reject any consumed but unpublished
request, pending block or transmit work and receive postings beyond queue
capacity. Preserve legitimate posted receive buffers across 16-bit wrap.
Reject a mismatched console receive cursor, failed or partial transfers
and nonempty device-local serial FIFOs at export. Rebuild the console
receive cursor on import and verify by re-export. Exercise corrupt used
indices, overposted RX and pending writes in the destination RAM, restore
the original bytes and require the full existing stopped readback.

### Network attachment compatibility

Bind the stopped snapshot to the original six-byte guest MAC, carrier
state and negotiated virtio-net STATUS feature. Accept only an already
matching fresh attachment. Reject a pending carrier interrupt, nonempty
local active packet queues or unsupported link bits. Corrupt MAC, link
and feature encoding separately and require refusal before reapplying
the authentic image. Re-export from the actual adapter and compare bytes.
Repeat the independent and quorum handoffs, including offline load.

### Posted receive buffers

Before installing a queue, validate every outstanding network and
console receive chain. Require unique, in-range writable direct
descriptors, nonzero lengths, bounded traversal and RAM spans disjoint
from queue metadata and other posted buffers. Exercise wrap in a host
test. In QEMU inject a bad head, cycle, wrong direction, duplicate
posting, overlapping buffer and invalid GPA into the staged copy. Require
rejection before any device is applied and compare the final RAM digest.

### Hardware interrupt refusal and source retry

An occupied GIC list register makes a stopped cut ineligible. Keep
archived images immutable. While the original source is still sole
owner, allow at most four attempts at a clean suspend for independent
import or explicitly retained checkpoints. Resume through authenticated
CC only, before any bytes are staged or a receiver starts. Exercise at
least one source resume on the independent-import scenario. Record each
attempt and include it in total elapsed time. Fail closed on exhaustion,
unexpected CC state, invalid capture or a final nonempty list. Never
discard a pending interrupt to make an image eligible.

### Independent execution experiment

Only a dedicated Buildroot AArch64 QEMU diagnostic may activate its own
freshly generated cut. Reject offline activation. Reap the only source
before starting the destination and require all stopped-import checks.
Use no outer migration stream. Require the same shell PID, unexported
shell variable, RAM token, advancing uptime, original uncached disk
token, an independently checked fresh write, ping and completion of the
already open TCP transfer with SHA-256 verification. Capture failure of
any assertion, time from first suspend and guest-visible time change.
Keep the ordinary importer stopped. The isolated, disposable lab may
exercise incomplete state with no production devices or tenant data.
This cannot qualify arbitrary FP/SIMD, pending fault, GIC or timer state.

For the repeated execution trials prepare the receiver binary before
the first pause. Have the guest create 256 KiB of deterministic data in
tmpfs and verify the hash before and after transfer. Write the restored
bytes to a new disk range, flush and require a host byte comparison of
the entire disk, including the untouched source. Report first suspend
through dispatch and challenge separately, including negative probes.

### Quorum for independent execution

For the same Buildroot execution test, require durable local source exit
evidence and an etcd transaction binding the source fence to the guest
instance, snapshot, new receiver binary and disk. With the receiver
paused after import, reject a changed digest, then transfer ownership,
reject stale replay and require owner, audit and cooldown agreement
before sending the activation command. Release only after target exit
and data verification. In a separate trial kill the paused receiver after
commit, require unchanged disks, reject stale rollback and leave no
running writer. Use actual local mTLS etcd members and QEMU processes.

### Prepared receiver under quorum

While the source is live allow only a fresh seL4 receiver with a separate
blank disk, no switch connection and detached guest scheduling context.
Require readiness and QMP pause before the source memory workload runs.
Do not stage source RAM or populate the open blank disk until source exit
and the durable source fence. Require disk identity, sync, whole-file
comparison, all fault probes and independent register and RAM readback.
Do not connect the guest network or dispatch until ownership commit.
Prove the committed-loss case with no network or dispatch, unchanged
disks and zero writers. Exercise pre-cut receiver loss with a successful
source shell and disk challenge. Measure preparation separately, report
first suspend through dispatch against five seconds, and preserve all
functional and timing misses. Repeat the cold receiver control.

For a staged receiver failure, kill and reap the paused receiver after
its disk has been populated but before commit. Check that the original
and staged disk still match the cut, reject a stale rollback and read
back staged ownership. Preserve the failed boot logs. Require a new
receiver with another blank disk to complete the original commit and
the same shell, RAM, disk and TCP challenges. Include retry in timing.

### Early Intel failure diagnostics

Enable only by exact command-line opt-in for one vCPU. Keep legacy UART
reads absent, use only the guest's existing serial endpoint, accept
printable text and line endings, bound total output and drop on pressure.
Reject an Oops even if followed by a login. Limit the failure transcript
tail by time and size. Repeat the stock Rocky installer and retain fault
locations. Require the unchanged login and media checks for any success.
Regress NixOS with diagnostics disabled.

### Intel installer CPU model

Keep existing profiles on the original baseline. Require an explicit
one-vCPU x86 UEFI manifest request for the extended model. Reject missing
host features, incompatible CLFLUSH size, other architectures and SMP.
Test individual missing bits, unchanged baseline leaves and contradictory
policy. Require the stock installer to progress past tracer allocation.
Keep qualification red unless the existing installer checks pass.

### Intel guest-only virtio PCI

Opt in by bound one-vCPU UEFI profile. Require three private modern PCI
functions, non-overlapping trapped BARs, distinct INTx routes, no host
mapping or DMA authority and no second MMIO path. Exercise configuration
sizing, relocation, malformed registers, queue limits, GPA validation,
ready-ring immutability, IRQ acknowledgement, reset and retirement on
host. Verify enumeration and driver activity in a real seL4 VM. Require
bidirectional hvc0, read-only media reads, network challenge and observed
installer activity before qualifying Rocky. Preserve any earlier stop.
Run the unchanged MMIO regressions.

### Sustained Intel media challenge

After the NixOS PCI login probe, use a host monotonic clock to drive
sequential direct 1 MiB vda reads, 16 MiB RAM writes and hashes, a gateway
ping and uptime samples. Require both reference digests every cycle,
strictly advancing uptime, ordered cycle replies, successful ping and a
60 s response deadline. Preserve the transcript and per-cycle timings.
Require at least 3600 seconds of load for the M4 duration row. The
60-second scenario qualifies only the harness and short workload.

### Shared serial line regression

Preserve the peer 001 failure after a CC status prefix on the same
line. Keep the strict ordered trace parser. Require all 100 individual
records and an intact CC status line with a complete hexadecimal value
in the real child-spawn test. Keep complete CC debug lines within one
serial service request whenever they fit the client buffer.

### Warm handoff with a running disk writer

Run a bounded sequence of numbered, synced records on the disposable
64 MiB disk. Require at least three contiguous records before suspension
and two more after transfer. Preserve the same shell, writer process,
monotonically advancing guest sample times and split HTTP request.
Reject a torn, missing, reordered or duplicated record, any second HTTP
request and any unexpected disk byte. Validate both full images after
the source is fenced and the receiver has exited. Keep the ordinary
warm suite separate. A busy source may refuse suspension. Never release
a second writer or discard a failure to obtain a passing run.

### Thirty tracing boots

Collect 30 distinct, sequential QEMU boot logs with default 240-second
guest deadlines. Validate each raw set of 100 direct pairs and 100 batch
pairs (64 IPCs per batch) against the same strict order and loss checks.
Reject a repeated log, missing or failed process status, or malformed
boot. Report every functional failure separately from either mode's cost.
For release qualification require all 30 boots and both modes to meet
the existing M3 thresholds. Never silently drop a failed sample.

For the writer failure variants, require progress on the original disk
after pre-cut standby loss, the same frozen disk digest through staged
replacement, and zero activation or disk drift after committed loss.
A fresh source may never be started on the committed path. Check actual
record count and full source reconstruction even when no guest resumes.

### Faulted log collector

In a separate AArch64 test image, deliberately fault log_drain on its
read-only config page after its first drain. Require a matching kernel
fault at root with collector-specific badge, data-write direction and
address before asking CC for its boot observation. Fill only CC's ring,
verify 32 failed appends and retained contents after notifications,
and check repeated good and malformed inspection calls over the real
control transport. Keep the original isolation and healthy drain probes.
Do not claim collector recovery from an unreplied fault.

### Full cooldown expiry

Run the cluster handoff with the real 330 s etcd lease. Reject reversal
with the right epoch both immediately and after the 300 s policy minimum,
observe actual lease expiry, and require the owner and its audit revision
to survive. Require a fresh shell and network response before shutdown.
Test a stale transition and a valid next-epoch transaction only after
both boards have exited. Do not interpret that transaction as a second
migration. Fail on early expiry, stale owner, non-expiry or boot change.

### Aggregate log-status denial

The AArch64 ring composition has no privileged aggregate-reader grant.
Deny the legacy status read even to an actual endpoint holder. Require
zero-length invalid-operation replies for both status and slot registration
over seL4 IPC while the healthy collector still emits the ordinary log
proof. Preserve host and reduced-target legacy protocol tests.

### Store crash during running ownership

After a real board handoff and a successful guest challenge, save the
linearizable ownership, audit, and lease records. Kill and reap every
remaining etcd member. Require a failed quorum read while the guest
still answers the same shell and reaches its gateway. Restart all three
processes with their existing on-disk stores. Require the same cluster
and member IDs, a new election, identical records including revisions,
and rejected stale rollback and reverse requests. Confirm the guest again
before reaping the target and releasing ownership. The controller remains
alive. No controller restart, remote fencing or disk power-loss claim.

### Rocky sustained installer workload

After the verified stage-two probe, drive repeated direct 1 MiB reads
and 16 MiB tmpfs writes through Anaconda's own console. Require the
Rocky medium digest, RAM digest, a successful gateway ping, strictly
increasing guest uptime and the exact sequence on every response. Reject
NixOS digest substitution, echo, stale responses, guest errors and cycle
timeouts. Require 60 s for smoke and 3600 s for the duration check.
This uses read-only installer media and exercises no installed root.

### AArch64 image rollback

Boot a managed dual-guest image from the previous revision and the
candidate loader/image pair alternately for ten cycles. Start with the
candidate, then require one rollback and one forward switch per cycle.
Pin both previous artifact hashes, refuse identical images and check
both pairs again after each boot. Require process exit before replacement,
the same durable controller generation, reconciliation, two fresh guest
starts, DHCP renewal, isolated DNS, routing and spoof denial per switch.
Keep the controller and on-disk format fixed. This does not cover
controller downgrades, rolling cluster updates or physical A/B boot.

### Failed serial delivery

A rejected or short serial write must not count as acknowledged. Keep
a bounded count of unconfirmed messages. Before the next normal message,
report the count through the same sink, retaining it if the notice also
fails. Never replay ambiguous payloads. Require a real bad-slot rejection
on the healthy AArch64 ring probe, a single loss report and subsequent
normal output. Exercise short acknowledgements and repeated rejection
at the component boundary. A UART acknowledgement does not prove durable
retention or terminal reception.

### PCI failed-device state

After a driver sets FAILED, reject new queue enable and notification
writes even if FEATURES_OK and bus mastering are still set. Require a
successful device reset and renegotiation before accepting a fresh
queue. Preserve the read-only installer and NixOS PCI smoke controls.

### ARM supervisor diagnostic

Require distinct children faulting on a withheld page read and on a
write to a read-only sentinel. The observer must identify exact child,
data address and direction for both faults, stop each child, preserve
both sentinels, then process the original 128 protected calls and reject
two bad requests. Missing, duplicate or unexpected faults must prevent
success. Run the diagnostic on virt, package the same topology with
the Pi 5B SDK and read it back. Never treat packaging as a Pi boot.

### Cross-path diagnostic media rebuild

Use independent build paths and compare SHA-256 for the optical, GPT and
Pi diagnostics. Verify all firmware boot paths, rejection of a tampered
module and FAT copy after normalization. Keep GPT identities restricted
to disposable diagnostic media and never treat a cloned GUID as a host ID.
Record any payload, container or loader mismatch independently.

### Bounded renewal proof

After observing the initial address and a successful gateway ping,
require a new BusyBox lease grant after SIGUSR1, the original expected
address on the NIC and a larger service counter. Do not stream the full
prior DHCP log into the bounded command response. Require the complete
unique marker and all twenty replacement boot receipts despite any
prior successful campaign. A truncated marker remains a failure.

### Writer visibility interval

For warm transfers with a live writer, observe the private backing files
read-only with one host monotonic clock. Bound the last source and first
new target sector transitions between absent and complete samples. Match
the sector indices to the independently verified disk prefixes, reject
overlapping observations and preserve the actual polling uncertainty.
Exercise ordinary transfer, cancellation, replacement and committed loss.
Never infer exact CPU downtime, durability or TCP latency from this gap.

### Loss while the imported guest is writing

After independent activation require the original live worker, at least
two more synced records, full TCP and memory challenges and host visibility
of a new sector. Kill the running destination without a guest stop request.
Reap before recovery, reject the stale source and replayed ownership,
and validate all 64 MiB against the deterministic workload. A torn sector
or missing acknowledged write must prevent restart. Cold boot the pinned
source software on a separate copy of the newest disk. Require absence of
volatile tokens, guest readback of the final writer sector and saved memory
payload, a new synced write, fresh network service and no surviving writer
after release. Keep the original 120 s recovery deadline. Exercise image
tampering and short or regressed writer prefixes in component tests.

### Ownership controller replacement

Keep the board supervisor, private files and quorum alive. Stop and kill
the ownership process after it validates staging and again after durable
commit but before it reports the outcome. Each replacement starts from
the same operation identity and immutable cut, with no prior process
result. Refuse a mismatched cut at both stages. Require the same owner
revision after reconciliation and a single durable dispatch claim.
Verify the paused receiver and unattached NIC before accepting a permit.
Require the ordinary writer, disk, memory and stream challenges after
resumption. In a second trial kill the claimant before reply. Reject a
second permit and leave no running writer. A timeout, signal mismatch,
unavailable quorum or unrecognized reply cannot authorize execution.
Launch competing replacements before waiting for either reply and
require one positive decision matching the stored claimant. In the
lost-permit trial also attempt a decision in the minority and require
a bounded quorum failure without a response or dispatch.

### PC99 without COM1
Require a fixed 512 by 16 pixel pattern in the emulated firmware scanout
after signature acceptance, five successful TCB starts and entry to the
fault wait path. Check optical, USB, disk and UART-free AMD model boots
independently via QMP. Require absence on digest refusal. Reject malformed
or ambiguous framebuffer descriptors. A missing display must allow serial
boot to continue. Require a separate AMD USB GPT boot with neither a UART
nor a debug sink to acquire the pattern and retain it two seconds later.
Physical HP visibility remains a separate gate.

### Concurrent frozen disk and per-guest export
At the same stopped board cut, overlap the private 64 MiB disk copy with
the per-guest export. Require correct length, an actual rejected corrupted
copy, successful repaired digest and export before publication. Force
short storage and export failure independently and require no target.
Exercise the warm writer, controller replacement and loss gates with this
path. Record both stage times and combined elapsed time. Preserve the
existing pause target and report misses.

### Media permissions
Compare all three positive hashes in two independent paths under umask
077 and 022. Normalize ISO directory metadata without changing permissions
on private evidence directories. Re-run all boot and rejection probes.

### Prebooted replacement after staged loss

Compare repeated two-slot warm writer retries with three-slot trials.
Admit the extra 2048 MiB slot atomically with reservation, reject a
competing claim and verify release after target exit. Require two distinct
paused receivers with private blank storage and disconnected NICs before
source suspension. Reap the first after staging, require the spare to be
unchanged and the staged fence to survive, then import into that existing
process. Preserve every writer, TCP, RAM, queue, clock, disk and ownership
check from the two-slot retry. Record preparation cost, dispatch time,
shell response and host write gap. Report each five-second miss.

For writer retries with and without the spare, also time an application
receipt. The guest must finish the original split HTTP download, compute
its SHA-256 and report it to a second private HTTP endpoint. Reject
early receipts, incorrect paths or digest, oversized headers and timeouts.
Keep the existing original-connection, shell, memory and disk checks.
Report the observed receipt interval from the first suspension attempt
separately from dispatch and from the original shell response.

For the receiver readback change keep the private source ram.bin and hash
it from disk. Independently dump all 256 destination frames through QMP
in guest order. Require matching byte count, guest instance token and
full SHA-256 against the original source, including fragmented extents.
Exercise short and oversized streams, cross-boundary tokens, stopped
import, writer retry and spare trials. Preserve all earlier timing misses.

### Supervisor crash and orphaned charges

Use real Linux supervisors, QEMU guests, a private switch and an
independently owned three-member etcd. Exercise the two-slot writer retry
and the three-slot spare case at each of four boundaries. Kill the
supervisor before suspend, after durable staging, after ownership commit
and after verified target exit before release. Require a matching child
inventory, confirmed SIGKILL reaping of every expected emulator, loss of
the switch listener and exclusive access to the original disk inodes.
Reject ambiguous identity, live disks, stale revisions and duplicate
cleanup. Withhold cleanup on a minority timeout. Confirm unchanged owner
before retry, conditional capacity release and durable audit on quorum.
Do not restart a writer or claim workload recovery.

Also kill the supervisor during active target writes in both inventories.
Require a post-transfer guest sync report, a live writer, at least two
new records and complete on-disk readback of the acknowledged prefix
after process death before releasing the charge.

### Cold boot after local supervisor death

Run a separate recovering scenario with two and three slots. Preserve
the active-writer fencing probes and check the entire destination disk
against independently reconstructed bytes. Keep ownership continuously
charged through a digest-bound epoch change, reject stale volume, repeated
admission and old release, then boot a new guest from a private copy.
Require previous volatile state absent, last record and saved payload
readable, new durable write, ping and verified final disk within 120 s
to guest response. Confirm no remaining owner or spare after shutdown.

For the three-slot recovering run kill the reconciler after its fence
transaction succeeds and before it returns a reply. Require SIGKILL,
empty response, denied replay, linearizable owner and audit readback
and unchanged spare revision before allowing a boot.

### Independent replacement of a failed Linux subreaper

Keep the mTLS quorum and private scratch lifetime outside the custodian.
Run the real active-writer failure under a disposable subreaper. Stop and
kill that subreaper before restart admission, after admission before boot,
and after cold board shutdown before release. Test each boundary with
two and three slots. An independent replacement must verify a persisted
inventory, old process absence, switch disconnection, boot digests,
media identity and exclusive locks. Require the matching quorum owner
and slot revisions, at most one successful takeover, one cold boot and
one release. A release-only replacement must check the final disk and
must not boot again. Reject incomplete inventory, changed disk or boot
bytes, a live custodian, retained lock, minority quorum, stale revisions
and replay. Record actual loss-to-response and release intervals. No
remote node loss, power failure or preservation of guest RAM is implied.

### ARM diagnostic CPU contention

On one emulated core, start a higher priority non-yielding child after
the two memory faults. With 2000 microseconds per 10000, require three
separate observations of increasing work interleaved with successful
lower-priority worker IPC, then verified suspension and completion of
the existing 128 calls and loss checks within five seconds of launch.
Use identical binaries with only the budget raised to 10000 for a
starvation control. Require continued child activity across at least
two seconds with no worker entry or success. Keep this control off
physical media. Recheck both memory overgrant controls. No physical
timing or general temporal isolation claim follows.

### ARM removable boot path on virt

Keep the Pi FAT image immutable. On a private copy replace only the
payload with the virt diagnostic. Require a pinned QEMU U-Boot build to
read the exact byte count from partition one, jump to 0x70000000 and
complete the memory, budget and IPC checks via QMP-observed emulation
without a loader device. Remove the payload on another copy. Require
explicit firmware refusal and no jump. Confirm the source hash after
both boots. Keep all alternate media outside the paired handoff.

### Firmware payload integrity

Pin the board-specific payload hash in each U-Boot default command.
Bound FAT reads to the expected length plus one and verify the actual
count and digest before jumping. Disable stored environment import.
Check generated configurations and exercise the virt firmware on an
intact file, a same-length bit flip and an oversized file with an intact
prefix. Both mutations must read from FAT and return to the prompt
without entering the loader. Preserve the missing-file control. No
secure-boot or rollback resistance claim follows from a digest stored
on the same untrusted medium.

### Frozen RAM transfer and service latency

Run ordinary writer and admitted-spare replacement with the same guest
HTTP digest callback. First record serial-copy controls. Keep all RAM,
disk, queue, clock, ownership, instance, connection and writer checks.
Bound outstanding memory dumps and preserve guest frame order even across
noncontiguous physical extents. Require short, corrupt, out-of-order and
interrupted transfers to fail before activation. Confirm standby loss
before dispatch leaves a single owner and zero writers. Compare at least
three candidate trials per ordinary and spare path, measuring suspension
to dispatch, application receipt, shell and write visibility separately.
Require every application receipt below 5000 ms to pass the service
target for that inventory. Report write gaps separately and keep the
two-slot cold retry as an independent control. No remote fence claim.

### Source loss inside a frozen RAM export

Kill the source QEMU after its first real RAM span is handed off. Require
reaping, failed next read, joined workers, a partial RAM file, matching
private disk copy and verified source records. No manifest, published
disk, source fence or admission of a fabricated staged cut may appear.
Require reserved-1 in the independent quorum and an untouched paused,
disconnected receiver through teardown. Do not attempt crash recovery
from partial state.

### Warm HTTP path attribution

Compare repeated ordinary and spare writer trials with and without
observation on the same host. Retain the split request, guest digest
callback, disk, write, fencing and restart gates. Record host monotonic
tail submission and private relay observations in both directions.
Require an inbound data frame, an outbound ACK, a callback SYN and
callback data before attributing intervals. Never infer guest processing
time from relay timestamps alone. Bound metadata per direction, count
omissions and reject incomplete attribution. Test fragmentation,
coalescing, unrelated traffic, malformed lengths and saturation without
affecting forwarding. Keep the 5 s application gate independent.

### Restored ARM receive path

On the single-vCPU execution receiver only, reuse the cleared private
distributor scratch page after import. Bound the trace to one page,
count overflow, omit packet data and avoid synchronous logging on the
fault path. Require monotonic local counter samples with queue progress,
notification, interrupt occupancy and maintenance evidence. Reject bad
lengths, versions and regressing times. Keep relay, response digest,
clock, memory and writer checks. Compare ordinary and spare trials on
the same host. Test any IRQ correction against a control with identical
measurement and a burst of completions while one IRQ is outstanding.
Never count a successful dispatch as application completion.

### Refill comparison after IRQ coalescing

Keep one percent per selected service. In the isolated export lab
compare the existing 10 ms per second network service contexts against
1 ms per 100 ms with additional refill slots. Check for long waits
between the first observed callback SYN and request, host application
receipt, data span, guest clock and maximum write interval. Require
unchanged integrity checks, no duplicate IRQ slots or missing receive
progress, and repeat ordinary and spare transfers. Keep unrelated
release scheduling unchanged. Treat results under variable host load
as observations only.

Also compare the same short network contexts with the synchronous
serial PD on the same 1% cadence. The VMM logs to it during sparse
RX and maintenance exits. Keep log contents, driver authority and
priorities fixed. Include a serial-only comparison to separate effects.

### Persistent host RX wakeup

Remove the driver grant to the network mux endpoint. Mint only send
rights to its existing notification. Handle driver, native and guest
wake badges in any combination before interpreting message tags. Reject
other badge bits as wakes. Require real RX progress and preserved
record, RAM, disk, HTTP and IRQ checks with normal CPU budgets. Compare
the ordinary and spare paths with the IRQ-only correction. Verify a
signal delivered while the mux is occupied survives to the next wait.

### Host RX acknowledgement

Check that synchronous RAW polling can consume a completion without
clearing a pending MMIO interrupt. Clear the observed cause in the IRQ
handler before scanning the used ring. A later arrival must be able
to raise the line again. Preserve IRQ capability ownership and PCI
polling. Exercise the real driver logic in host tests and both warm
transfers with the existing timing and integrity probes.

### Receiver service cadence

Compare the corrected driver and unchanged guest budget under repeated
ordinary and spare transfers. In separate builds shorten the 1% period
from 1 s to 100 ms for the network pair, then include serial and block
services. Require unchanged RAM, writer, callback, interrupt and loss
checks. Compare activation to first RX, callback, disk visibility and
shell latency independently. Reject tradeoffs that hide a missed target
or grant extra CPU. Retain the existing scheduler if results are mixed.

### Receiver stop ordering

A short NIC period trial stopped QEMU with the VMM ready and no recorded
driver wake. Keep the NIC disconnected. Require both observations before
the first QMP stop. Bound missing-wake detection, preserve the negative
control and repeat the same spare case, default handoffs and loss paths.

### Offline target-size boot installation

On a private regular file reproduce the misplaced secondary GPT when
a 66 MiB disk is extended without repartitioning. Build both installed
boot disks at specified byte capacities with 512-byte logical sectors.
Pin inputs independently of the source directory. Reject malformed or
undersized capacities, corrupted source media, links and displaced GPT
metadata. Read back both FAT partitions and compare every byte against
the verified inputs. Require clean FAT checks, an end-of-disk backup GPT
and successful Q35 installed and display-only USB boots. A failure must
leave no published pair. Never accept a physical output path. Preserve
the Pi firmware partition and make no physical boot or cluster claim.

Also attach the installed Pi disk read-only to QEMU virt. Use the
separately pinned virt U-Boot from the same build. Require its automatic
cross-board length refusal, then load the exact Pi file through FAT,
check its size and compare the firmware-computed SHA-256. Never enter
the board-specific payload on virt. Reject a truncated or wrong hash,
a missing prompt and any unexpected jump.

### Abrupt qualification cleanup

On Linux protect quorum, checkpoint and handoff workloads against
abrupt loss of the invoking xtask or its scenario process. Require
one private temporary root per invocation, a separate process group
for a surviving subreaper and positive proof that no children remain
before removing scratch. Reject changed directory identity, keep
diagnostics outside scratch and never send a release or infer safe
ownership from a timeout. Preserve existing lab custody tests.

Exercise termination during real key generation before voter launch,
then with live voters and a booted guest after leader loss. Check the
observed process identities, socket and credential disappearance,
absence of a pass receipt, retained serial and events, and survival of
an unrelated sentinel. Repeat a successful transfer and a normal
failure. Killing the independent guardian or host is outside this test.

### Receiver scheduling experiment

Compare unmodified source boots and independent AArch64 QEMU receivers
with default periods, network, serial, block, log and combined variants.
Require each requested PD and no other PD to report successful binding
of the shorter SC. Require the same 1% CPU reservation, account for SC
storage, and reject unexpected profiles. Preserve disconnected driver
wake, RAM, storage, timer, callback digest and single-writer checks.
Measure dispatch, disk gap, callback, shell and complete challenge
separately. Report 5000 ms misses even on functional success. Do not
promote a candidate without saturation, peer progress, denial, spare
and loss controls and full timing acceptance.

The Linux receiver series must start six fresh guarded trials, alternating
ordinary and prebooted-spare paths with the seven-service profile and IPC
load. Reject wrong profiles, duplicate instances, missing progress or
failure to clean up. Preserve each result. Require every digest receipt
strictly below 5000000 µs for the series timing verdict. On a timing
miss continue collecting the other trials, persist the complete summary
and return nonzero. On a functional failure stop before scheduling another
workload.

## Offline media return gate

Before testing a physical write, accept a regular raw capture or Zstandard
transport of each provisioned board only at the separately recorded byte
length and SHA-256. Verify a private snapshot before parsing disk structures.
Require a clean secondary and primary GPT on PC99, bootable MBR on Pi,
the expected single partition, pinned FAT bytes and a clean read-only FAT
check. Exercise truncation, excess output, wrong board, link substitution,
changed boot bytes, damaged backup GPT and data corruption outside the
partition. Keep the original intact. This gate cannot establish where a
capture came from, successful boot or physical persistence.

Provisioning must publish the raw and compressed pair together only after
bounded decoding returns each original size and whole-disk digest. Retain
both checksum lists and per-board receipts. Force a compression failure
and check that no boot-disks directory becomes visible.

## Receiver scheduling attribution

Keep destination scheduling and guest contracts unchanged. Require QMP
to identify exactly one CPU and sample only that task under the owned
QEMU process on Linux. Bracket readings on the relay clock, bound
retention and reject invalid identity, truncation, counter reversal and
missing coverage. Require existing TCP digest, source fencing, write
prefix, shell and native IPC checks. Compare identical CPU masks with
sampling disabled and enabled and a narrower mask. Report observer CPU
cost and sampling uncertainty. No host metric establishes seL4 budget
consumption or queue starvation.

## Stopped import integrity

Verify the bytes used for each CPU, IRQ, device and RAM import against
the committed digests with bounded lengths. Require paused destination
before writing RAM and before submitting state. Reject wrong digests,
truncation and trailing bytes, including in the last frame. A partial
RAM write is confined to a disposable paused receiver that must be
discarded on failure. Retain independent re-export and all guest checks.

## Corrupted primary and spare

In a dedicated three-board lab require a distinct verified RAM replica
before source exit. Corrupt the last primary frame after staging, write
the stream through the actual paused importer and require its specific
digest failure. Reap the failed destination, require the staged quorum
record, revalidate the replica against the original export and import
only into the pre-admitted spare. Require re-export, live TCP, write
prefix, native progress with pressure enabled and slot release. Refuse
a modified replica. Local files share the host failure domain.

## Staged volume and activation

On Linux verify the paused QEMU child holds the intended regular raw
file and the controller's open descriptor matches its unique name.
Check the full digest on that descriptor before commit and again before
linking the switch. Path replacement, hard links, truncation, missing
child descriptors and data errors must fail. Never use the source disk
as an automatic replacement. In a dedicated primary corruption trial,
damage the last sector after initial copy, require specific refusal,
kill the primary, require a valid staged image and quorum, and check
spare identity, guest memory, TCP, write prefix and slot release.
Refuse a damaged staged copy too. For damage after commit require zero
dispatch, zero running writers and refusal of stale rollback. Keep the
ordinary spare and RAM failure controls.

### Cold recovery before first dispatch

After a committed warm volume fails, require both old QEMU processes
reaped, no link or dispatch, an intact frozen cut and a quorum transaction
excluding any activation claim. Reject stale rollback, incorrect cut,
replay and lost permit. With admission, cold boot epoch 3 within 120 s,
verify the entire writer prefix inside the guest, absence of post-cut
state, fresh connectivity and exactly one expected new disk change.
Release after exit. Retain the active-writer recovery regression.

### Bounded pre-copy of the private raw guest disk

Seed the paused disconnected standby before the background writer starts.
Require an online refresh covering at least three actual guest records,
then observe another write before suspending. Reconcile only changed
sectors from the verified frozen copy. Require full attached volume
checks, the original switch and TCP transaction, application digest,
write continuity, IPC progress and release. Track bytes and phase times.
Exceed a one-sector refresh limit in a separate run. Refuse before
suspend, reap the unused board, confirm the same source guest, continued
writes and orderly cancellation. Keep the original full-copy control.

### Separate block receiver

On the disposable ARM lab, send actual guest writes to a separate process
through a per-run private socket. Bind workload, epoch and sequence before
each update. Reject a foreign workload, stale epoch, replay, malformed
offsets, a bad final digest and an interrupted frame. Sync data and the
seal before the last acknowledgement. On lost reply require process exit
and independent matching seal and disk before publication. Never attach
a partial volume. Require three consecutive rounds of measured guest
write growth exceeding constrained delivery to cancel before suspension.
Verify surviving source, ordinary activation, preserved TCP, memory,
native IPC, durable sequence and active-writer recovery controls.

### Online ARM memory pre-copy

Use the existing suspended rehearsal to pin the guest frame map. Resume
the source before seeding the disconnected, paused standby and require
writer progress. Compare another running pass and the final stopped
snapshot in 4 KiB pages. Reject map drift or a damaged seed before use.
Require nonzero changed pages and reduced final writes, a complete hash
of receiver bytes before import, no ram.bin fallback, independent QMP
readback, continued shell, TCP, memory, disk, IPC and ownership checks.
Inject standby RAM corruption before final suspend and prove cancellation
and source progress. Compare to the ordinary replicated-disk control.
Report the initial pause, online work and final service gap separately.

After the final RAM pass and source exit, independently damage one
receiver page. Require rejection during the importer's pinned readback,
a reaped receiver, no switch attachment or dispatch and confirmed staged
ownership with stale rollback denied.

### Live ARM FP and SIMD state

Run a standalone static Linux workload on the unchanged Buildroot guest.
Load all 32 vector registers with distinct, instance-bound 128-bit
patterns and set FPCR and FPSR. Require a suspended EL0 PC inside its
register-resident loop, matching instance tags and clean interrupt cut.
Require byte-exact 528-byte output after resume, with a whole-board
control, deliberate corruption detection and independent receiver trials.
A saved process context or a shell login cannot satisfy this test.
Record mismatches as failures and retain the existing non-FP regression.

#### Isolated FP experiment

Only the single-vCPU QEMU diagnostic may run a fixed, masked EL1 routine
in guest RAM under its existing SC. Back up and restore all scratch bytes.
Require the same EL0 cut, clear LR shadows, a versioned extension,
source register match, refusal of corruption, independent readback
from a wiped buffer and exact post-resume output in two runs. Keep the
ordinary v5 control. Exclude DMA, physical caches and hostile inputs
from any assurance claim. Failures must prevent activation.

For post-verification FP corruption, flip bit zero of Q31 in private
receiver memory immediately before submitting the final candidate.
Require the exact changed register image after fresh VMM readback,
a stopped disconnected target, both boards reaped, stale rollback
denial and quorum confirmation of staged-1. No dispatch is permitted.

Repeat the final guest trial with both the seven-service IPC profile
and default scheduling without native pressure. Preserve all outcomes,
report dispatch and HTTP callback separately from the bounded write gap
and treat any gap exceeding five seconds as a missed service goal.

Use the existing Linux vCPU sampler on the seven-service live FP trial
under four allowed host CPU IDs. Compare with sampling off on the same
mask. Require the same register, writer and application checks, a
monotonic bounded sample stream and intact observer cleanup. One pair
can reveal gross stalls but cannot establish a causal overhead bound.

#### No eligible FP cut

Place the same live workload at a second ELF base. Require at least one
tagged PC in that loop and twelve refused cuts. Resume after every
attempt, including the last. Before any handoff, cancel the reservation,
deny stale promotion, reap the isolated standby, and require the original
registers, shell, clock, disk identity and two later synchronized writes.
No checkpoint, fence, target execution or target disk may be published.
Repeat the ordinary positive and damaged import controls.

### Address-independent EL0 register handoff

Preserve v5 and v6 controls. Introduce an incompatible opt-in version
for one trusted TCG guest. Require aligned AArch64 EL0, empty LR shadows,
no fixed application address, instruction bytes, tags or expected bank
for admission. Reject misaligned and EL1 imports. Match the suspended
bank digest through export, staged file verification, erased-input
readback and ownership binding. Require stock BusyBox work and later
progress without installing an agent, plus the relocated register
workload as an independent oracle after activation. Inject one-bit
damage after verification. Require exact detection with no activation,
no rollback and zero writers. Retain the existing clock, disk, network,
IPC and deadline checks. EL1 cuts and physical deployment stay excluded.

Probe actual live source and blank paused receiver ABI headers before
suspending the source. Pair a v7 source with a real v6 receiver. Refuse
the mismatch before the first cut, preserve the source process, reject
stale promotion, check the writer and destroy the isolated standby.
Reject wrong byte counts, unknown versions and incompatible geometry.

### Fresh register test on managed recreation

Use two managed Buildroot instances on the same running board. Require
all 528 bytes zero at each pre-kernel entry. On irreversible DESTROY
after the SC has been detached, load a nonzero generation pattern in
every Q register, FPCR and FPSR and read it back independently just
before revocation. Require two successful guest console probes, distinct
handles, stale status and resume denial and verified teardown twice.
The test must fail if a nonzero bank reaches the fresh check. No kernel
changes, device grants or non-test startup hooks.

### Competing Linux register owners

Run two independent Linux processes on the single vCPU, with different
values in every Q register and separate control pages. Require distinct
live PIDs and advancing user time for both on each side, then both
exact outputs. Only after activation identify which live register bank
crossed by checking the saved CPU and digest. The other process relies
on Linux context switching and transferred RAM. Fail an inconclusive
cut. Never use either expected digest or probe address for v7 admission.

### FP liveness and console diagnosis

On both board and independent EL0 transfers, observe the first shell
signal-zero result alongside the armed PID and runnable /proc identity.
Exercise ordinary overlap, a completed fetch and a fetch job held
after receipt. Compare twelve numbered guest samples against a separately
requested guest file hash. Require ordered complete delivery, successful
wait and the original bank digest. Report every disagreement without
retry. Deliberately terminate the child and separately suppress one
console record while leaving the guest file intact. Require both runs
to fail with distinct evidence. Treat host decoding counters as local
observations only. Keep raw guest output private.

### Staged FP readback replacement

Before suspension admit two independently booted, paused v7 receivers
with separate isolated NICs and disks. Verify both ABIs against the
running source. Reap the source, durably stage a single cut and damage
Q31 on the primary after file verification. Require an exact one-bit
readback mismatch, a stopped and isolated primary, confirmed process
exit, unchanged disk copies, an unchanged staged owner and stale rollback
denial before using the spare. Revalidate the entire cut on the spare.
Require one activation, exact relocated Linux register output, shell,
RAM, monotonic guest samples, active HTTP completion, native IPC and
synchronized writes. Measure dispatch and callback separately. Repeat
with both receivers damaged and require zero writers, no commit, no
activation and no third attempt. Retain the single-receiver refusal.

In a disposable harness copy change one hex digit of the expected
source fence only in the read-only approval transaction. Require a
failed compare before spare import. Keep the ordinary designated
workload, reservation and stored fence unchanged.

### Concurrent paused import

Compare serial and concurrent staging with identical v7 spare workloads,
native IPC pressure, host build and fault probes. Keep the original
handoff clock and five-second dispatch target. Time each attempt's
readiness, disk copy and verification, ordered RAM copy and hashing,
malformed submissions, register load, readback, fencing, commit and
application reply. Require both independent jobs to finish before any
VMM submission. Inject either job failing, verify join and propagate
the failure. Never modify the spare before its own approval. Require
the complete cut readback, native IPC and disk continuity on success.
Repeat both-receivers-corrupt and wrong-fence controls. Preserve missed
targets and report observed dispersion separately from safety checks.

### Delayed clean cuts and exhausted spare reservations

Require at least three actual suspend requests for each delayed v7
spare trial. Keep the EL0, alignment, LR, published-state and readback
rules unchanged. Report which otherwise admissible cuts the test
withheld. Separate host suspend and resume request/ack intervals,
resumed backoff, final activation request and acknowledgement from
the original five-second dispatch clock. Compare the existing and
shortened backoff on identical inputs with native IPC. Record every
miss and preserve callback, integrity, storage and fault evidence.

Withhold all twelve cuts in a separate cancellation control. Resume
the source on every attempt. Reap both paused receivers before
cancelling. Require source continuity, stale promotion denial, no
published checkpoint or fence, no commit and confirmed slot 3 release
after the source exits. This does not count as a successful transfer.

In a separate disposable cancellation run, use the private controller
to replace slot 3 with another holder before final release. The stale
release transaction must fail, preserve the cancelled owner and leave
the competing reservation intact. Do not retry the release.

### Receiver completion publication

Force the controller to advance each mailbox response before the
publishing function returns. Old code must reject the early execute
transition. The fixed receiver must preserve its private completion
result, accept the next request only after genuine success and
complete a full transfer under the forced ordering. Inject a private
failure and require no activation. Preserve normal readbacks and
repeat delayed cuts, cancellation and double-corruption tests.

After AfdGGH exceeded five seconds with a 411 ms wait on the
fourth retry, compare a 69 ms short-policy cap with the original
legacy schedule at five actual suspensions. Preserve twelve attempts,
all real eligibility checks and safe cancellation even if the shorter
window closes before an admissible cut. Verify both the nominal and
fault cases on the fixed VMM.

For the repeated-cut quarantine in kkY3kT, distinguish an absent or
invalid completion marker from an unexpected stop position. Report
only fixed categories on the private serial stream. In a disposable
source build withhold the completion store and require a missing
marker, quarantine, controller failure and no ownership handoff.
In another, require a deliberately incorrect stop position and
expect the position diagnostic with the same containment. Check
unmodified transfers and cancellation with the diagnostic present.

### Expired virtual timer at a v7 source cut

On the source only, refuse an enabled, unmasked timer reporting expiry
before borrowing guest RAM or changing registers. Require a retry
response and normal source resumption. Independently verify the
control word in host preflight. Exercise all eight low-bit combinations
and reject malformed publication. In private builds inject the status
on one otherwise eligible cut and then on all eligible cuts. Require
eventual migration and register continuity in the first case, twelve
resumes, continued writes, no fence and released slot in the second.
Deliberately bypass the VMM check and require controller failure before
fencing. Run natural unmodified cancellation, handoff and damaged
receiver controls. Keep the original unexplained quarantine open.

### Durable v7 cut and offline import

Explicit retention on the v7 FP move and double-rejection trials must
publish the original frozen guest disk, RAM, CPU, FP, interrupt and
device state with a pinned manifest after source exit. Bind the same
instance, execution image digest and staged cut. Publish nothing on
ordinary failed transfers. Keep retention off by default. Use an
owner-only directory and sync contents and parent. Test loading on
another build tree with no source process and no activation pathway.
Require an independent stopped register, device, interrupt, clock,
RAM and disk readback. Reject bad pins, mixed versions, damaged
components including FP and disk, stale cut identity and symlinks
before starting the receiver. Retest the v5 round trip. This test
does not authorize recovery or execution from the saved snapshot.

### Concurrent disk verification during spare handoff

Compare serial and concurrent SHA-256 verification of the exact same
immutable paths after the rejected receiver exits and after the accepted
receiver reports the rebased counter. Keep the checks on the attached
descriptor, reservation, cut and guest readback unchanged. Bound to
three files and join before any ownership operation. Require failures
on a missing or changed file in every position. Run matched ordinary
handoffs in both orders with native IPC, record both intervals and
dispatch and callback times. Repeat double rejection, damaged frozen
disk and stale fence. Require no spare activation on failure. Keep the
serial default unless repeated measurements support changing it.

### FP process identity at wake

8G8otj reported exit-gone while printing a runnable PID. A failed
read of proc stat alone cannot establish death. Bind PID and start
ticks before suspension. Retry only the read-only identity check up
to three attempts with fresh fields on each read. Require exact PID,
name, runnable state, start ticks and shell variable before a single
control write and wait. Exercise a failed first read, persistent read
failure, wrong generation and actual SIGKILL. Require a complete digest
on positive trials and no wake on identity failures. Repeat the failed
disk verification pair and retain the original error.

### Recovery after both v7 receivers reject the register bank

Use the existing private exhaust trial, original HTTP flow, sustained
writer, native IPC pressure and three-member etcd store. Enable recovery
only with explicit AOS_FP_RELOAD=1. Seal an owner-private checked cut
before either import. Keep the original no-retry exhaust behavior.
Require proof of source exit and both paused receivers reaped, no writers,
no previous commit and a matching owner, reservation and fence. Require a
single atomic reload admission, deny wrong cut, replay and the old commit
path. Load only from the sealed package in a fresh directory, start a new
isolated board in the existing reservation and repeat all checks before
committing and connecting it. Require the same guest and writer PIDs,
matching register bank, memory, block data, timed TCP exchange, native
IPC progress and reservation release. No fourth attempt.

Inject a changed sealed component, a lost reservation before admission,
a changed fence before commit and an interrupted new receiver. Require
failed commands and no activation. Record timings including sealing and
cold board preparation. Repeat ordinary spare, exhaust, standalone
stopped load and the host tests. Report timing misses. This is local
precommit recovery with a live trusted controller, not controller takeover.

In an additional disposable-tree trial, move all seven loose checkpoint
and disk inputs out of their normal paths after the second rejection.
Require success from the sealed copy alone. Independently exercise
opt-in retention after reloading and check the retained pin against
the originally sealed one. Verify a stopped load with no activation.

Also remove the second live voter between fresh register verification
and commit. Require actual quorum unavailability, no delivery of the
execute request and no retry after ambiguous outcome. Keep this
destructive fault limited to a disposable private etcd member.

### Transported pair rehearsal

On a Linux lab host supply an independently trusted successful provision
receipt, both transported disk archives and the matching pinned ARM virt
firmware. Require both full decoded hashes, capacities, partition identities,
FAT hashes, layout checks and firmware pin before either QEMU launch.
Require an AMD USB display marker without serial or debug port, serial
startup on the independent PC99 path, and ARM virt refusal followed by a
complete Pi payload read and digest without a jump. Require clean QMP exit.
Change the second disk or firmware and require a failed result before
either launch. Retest single-board static readback. No physical boot,
device writes or cluster installation are covered.

### PC99 service diagnostic

Before allowing the framebuffer marker require signed startup of six
domains and a badged report from the sixth after 128 real service calls.
Exercise valid requests on a device-free board, wrong versions, zero
lengths and reserved bits. Require exact error replies without payload.
Test USB on emulated AMD without serial, a serial witness, a corrupted
manifest member and an incorrect report. Require no success signal on
either refusal. Retest the five-domain default. This proves no RNG
availability or physical boot.

For an isolated rights test, attach the entropy endpoint itself to
each request and observe the server's extra badge word. Require zero
for the diagnostic grant and a nonzero unwrapped badge for a disposable
control adding Grant. The instrumented handler must reject the latter
and prevent the display signal. The experiment covers the same-endpoint
unwrapping rule only. Never provision either modified image.

### Retained recoverable source after a failed reload

In the v7 double-rejection experiment, combine AOS_FP_RELOAD=1 and
AOS_KEEP_CHECKPOINT=1. Require private publication of the complete
recovery package before the first destructive injection, only after
source exit, fencing and staging. Require a single manifest pin and
no publication from loose inputs after activation. Withdraw the seven
working files and require both recovery and retention. Corrupt the
scratch copy or lose quorum and require zero activation and a retained
package that independently passes stopped import. Disable retention
and require no published package. A retained cut alone must never
authorize a restart.

Immediately after durable publication kill the controller worker with
SIGKILL. Require the Linux guardian to reap every process and remove
scratch, reject the incomplete scenario and leave a loadable pinned
source cut in evidence. If the publication path is occupied, require
the existing contents to survive, no activation and no partial copy.

### M6/M7 sealed supervisor loss on Linux

With three reserved lab slots, kill the supervisor at the sealed ABI 7
cut before any destination can write. Require custody of both standby
disks and death of all inventoried processes. Withhold admission on
ambiguous custody, lost majority, stale owner or slot revisions, wrong
source cut and replay. Keep the reservation through independent stopped
import. Require the pinned manifest, instance, quorum cut and receiver
readback to agree before verified retirement. A damaged package must
fail closed. Keep plaintext in disposable private scratch. This gate
covers stopped recovery only and grants no right to resume.

### Sealed guest service recovery

Repeat sealed supervisor loss with a separate execution scenario.
Require the original execution image, instance, staged cut, exclusive
disk custody, owner and slot revisions and an unused target epoch.
The stopped inspection path must remain non-executing. Require a new
switch and HTTP request after commit, same shell and FP process,
increasing guest uptime, verified memory, continued synchronized
records, whole disk comparison and guest exit before release. Exercise
lost authorization and post-dispatch loss. Require no competing writer
or rollback. Report host recovery intervals separately from guest time.

### Surviving a second controller loss

In the three-slot ARM restore drill, keep the quorum and disk custody
outside the replacement process. Kill the replacement controller at
commit before dispatch, and separately after its guest acknowledges
new synchronized records and completes a new HTTP exchange. Require
independent process and inode inventory, death of the controller, VM
and switch, exclusive locks, unchanged source digest and a target
matching the complete expected volume. Reject live custody, competing
locks, stale epochs, wrong slot and replay. Recover only the newest
volume under epoch three. Verify a cold boot, missing volatile markers,
guest readback through the last durable record, new network traffic
and one synchronized write. Release only after exit and full disk
verification. A damaged active volume must prevent restart.

### Retained volume after lab teardown

Opt in during second-controller cold recovery. Publish the guest's
verified 64 MiB disk, boot images and pinned manifest in a new
owner-private generation. Require complete publication before release.
After the producing lab exits and its scratch disappears, start a
different process with a trusted pin and exclusive local admission.
Require the same instance and record prefix, the cold marker and
the previous generation's write on repeated restarts, fresh HTTP,
exit, independent full disk comparison and a synchronized successor.
Refuse concurrent writers, stale pins, unsafe links, changed or
incomplete input. Interrupt publication before rename and require
the prior generation to remain usable. Never expose a committed
generation to guest writes or treat a pin as cross-host fencing.

### Cold volume movement across separate roots

Use private disposable copies. Verify the latest trusted pin and boot
the source guest. Require a new generation after a synchronized write
and source exit. Transfer the generation chain over bounded mutually
authenticated TLS into independent storage. Reject missing client
identity, stale generation and interrupted transfer before publication.
Require a durable local source fence and quorum ownership before
destination activation. Discard the commit response, deny replay and
verify the decision independently. Check source refusal after unlocking,
guest readback, HTTP, exact disk deltas, release and a later independent
restart. Keep ambiguous ownership fail-closed. This is a cold handoff.

### Resume a cold transfer with surviving custody

On fresh private copies kill a separate move worker after staging,
ownership confirmation and acknowledged destination publication.
Require SIGKILL and wait for exit before a replacement runs. Retain the
same etcd members and source retirement. Require minority refusal and
compare owner, audit, source fence, exact newest digest and unused
dispatch together. Reject stale pins, rollback and duplicate dispatch.
When a write was acknowledged by quorum, boot its exact successor disk.
Verify every generation, records, HTTP, sector update, release, source
denial and later independent restart. Keep an unacknowledged write or
missing quorum quarantined. Exercise the original whole-controller
failure path independently.

### Move worker loss with a running destination

Use a fresh copy of a pinned ARM volume and the same quorum throughout.
Have a Buildroot process repeatedly write and sync a private scratch
sector. Stop its controller. Observe advancing values from the host,
identify the switch and board as its only children and prove the
board holds the working disk open and locked. Reject replacement before
fencing. Kill the controller, wait for SIGKILL on it and both adopted
children, and require exclusive access to the same disk inode. Verify
the complete scratch delta against the pinned generation. Require a
single-use quorum record of the fence, reject stale digest and replay,
and use a new replacement dispatch. Require guest evidence that scratch
writes are absent, HTTP, record integrity, a synchronized next generation,
release, retired-source denial and a separate reboot. Distinguish guest
sync from acknowledgement by the replicated service. Repeat with a
fresh root and regress both acknowledged and unacknowledged loss.

As a negative control have the guest also sync a second sector in
scratch. Require the same kill and reap proof, then refuse to record
the fence or launch a replacement. Both stores must deny ordinary
restart and the acknowledged input files must remain intact.

### Persistent destination writer

Start with a pinned Buildroot disk. Preserve a separately synced working
disk beneath the destination before exposing it to the guest. Require
guest sync, block statistics, a quorum-bound acknowledged prefix before
failure, and advancing records during denied concurrent dispatch. Kill
the writer supervisor and reap both children. Hold the disk lock across
full-image validation and publication. Require an unbroken canonical
prefix covering all acknowledged records and no other changes except
the guest generation marker. Preserve complete trailing records, report
them separately and refuse a damaged tail or damaged acknowledged byte.
Refuse recovery before quorum acknowledgement of the new manifest.
Require guest digest readback after takeover and another independent
cold boot. Retain the prior generation. Regress scratch-only recovery.
This qualifies a local controller crash, not host loss or power loss.

### Volume authority and voter restart

Keep ownership, prefix, fence, dispatch and release transactions in
the custodian. Separate worker certificates must authorize only the
exact workload and phase read. From each worker exercise positive
readback and require typed etcd denials for self-fencing, rollback,
forged acknowledgement, release, cross-phase and other-instance access.
Revoke expired principals and verify denial with their original keys.
With a durable writer reaped and its disk pinned, lose quorum and stop
every remaining voter before replacement. Restart the same data,
compare all application records, membership identities and a new term,
and recheck access before dispatch. Require guest and independent
reboot verification. Repeat damaged and unconfirmed cases and
regress existing worker crash barriers. This tests etcd authorization
within a trusted host, not confinement of a hostile Linux account.

For Linux volume recovery require a private PID and mount view for each
worker. Before dispatch, attempt to open real administrator and signing
keys, inspect and signal the custodian and a voter, and write-open each
committed disk and the pending marker. Require denial and successful
authorized reads. Retain the live writer, process death, lock, voter
restart, guest readback and independent reboot checks. Exercise staged
loss, committed loss, publication and corrupt journal rejection. Fail
closed when namespace setup fails.

Require each volume worker to see a different network namespace, fail
direct connection to the live API and a host abstract Unix listener,
then successfully run the real certificate and permission checks over
a fixed API relay. Keep QEMU console, guest HTTP and journal readback
working after removing the local TCP listener. Repeat all six worker
loss barriers, corrupt tail, stale source and pending target tests.

For every recovery worker require the relay to close, the etcd read
grant to be revoked and a fresh read denied before guest start. Verify
the worker sees its Unix relay closed. With AOS_MOVE_RESUME=durable
inject AOS_RELAY_FAULT=before, during or saturated. Require denial
before first destination boot, no replacement, intact pending and
retired disks, and no remaining processes. For during, isolate the
selected voter from its surviving peer and observe a new outstanding
Range RPC before disconnect. For saturated, queue abandoned sockets
and bound relay shutdown. Repeat normal recovery, independent reboot,
minority denial, voter restart and damaged-tail rejection.

For published loss use AOS_RELAY_FAULT=next-during. Require the first
guest's acknowledged successor to survive byte-for-byte, no second
destination board and denied ordinary startup. Each induced relay
failure must include an etcdctl deadline failure.

For opt-in retry only, recover an unused initial dispatch with the
original live custodian after a verified read timeout. Require no boot
permission issued, confirmed role removal and process collection, no
destination board, an unchanged pending chain, retired source, minority
read refusal and a one-use quorum decision. Reject stale and duplicate
requests. Test a new generation and interruption after dispatch.
Only the independently authorized replacement may boot, complete HTTP,
write the next generation and pass a separate restart. Keep generic
failures and missing attestations quarantined.

Kill the initial recovery worker after its timeout and before it can
report it. The surviving custodian must revoke its role and withhold
retry. Separately kill the custodian after the replacement dispatch
commits. Verify guardian collection, no second worker, no destination
board, identical committed transfer files and refused ordinary startup.

For an opt-in persistent ARM handoff, stop after the durable journal
is fenced and the voter restart has succeeded. Require an externally
pinned private three-voter data directory, zero processes remaining,
a retired source and a pending destination. A separate Make invocation
must verify all voter files and the pinned generation before launch,
preserve member IDs and the control history through a new election,
rotate transport and client identities and reject stale access. Require
the original owner, fence and acknowledgement in a single-use claim.
Demonstrate guest HTTP, journal digest and independent successor reboot.
Reject changed or missing voter data, a mismatched disk, conflicting
owner, wrong pins and replay. Never treat persisted intent as proof of
remote host death. Only a clean local park may issue a restart pin.

After a clean release, verify a third invocation can reopen copies of
the three stopped stores under newly rotated identities. Check the
original owner key is absent and both the release audit and last
manifest exactly match. Require zero board launches, unchanged
original voter files, and refusal of a stale or superseded disk.

Kill the opening custodian after it consumes a valid park and starts
voters. Require the guardian to reap remaining children, no release
or replacement launch, replay refusal, and separate direct-start
denials for both the retired source and pending destination.

### Guardian witness after the opened transaction

On Linux only, require the guardian to observe the stopped controller
before dispatch, kill it, collect exactly the three named voters and
reach ECHILD. Issue a separate pinned inventory only after cleanup.
Require the original park pin, unchanged disk and pending journal,
all original records plus exactly the opened record, absent replacement,
a new election, and one conditional witnessed transition before the
first replacement launch. Require guest integrity, release audit and
standalone reboot. Refuse replay, bad pins, changed data, unaccounted
children, missing guardian, and a prior dispatch. Preserve the ordinary
open and crash semantics. Never translate this into remote authority.

### Single-command guardian recovery series

Given only a private generation-two store and independent pin, copy
the verified chain under lock into disposable storage. Reject wrong
input before launching a voter. Exercise separate guarded processes
for park, controlled stop, missing and stale witness, damaged disk,
recovery, replay, audit, retired source and independent reboot.
Assert receipt identity, exact denials, cleanup and generation lineage.
Recheck the original at the end. Remove disposable files on success,
keep failed evidence private and bound all child waits.

### Storage epoch acceptance

Use a disposable copy of a trusted ARM generation-two disk. Exercise
a separate nbdkit process through real NBD clients. Authenticate the
local UID and per-epoch export. Hold a connected first writer with a
write inside the provider, change ownership under the storage lock,
accept a new write and then release the old one. Require stale write,
read, flush and reconnect denial and exact bytes. Kill and restart the
provider without resetting ownership. Exercise a failed backing write,
verify unchanged disk, reject malformed authority and stale credentials.
Boot the ARM guest with only the new export, check the journal and HTTP
response and require a synced guest write through NBD. Reboot from the
published successor and verify the original input remains unchanged.

### Quorum and guest storage handoff

Stage a private copy of a pinned ARM generation-two disk under a
real three-voter quorum. Require two guest journal writes, the new
generation sector, and a further guest write held at the provider.
Bind the intended epoch change to this exact disk. Revoke while the
writer process is alive, observe denial of its held I/O, and require
unchanged disk bytes and separate NBD readback and flush with the
successor credential. Require source process death, quorum agreement
on the storage receipt and single-use activation before a fresh board
starts on the new export. Verify the successor journal, HTTP and
synced disk marker. Refuse wrong or missing receipt and replay.
Inject controller loss on each side of rotation, provider error,
provider death and minority unavailability. No ambiguous path may
start the successor or change the original store.

Also require exact provider PID and transfer offsets for the source.
Corrupt a private byte outside the journal and generation sectors
after the source dies and require full NBD digest rejection. Kill
the controller after a successful quorum storage acknowledgment
but before activation and require zero replacement launches.

### ARM v7 import with a revocable source disk

Keep the ordinary FP move as a control. Require actual source QEMU NBD
writes, a paused source, provider rotation under the I/O lock and rejection
of retained read, write, flush and reconnect before copying. Bind the
unchanged disk and exact guest cut to the quorum promotion transaction.
Missing or incorrect storage records must block promotion. Kill the
controller on both sides of rotation and require bounded cleanup without
activation. Require existing receiver RAM, CPU, FP, write and open TCP
checks on success. This lab trusts the host and private destination.

### ARM v7 destination grant

Keep the source revoke and all guest continuity checks. Require a second
provider for the standby, a paused receiver, the actual open disk inode,
a full protocol readback and refused early writes before promotion. Issue
write access only to the designated receiver after the exact quorum
decision and repeat validation. Require real destination writes while an
independent client is denied. Revoke before releasing ownership and
reject retained requests and reconnect. Kill the worker after commit
before grant and after grant before dispatch. Corrupt the staged disk
after commit and require refusal. Preserve ordinary and cold controls.

### ARM v7 source preflight refusal

Record only a fixed reason for an invalid export. Do not serialize a
partial cut. Require a real blocked source NBD write, suspended vCPU
and an observed block refusal before releasing the operation. Resume
only the original source under the existing bounded retry policy.
Require a new complete cut, both storage fences, full receiver readback,
writer progress and TCP completion. Preserve hard refusal on malformed
metadata, uninitialized devices, register, interrupt and clock failures.
Exercise a clean transfer, host tests and the full OS gate.

For the two-provider v7 lab compare identical serial and parallel
staging and full frozen disk verification. Keep each credential check,
the independent attached descriptor and protocol readbacks, and the
existing full application clock. Report the final stop bounds alongside
retry time. Require rejection of a corrupted destination before grant
also in parallel mode. Do not infer a speedup from individual runs.

A rejected volume must release its unissued lock even when another
descriptor references the same open file description. Require immediate
readmission after clearing the pending marker and continued exclusion
while a successful store or its duplicate still owns the lock.

### Fenced source RAM backing

Before enabling any faster default, compare the complete paused source
RAM file in guest frame order with a separate QMP pmemsave sweep of the
same VM. Require the instance token, exact length, identical SHA-256
for input, assembled artifact and receiver QMP readback, and rejection
of a changed byte before staging. Keep the default anonymous source
and all disk, authority, register, TCP and cleanup checks. Exercise the
file path with ordinary and seven-period native IPC workloads, and
with a busy disk. Compare elapsed times including sync and readback.
The application target remains below 5000000 microseconds.

### Controller loss after a fenced v7 commit

Use a surviving Linux subreaper and three real etcd members. Stop and
kill the controller after ownership commit, after writer publication,
after durable dispatch intent and after dispatch. Require exact child
custody, reaping, independent provider revocation, stale NBD rejection,
sealed component validation and matching owner and slot revisions.
Only the first two points may import into a new board. Require an
exclusive new writer, no duplicate admission or dispatch, matching
register and RAM readback, continued guest process and journal, fresh
HTTP connection and final release. Deny a missing receipt and a damaged
seal. Never infer lack of execution from missing log lines. The complete
outcome must include guardian cleanup.

### Unannounced ARM controller loss

Before the ownership commit require the surviving supervisor to pin
the controller, boards and provider with pidfds, the open disk inode,
the manifest digest and the staged owner and capacity slot. Inject
SIGKILL without a controller stop or handshake, including while a
writer or dispatch transaction is in flight. Record randomized delay
and actual observed stage. Require all registered processes dead,
all helpers reaped, fresh quorum decisions, stale grant denial and
the original component, network and journal checks. Allow no volatile
retry if activation intent exists, even with no worker receipt.
Reject conflicting identities and malformed completed records.

### Sequential controller and storage custodian loss

On the ARM v7 transfer profile, kill the original controller on writer
publication. Give a separate process retirement and restore duties.
Kill it without a pause before retirement, after retirement, after
spare admission, on writer publication, on activation and on first
observed durable write. Keep quorum and process custody in a surviving
observer. Require complete child closure, pinned seal revalidation,
old export rejection, disk and journal checks and a guarded read of
owner, slot, retirement, grant and activation. Retry only from a
still-unadmitted spare and verify fresh HTTP and release. Otherwise
preserve ownership, fence further dispatch and reject stale admission.
No inference about power loss or remote fencing follows.

### Storage recovery authority

Repeat every sequential kill with distinct mTLS identities. Before
launch, require etcd to deny an inactive principal. Limit active
workers to named keys for one instance and one slot. Require forbidden
mutations of other instances, slots and earlier audit records to fail.
Deny access to the voter and provisioning directory, including through
procfs. Revoke after each death and prove the retired credential can no
longer read or mutate the owner before authorizing the next stage.
Keep the same disk, execution, recovery and refusal requirements.

The active custodian must also fail direct owner, recovery audit
and reservation mutations. Permit just one pinned recovery admission
over a private local socket. Verify peer PID and UID, reject stale
revision and duplicate messages and leave no listener after handoff.

### Read-only initial placement client

Repeat the seven dual-loss cases with no etcd write permission for
the initial worker. Require direct owner, slot, cooldown, source fence,
writer and audit mutations from inside that worker to fail by permission.
Bind a fixed protocol to the controller PID and the observer. Exercise
reservation, storage staging, promotion and writer decision, retaining
the existing competing-slot, cooldown and cut checks. At every step
reject malformed frames and duplicate execution, deliberately lose
the success response, then recover the decision through an atomic
quorum check before permitting the next step. Verify that wrong peer
identity and stale bindings are refused. Rerun the granted regression.

The observer must build the source before starting the initial worker
and build the receiver only after source boot. Both worker domains
must fail write-open probes on tracked source, the active boot image,
the observer log and the platform helper. Keep the separate worker
evidence directories writable. Verify the receiver image before the
first commit and preserve the checks during recovery.

In the same Linux workers require a denied SIGURG to the observer.
Deny setns and unshare, prevent namespace creation by clone, and
force clone3 fallback to the inspectable clone flags. Test those
filters without changing host namespaces. Reject unsupported ABIs.

### Read-only recovery client

Remove the custodian's direct etcd grants for retirement, replacement
writer and activation. Test denials from both live workers. Use only
fixed peer-checked requests to the surviving observer. Reject wrong
peers, malformed requests, stale status queries and duplicate execution.
Drop the success reply for each mutation and require an atomic status
read before proceeding. Run all seven dual-loss points plus loss
after writer grant but before publication, and after activation but
before the custodian receives any dispatch permit. Keep the original
controller-only regression. Require no stale execution, no release on
uncertain dispatch, and full journal, seal, NBD and cleanup checks.

During the first matrix run, source preflight exhausted all twelve
attempts before supervisor injection. The read-only role denied the
legacy cancellation transaction. Preserve this failure. Exercise
cancellation deterministically by holding an actual source write
through twelve attempts. Require observed source survival and disk
integrity, no published fence or admitted replacement, guarded
cancellation and release, and no remaining owner or spare slot.
An incidental cancellation must never pass a requested crash test.

## Heterogeneous emulator membership

Before considering physical admission, require simultaneous native
ARM virt and PC99 IPC boots from pinned inputs. Require successful
service checks on each fresh boot, distinct mTLS principals, cross-node
write denial and an atomic registration decision. A second PC99 boot
with copied identity must lose while the original owns its slot.
Kill each original emulator in turn. Require the other to remain
running, refuse replacement until local reap, restart using the same
node credential and reject old proposals and stale retirement after
rejoin. Keep credentials out of the evidence directory. Preserve
separate serial captures, transaction records and shutdown status.
This gate is for a trusted host supervisor, without hardware identity
or a claim of guest-originated enrollment.

A membership decision must also gate an actual management operation.
Try to pause the incumbent using the cloned boot and each restarted
board using its prior boot. Require refusal and a running target.
The current member may pause and resume once per incarnation, with
QMP state checks and a denial on replay. Do not retry an uncertain
dispatch. Require the other emulator to remain running.

With both boards admitted, kill the elected voter, verify a new term
and interrupt the surviving majority after an authenticated pause
proposal. Require the decision transaction to time out with neither
board paused. Restore quorum, supersede the proposal and inspect the
durable audit key without retrying the operation. A timed out write
may have committed. Require fresh reads from both nodes afterward.

## Local gateway separation

Run two independent Linux gateways with supervisor-held QMP
streams. Deny access to bootstrap and peer keys and peer command
slots. The ARM board must answer fresh CC guest-list calls before
and after a supervised pause. Require PC99 service IPC evidence from
each new boot. Try dispatch before authorization and twice after a
single grant. Kill a gateway after QMP stop, before confirmation.
Verify the peer stays available. Do not admit a replacement until
the failed board is reaped, membership retired and credentials
revoked. Exercise the leaked credential with the new public token.
Require cleanup on failure and success. Keep the original membership
suite independent.

## Placement through a confined gateway

Start a PC99 IPC node and a managed ARM virt Buildroot node. Verify
the ARM board has no automatic guest. Require architecture and slot
capacity checks before issuing a create. Race two distinct reservations
for the 512 MiB ARM slot and require one winner. Exercise cancellation
before dispatch, duplicate issuance, wrong generation, saturation and
uncertain completion. Use the real CC create path, an in-guest challenge
that cannot pass through terminal echo, guest suspend and resume, and
readback of the same guest's volatile state. Require acknowledged
destruction, stale handle denial and process fencing before release.
After a lost reply retain the reservation through board death and deny
reuse of the old gateway grant. Regress both boot-only profiles.

The initial pilot showed numeric handle 1 and shell PID 136 on
both boards. Treat these as local identifiers. Inject an actual prior
permit into the replacement's mailbox and require rejection before
admitting new work. Require a per-job SHA-256 check over a unique
32-byte nonce followed by 1 MiB of zeros in guest tmpfs before and
after suspend, plus advancing uptime and a stable shell PID. Deny
withdrawal after issue even when no creation reply arrived. Confirm
the configured mapping and record guest-reported usable memory.

## Supervised guest I/O

Use only a newly created, zero-filled 64 MiB private file per board.
Require ARM virtio block driver activity and a 16 KiB prefix of an
HTTP download through an isolated guest-forwarded socket before
suspension. The guest must independently verify the expected prefix
and write a record to the virtual disk. Lose the first gateway with
the connection incomplete. Fence the board and compare the entire
disk to an independently derived image. For the second job withhold
the distinct HTTP tail until confirmed suspension. Require the
original download to finish after resume with no second request.
Require a second disk record, verify both records and every unchanged
byte after board exit, and check all earlier placement gates.
This test does not move a guest, disk or connection to another host.

For a negative run, change one previously untouched byte of the
private file after the second emulator exits. Require a failing
result, no second slot release, a successful linearizable transaction
proving the slot remains held, and full guardian cleanup. On normal
runs commit the verified disk digest in the same transaction as slot
release. A diagnostic digest in a client log alone is insufficient.

### Managed cold recovery after gateway loss

Require source reap, credential revocation, verified disk and quorum
release before copying the full private disk into a new board. A
corrupted source must fail before a replacement starts. Bind the new
permit to the parent job, compare its release token and exact disk
digest and consume attachment once. Try a wrong digest and a duplicate.
Require the cold guest to demonstrate the old sector hash and absence
of /tmp/owner before any writes, then preserve that sector through
suspend, HTTP completion and two new records. Recheck all bytes and
the unchanged source. Preserve plain placement and fresh disk tests.
This is a new execution attempt with lost RAM and connection state.

### Fenced v7 receiver scheduling experiment

Compare seven with seven-vcpu on the same ARM virt configuration.
Only the execute-import test image may select the shorter VMM and
guest scheduling contexts. Preserve each 25 percent budget, priorities
and refill counts, all seven service settings, the guest binary and
the ordinary source. Check the actual bindings in the serial output.
Reject absent, duplicate or unexpected markers. Require identical
export and receiver state, journal continuation, HTTP completion
without retry, both provider fences, exclusive commit and cleanup.
Run with and without native IPC, include a busy source and require a
damaged destination to fail before grant. Keep the original five
second application and dispatch limits, report all misses and verify
that switching back removes the experimental scheduling profile.

### ARM v7 online RAM and disk copy with two storage providers

Use a running export page only for immutable frame allocation metadata.
Require the exact v7 source and paused matching receiver before copying.
Seed 512 MiB in GPA order, refresh changed 4 KiB pages during source
writes and bound online work to two passes. Neither is a usable cut.
Require online journal replication and source progress. After stopping
the guest use the existing full FP, interrupt, clock and device checks,
storage revocation, final disk seal and independent full RAM comparison.
Reject a changed frame map, an altered seed or a mismatched storage
receipt. For seed damage prove the source survives and the destination
never runs. Preserve the original v5 RAM path and ordinary v7 transfer.
Record dirty page counts, all stop attempts and application times.

### Online refresh write limit

Before final suspension allow an optional positive 4 KiB page limit
for the second online pass only. Stop before writing the first page
over budget. For a one-page limit verify that the partial destination
cannot run, no final replica seal or ownership transfer occurs and the
source keeps the original PID, FP witness and progressing journal.
Reject malformed limits and incompatible scenarios. Test equality,
overflow into the next frame, and a limit large enough for a real move.

Force twelve busy refusals with an unsealed online replica. Require
an explicit incomplete-binding acknowledgment, no seal and no final
cut. Release the held request only after the source resumes and
confirm guest progress before revoking storage and releasing the slot.

For the v7 workload timing repeat, arm the FP loop before the online
RAM seed and retain its identity across both sweeps. Require the FP
result to match on the destination or surviving source. Verify this
ordering in events, include cancellation and keep the original guest
writer, HTTP, storage and state checks. Compare frozen delta counts
and report full elapsed time separately from dispatch.

Reject an invalid refresh budget or conflicting configuration before
the handoff controller builds images or boots any board. Require no
launch event in either failure, zero remaining children and completion
of a valid transfer with the admitted configuration.

### PC99 deleted endpoint and memory denial

On the optional six-domain PC99 revocation image require all 128 service
responses first. Root must delete the service slot before releasing the
reporting client. Require a repeat call reporting InvalidCapability with
index zero, then a kernel VMFault with the client's private badge for the
planned unmapped user write. Suspend it and remove the report endpoint
before allowing the display. Require optical and USB traces, a distinct
32-bar display without serial, and signed-image tamper refusal. In disposable
builds retain the service slot or change the fault address. Neither may
reach boot completion or paint success. Keep the original paired image
usable. This tests one slot and one page, without claiming total revocation.

### PC99 progress after a peer faults

Require seven signed domains. Before releasing client 5 to retry and
fault, root must see client 6 blocked in a Call, a complete sentinel
page initialized by client 6, and a distinct badge. Both use the same
numeric address. Only client 6 maps the page. After the badged VMFault,
suspend client 5, remove both of its service and report slots and check
the entire page again. Issue a fresh challenge to client 6. Require 32
status-checked calls, a matching response, an intact page, and teardown
of the two client 6 endpoint slots and page mapping within 2^32 TSC
ticks of challenge issuance. Use the virtual TSC as a local deadline
only. Bound missing IPC with the external QEMU watchdog. Require visible
success without UART, with optical and debug port traces validating
the order. Reject stale challenge, corrupted page, retained service
slot and missed deadline independently. No physical boot, full CSpace
reclamation or general scheduling guarantee follows.

For contention, run client 5 above client 6 with a 1 ms budget per
100 ms. Between reporting the retry result and faulting it must run
a finite CPU loop. Require a first set of 32 calls by client 6 and
an intact page before the fault, followed by a second, distinct
challenge after suspension. Sample client 5's MCS consumption on
both sides of the first response. Require positive work after that
response and total work exceeding one full budget.

### Portable diagnostic media

Build the pair, provision both target capacities and rehearse in one
invocation. Publish a directory only after both disk hashes, both partitions,
the PC99 boot and U-Boot readback pass. Include only the two compressed
images, the provision receipt, the pinned virt reader and checksums.
Repeat rehearsal from the copied directory with no PAIR_INPUT, BOOT_DISKS
or BOOT_RECEIPT. A changed or missing reader, modified compressed input,
wrong receipt, symlink or unexpected profile must fail closed. This is
local transport for testing only. File hashes do not establish provenance.

### PC99 recreation and direct I/O denial

Use the [recreation gate](runbook.md#pc99-client-recreation-gate).
Before each 32-call survivor batch require InvalidCapability from both
the retired alias and the ungranted log endpoint. After the final batch
require a kernel user exception 13 with error code zero at the signed
probe's declared IN instruction for COM1 scratch. Reject an unrelated
trap, a completed IN, a retained slot, a missing page pattern, a reused
badge or a late response. Count each negative only when it fails the
intended check. No physical I/O experiment is authorized by this gate.

In each generation, after allocating the first 4 KiB frame, root must
receive seL4_NotEnoughMemory when requesting the whole 2 MiB through
the active client allocator. No fallback to the general allocator is
allowed. Require the same size to succeed after reclamation. Only
root issues these requests. They test the allocation budget at spawn.

### Fenced v7 pre-copy from a private RAM file

In the trusted Linux QEMU lab, compare the final paused guest image
against a fresh full QMP read in GPA order. Require independent receiver
hashes on all three passes, the same source and destination frame maps
throughout, journal progress during online copying, source write denial
and a single activated writer. Preserve the process, FP, timer, HTTP and
storage checks. Damage a final destination page and require refusal before
admission. Reject a damaged seed and a one-page refresh cap with source
progress and replica cancellation. Compare application interruption against
the five-second gate and a current anonymous-RAM control. Report misses.

For a repeatability report require at least three distinct completed
direct transfers with the seven-service period and parallel verification.
Check the original event stream for ordered passes, source write denial,
frozen digest, activation, FP result and writer revocation. Require a
consistent application timestamp and no reported HTTP retry. Reject a
duplicate instance, missing event, or substituted anonymous control.
Print individual callback and disk gaps even on a deadline failure.
Every callback must be strictly below 5000000 µs for a timing pass.

### Attribute the post-transfer callback

On the direct v7 profile preserve the original application deadline,
FP witness, disk fence and workload. Add a bounded attribution only
when a single download flow carries contiguous bytes, the cumulative
ACK covers the tail and the guest closes that flow before the callback
SYN. Require exact interval reconstruction and enclosing receiver CPU
samples. Suppress this breakdown on a gap, duplicate or conflicting
flow. Exercise sequence wrap, malformed and truncated traces and
verify serialized samples exclude port, sequence and acknowledgement
numbers. Retain a reference run and repeat with native IPC pressure.

### Retain the direct pre-copy cut

Require explicit retention on the ordinary fenced file-backed v7
transfer. The default must create no retained guest data. Copy only
the original guest frames from the paused, disconnected receiver
after the third pass. Match the frozen digest, storage receipt, source
fence and staged owner before publishing a private seven-file package.
Require publication before writer handoff. Confirm the live transfer
still verifies RAM, FP state, disk, callback and exclusive release.
Load the original package on a fresh non-executing receiver with the
trusted pin and the complete offline fault sweep. Reject a corrupted
archive write before publication or promotion. Reject incompatible
storage and retention options before boot. Measure publication time
and full interruption without changing the existing deadline.

### Recover a staged direct pre-copy under supervisor custody

Use the same three-slot Linux custody and independent storage tests as
the fenced ARM controller recovery suite. Require three direct passes
with a frozen digest matching the sealed RAM, source reaping, matching
storage and source fences, and a private package before primary commit.
No retained user archive or alternate RAM dump may authorize recovery.
Kill the controller after commit and after writer grant. Require the
supervisor to retire the original board and provider, independently
admit epoch 3, verify reloaded state, reconnect HTTP, advance the
journal and release. Refuse replacement after dispatch intent or actual
dispatch. Test missing provider evidence and damaged sealed RAM. Exercise
an unannounced process loss and repeat a stopped-copy control. A
successful refusal does not count as a workload recovery.

### Direct v7 pre-copy across two controller failures

Keep the split-controller restrictions and three-slot contract.
Require the initial worker to request a read-only seal check from
the placement observer without obtaining quorum write rights. Bind
the request to the original staged cut and owner, source and storage
fences, spare, absent target audit, writer and activation. Refuse
malformed, stale and replayed requests. Before promotion require
the observer to verify the private manifest, execution image, final
direct RAM receipt and original journal progress. Reject an altered
pre-commit transcript. Verify both process deaths and volume fences.
Only retry after the first three pre-admission losses. Preserve all
later decisions including lost replies. Compare with stopped-copy
recovery and confirm zero remaining children and private scratch.

For intentional busy cancellation, require two direct running passes,
an unsealed cancelled replica, twelve refusals, verified source
progress, no staging or promotion and release through the observer.

### Surviving gateway during direct v7 recovery

For losses after commit and after writer grant, retain one restricted
gateway and its HTTP endpoint outside the killed controller. Require a
single GET, exact first half before the loss, no second request, the
remaining half only after fenced spare activation, guest digest callback,
matching payload, unchanged memory and journal integrity. Check process
custody, old writer denial, cleanup and release. Inject gateway loss
before replacement admission and require refusal without a fresh HTTP
fallback. Reject incompatible options before voter startup. Compare to
the original fresh-connection control. Measure recovery and callback
latency separately from the total response hold.

Repeat with a second loss before retirement, at lost retirement reply
and after early readback. At both process registrations compare the
observer's exact child set to the two surviving voters and the original
gateway. The second worker must never reach admission. Require both
credential revocations before the observer can deliver the HTTP suffix.
Require receiver relay evidence of the complete suffix, cumulative ACK,
client FIN and digest callback with no new download handshake.

### Observer preboot before a v7 recovery

On the retained gateway profile reserve slot 3 and check its revision
and original owner before booting one additional blank receiver.
Require a paused spare with an idle NIC and separate read-only export
before the first source cut. Reject a different image, stale reservation
or changed backing bytes. Check exact observer children on dual losses.
Do not enable early readback by another custodian while the spare
occupies the third slot. After fencing, use the same spare identity for
the normal import, storage and activation checks. Require original TCP
completion, advancing journal, clean release and teardown. Compare
kill-to-dispatch with 5000 ms and report the full prefix hold and
recovery times. Keep a cold control and inject spare disk corruption
and gateway loss without booting a fallback.

### Direct sealed RAM recovery on the paused spare

Require the retained gateway and registered third slot. After controller
death verify the original private manifest, instance, cut, slot revision,
image and v7 ABI before transferring sealed RAM to the spare's unique
guest frame map. No extra recovery ram.bin. In dual trials do this only
after reaping both controllers. Keep the spare paused and isolated.
Read all receiver frames back against the pinned digest before import
submission. Change one receiver byte after loading and require denial
before dispatch, even with an intact package. Check the original TCP
download, writer, journal, release and cleanup across the four preboot
windows. Compare an ordinary preboot control and retain all failures.

### Guest CPU around the original TCP callback

Use the direct preboot profile with and without guest sampling.
Keep the same wget, digest, callback, CPU witness, RAM and journal
tasks and all receiver budgets. Require three ordered shell samples
with matching instance, PID, start tick and nondecreasing own and
waited-child counters. Report unavailable schedstat explicitly.
Compare normal FP priority with nice +10 and confirm the actual nice
value on both sides of the cut. Require the same FP/SIMD evidence,
TCP tail, full release and cleanup. Retain target misses and do not
equate guest process ticks with host elapsed time.

### Load balancing with an independent resident board

Before starting the private cluster, reject any unknown resident mode.
Use two 4096 MiB logical hosts and two running 2048 MiB boards, each
with its own Buildroot login and private network. Obtain three stable
QMP observations at least 200 ms apart. Require a peak reservation
reduction of at least 25 percentage points and admission by the usual
store transaction. Revalidate both boards before reservation. With
both on the source require peak 100% to 50%, the existing full-board
transfer checks, independent resident file integrity, advancing clock,
network progress and no reversal. With one on each side reject a move.
Kill the resident after the third positive sample and require refusal
before reservation or receiver launch. Run the original cluster case
as a regression. These are logical assignments on one Linux machine.

### Quorum capacity changes during a resident move

In a fresh disposable store, bind the equal-host RAM inventory and
current ownership revision before reserving. Require the reservation,
commit and release to update inventory and audit atomically with the
ownership transition. Reject a second writer using the previous
inventory revision. Force an identical-value inventory rewrite before
reservation and another in a separate run after fencing the source.
The former must leave the source running without receiver launch.
The latter must leave the destination stopped. Neither may publish
the failed transition's audit or advance ownership. Require receipt
and guardian cleanup checks plus the resident, balanced-placement,
resident-loss and original single-board regressions.

Also change the inventory after both boards exit. A stale release must
retain the target ownership record and charge, leave the existing
cooldown in place and publish no release audit. This exercises a
conservative capacity leak until reconciliation.

### Reconcile a stale pair release

Run the real equal-host transfer. A separate release process must
deny reclamation while the receiver lives. After successful wait
on all three QEMU processes force a stale release and bind an exit
record to the retained owner and current inventory revisions. Kill
the surviving voters, require a failed linearizable read and restore
all three from their original stores. Compare durable records before
and after restart. Discard the controller's capacity pin. Require a
new process to release the charge only once. Kill it after the
transaction before acknowledgement, then verify an independent
retry cannot repeat the write. Check the zero charge, absent owner,
release audit and existing cooldown. Rewrite identical inventory
bytes after exit certification in a second run and require denial
with the entire charge intact. Repeat the original stale-release and
successful controls. These tests cannot certify remote fencing.

### Capacity recovery across real cooldown expiry

Use the full 330 second lease. Confirm it remains at 300 seconds and
observe its eventual deletion while the owner and audit stay pinned.
Exercise expiry before the last board exits and after all voters
restart. While the receiver lives, a fresh release attempt must still
fail after expiry. Verify the same guest shell, private file and
advancing uptime. After exit require the certified revisions, lost
reply, replay refusal and zero charge. Verify the absent key stays
absent. Reject an identical replacement cooldown at a new revision,
even if the lease was preserved. Repeat the original paired recovery,
inventory race and single-board cooldown controls.

### Pinned diagnostic disk export

Require an independently retained SHA256SUMS digest for raw export.
Verify it against the manifest bytes used to check the private kit
snapshot. Refuse missing or wrong pins and altered inputs before
QEMU. Keep unpinned rehearsal available without export. Publish both
raw files together under a new run directory only after both disk
hashes, partition checks and QEMU observations pass. Independently
verify the resulting files with sha256sum and the existing readback
suite. No block devices, firmware writes or physical claims.

### Supervisor-only QMP in the Linux gateway lab

This supersedes direct monitor delegation in the earlier gateway trial.
Keep QMP solely in the supervisor. Require a close-on-exec monitor,
an exact child socket inventory and an independent supervisor check
against the live monitor socket. The ARM child may still receive CC.
Leak a real monitor in a disposable fault build and require rejection
before readiness. Require fresh quorum consumption of the exact permit
before each supervisor pause and reject premature and repeated
consumption. Confirm actual paused and running states directly,
including gateway loss after pause. Repeat managed guest placement,
network, disk and cold recovery cases. Preserve failures and verify
guardian cleanup.

### Supervisor-only guest control

Require both gateways to inherit only the guardian link and its duplicate.
Validate CC and QMP exclusion independently in the parent. Require fresh
one-use quorum consumption covering model, live board, reservation, permit,
issue and any parent attachment before CC create. Reject revoked grants
after gateway acknowledgement and deliberately inherited CC in fault builds.
Keep gateway death after a witnessed create, guest I/O during suspend,
cold recovery and peer progress checks. Capture receipts in the supervisor.

### Managed supervisor loss under Linux

Kill the controller after grant consumption and separately after a
Buildroot witness and synchronized sector write. Require the local
subreaper to account for both boards, both gateways and all three
voters before reusing the same voter directories. Authenticate to
the restarted quorum and verify original member and cluster IDs,
slot, issue, grant and consume record. Reject replay and overlap,
revoke old gateway roles, record quarantine exactly once and withhold
slot release and disk publication. A changed claim must prevent
quarantine certification. Keep cleanup independent of the observer.

Only an explicit restore trial after the written cut may leave
quarantine. Require a fresh election, full verification of the
private 64 MiB disk, atomic publication and slot release bound to
the quarantine, and rejection of a second release. Start fresh PC99
and ARM generations, match the prior sector inside a new guest, check
I/O across suspend and reject stale handles. Corrupt the final disk
byte before publication and require the reservation to stay held.

### Managed recovery credential rotation

After local fencing, replace all client, API and peer credentials
before reopening any voter. Check live identity and fresh election.
Require a source-matched verifier denial for each of eight retired
clients on all three API endpoints, including root and controller,
and for each matching retired peer. Inject retained trust in a
disposable build and require failure before the first reconciliation
write. Separate retirement from disk publication using temporary
exact-key roles. Check cross-step, foreign-job, consumed-record and
post-revocation denials. Repeat recovery, stale-claim and damaged-disk
cases and exercise the shared voter transport regression.

### Confinement of recovery transaction clients

Run every temporary retirement and publication transaction and
denial probe with a single read-only identity under the gateway's
Linux filesystem, socket and process restrictions. Require no inherited
descriptors above standard I/O, no access to administrative, voter or
sibling keys, and no connection to a second voter. Check the same
copied identity before grant and after revocation. Independently
confirm publication on quorum before either replacement board starts.
Inject an exposed key, an inherited descriptor and missing revocation
in separate disposable builds. No trial may admit a replacement on
ambiguous authority or unconfirmed publication. Repeat real cold
restores, corruption, changed claim and ordinary gateway regressions.

### PC99 desktop USB and storage rehearsal

Exercise a separate 1920 by 1080 survivor profile on an emulated
four-core eight-thread AMD CPU with 8 GiB, no UART, debug port or NIC,
read-only USB boot and two writable file-backed SATA and NVMe decoys.
Require the full post-kernel pattern twice, four seconds apart, actual
discovery of both disks, no guest writes or discards and unchanged
contents after QMP shutdown. Deliberately modify a decoy in scratch
and require refusal. Keep previous kit pins and tests. Reject a wrong
geometry, malformed scanout, mismatched profile or media hash.
Produce and independently rehearse a new paired diagnostic archive
and raw files with readback. No attached host disks or physical boot.

### Linux emulator lifetime

The direct QEMU test and TAP launchers must still create a new process
group. Terminate a disposable xtask runner after its emulator starts
and require the exact child to disappear within five seconds. Repeat
with a normal run. Keep interactive terminal group handling unchanged.
Retest qualification scenarios that use the common launch policy.

The AArch64 test image must resolve the compiler-emitted memset in
serial_log_flush using the existing freestanding runtime, start the
contract runner and report real TAP assertions and a successful sentinel.

### Retry after a busy disk on direct ARM pre-copy

Compare at least three ordinary and three opt-in busy storage runs,
keeping the file-backed source, parallel verification, seven service
period, native IPC workload and all fencing and target checks. Only
a validated block-busy refusal can shorten the wait. Retain the
12-attempt bound. Require safe cancellation on persistent busy,
refuse unrelated combinations before board launch and preserve timing
misses. Report callback against 5000000 µs separately from the last
stop bounds, retry holds, disk visibility gap and challenge time.

### Source block refill trial

For direct file-backed busy v7 moves require exactly three source block
bindings at 1000/100000 µs, unchanged receiver seven and normal retry
delays. Compare three fresh controls and three trials with native IPC,
parallel verification and identical ownership checks. Reject mixed
series and invalid options. A held write through all attempts must
cancel without granting the destination. Keep the five second callback
gate and report final stop and visibility separately.

Replay must recompute the final suspension to activation bounds for
both busy series and reject reordered or altered samples. Report the
separate conservative time through QMP dispatch, allowing for truncated
milliseconds. Old non-busy receipts may lack these timestamps.

### Overlap pre-copy validation with disk staging

Compare three serial and three parallel v7 direct busy cuts under
the same short source block profile, seven receiver services and IPC
pressure. Require a paused isolated destination, stable frame map,
three complete RAM passes, independent full seed readback, disk sync
and verification, worker join before CPU import, QMP readback and the
unchanged storage fence and five-second application gate. Reject a
one-byte error introduced after staging ownership and before RAM
verification. Fail incompatible combinations before board launch.

### Guest RAM pressure

Use a real ARM64 Buildroot process under the file-backed v7 pre-copy
path. Allocate 4096 private 4 KiB pages, write a unique instance and
page index on each and continuously advance a generation counter.
Observe distinct advancing tags between seed and refresh. With a
2048-page refresh cap require at least 1024 such pages, refusal before
suspension, source progress, process and FP integrity, no destination
writer and released capacity. With 8192 pages permit all 4096 advancing
tags and require a complete fenced move, frozen RAM digest, guest
self-check and storage and connection continuity. Preserve timing misses.
Refuse incompatible profiles before launch. These are fixed copy budgets.
They do not measure hardware dirty events or physical link throughput.

For an optional convergence threshold below the 8192-page ceiling,
allow at most three complete running refreshes. Above 2048 changed
pages on every refresh, discard the receiver and check source survival
without a final suspend. With a 6144-page target require a full
transfer if the refresh fits. A refresh is never a frozen seed even
when the pass number is three. Reject an invalid threshold at admission.

### Replica helper after local executable replacement

In an isolated Linux scratch build, atomically replace the launcher
path with an identical copy after the controller starts and before
block-receiver launch. Require the original process image to launch
the replica, then a real storage transfer or safe pre-cut cancellation
with verified source state and no remaining children. Retain the
original failure. This tests one local helper across relinking.

### Stock applications during fenced pre-copy

Use only the existing Buildroot applications, without the FP package
or its forwarding socket. Keep a CPU-bound hash process running and
a second hash process blocked on a named pipe after writing an
instance tag and 512 KiB of zeros. Require distinct PIDs and stable
reader start time. Complete the same stream with a suffix on the
destination, or on the source after cancellation. Check the entire
digest independently, CPU progress, three RAM passes on success,
FP bank readback, continued TCP and disk writes, fencing and release.
Keep the five-second callback deadline. Reject incompatible inputs
before launch and refuse missing or altered stream evidence on replay.

### M6 guest monotonic sampling

On three independent direct file-backed transfers, require the same
runnable Linux FP process to sample CLOCK_MONOTONIC at least 256 times
before online copy and advance its sample count and time on the receiver.
Reject syscall errors, malformed or missing readings, regressing counters
and any observed backward step. Preserve the largest sample interval and
the existing five-second host callback test separately. Replay must reject
mixed profiles and missing or inconsistent samples.

### M6 concurrent fence and RAM readback

After source teardown and local fence durability, overlap a full
paused receiver RAM readback with quorum staging. Keep the private
disk, CPU import and activation behind both results. Require the same
frame map and file, disconnected NIC and independent VMM re-export.
Reject damaged RAM with zero running writers and staged ownership.
Require three fresh clock trials with measured overlap and unchanged
callback deadline. Reject mixed or incomplete event histories.

### M6 bounded context retries

Qualify an opt-in early retry after the v7 source VMM explicitly refuses
the FP context. Preserve the actual pause checks, twelve-attempt cap,
full guest resume between attempts, storage and timer delays, final
readback and original callback timer. Require three fresh clock transfers,
at least one observed shortened wait for the series to exercise the
change, and replay rejection of missing or altered retry evidence.
Keep the five-second application deadline separate from functional
success. Retain exhausted attempts and all timing misses.

### M6 read the previous receiver image during source stop

On three independent v7 clock transfers, overlap complete validation
of the second RAM pass with stopping the already suspended source and
revoking disk access. Require both operations to succeed before the
first frozen delta write. Check receiver identity, frame map and paused
status. Preserve independent final readbacks, the original attempt
timer, all storage denials and the five-second callback gate. Damage
the prior seed and require rejection before the frozen pass publishes.
Replay must reject mismatched digests and inconsistent timing.

### M6 recover a damaged online RAM image after source fencing

Allow one full rebuild only after a complete previous-image read
disagrees with the pinned digest, with a live paused source and the
same isolated receiver. Require the original file identity, frame
maps and successful storage revocation. Copy all 131072 guest pages,
compare independent frozen QMP and receiver readbacks before source
exit, then require the ordinary quorum, readback, ownership, disk,
TCP, FP and clock gates in three fresh injected transfers. Retain
the five-second limit. An unchanged image must still use a delta.
A second fault must stop the move without commit or a new writer.

### M6 source emulator loss during rebuild confirmation

Only after the suspended source was fenced, the whole receiver image
verified, a nonempty QMP prefix obtained and the source child reaped
with SIGKILL may a new stopped verifier read the retained anonymous
file. Require the same read-only mapping before and after the scan,
exact prefix and complete frozen digest agreement, and verifier exit
before quorum staging. Exercise three fresh source deaths plus missing
or damaged evidence. Keep all clock, application, storage, ownership
and callback gates. This test cannot establish survival of host loss.

### Sealed retained memory after source loss

For Linux stop-sealed, retain the existing workload, storage revocation,
source death and independent QMP checks. Require a size-locked 2 GiB
anonymous file at launch. After reaping the source, require kernel
write and seal locks before opening the verifier. Prove an existing
writable mapping prevents sealing and an existing writable descriptor
cannot change bytes or size after sealing. Reject seal failures before
staging. Exercise three independent kills after 32 MiB and replay
with missing or mixed seal evidence. Report the same strict five-second
application deadline separately from functional recovery.

### Pi diagnostic board selection

On QEMU raspi4b, start the Pi kit's U-Boot with its upstream Pi 4
DTB and a private SD image retaining the diagnostic MBR and FAT.
Require the intact Pi 5 payload to pass its original length and hash
checks and stop at a board refusal before go. Require missing, altered
and appended images to stop for their respective load, hash and length
errors. Require a single prompt, no jump, no exception or reset, QMP
quit and unchanged base images. Rebuild twice, compare pins, rehearse
the refreshed pair and reject the old Pi boot partition for deployment.
Real Pi 5 firmware and the positive board path remain physical gates.

### Dual disk membership rehearsal

Boot the survivor desktop from the expanded PC disk and native ARM virt from
read-only FAT via U-Boot without direct RAM injection. Require ordered loader
and payload verification before kernel handoff, reject corruption and trailing
bytes in either file and missing files, and repeat cluster admission, clone
denial, quorum loss and both process replacements from disk. Retain hashes
and serial evidence. This qualifies neither Pi firmware nor physical fencing.

For installed gateway admission, require a real ARM CC list response
after PC gateway loss, deny prior credentials after both replacements,
and check the disks after retirement. Preserve the direct-launch suites.

For managed recovery, boot both generations from the same immutable
firmware and FAT image. U-Boot must not enumerate the writable MMIO
volume. Require the existing placement, network, write, inherited
sector and stale authorization checks, six boot refusals and matching
boot hashes. Reject damaged source state before recovery.

### Disk-backed supervisor loss

Before triggering any crash, bind the original and replacement boards
to one observer-owned PC disk, ARM boot disk and firmware. Require the
existing seven-process fence, fresh election, key rotation, claim
quarantine and no overlap. Test claimed and written without restart,
then cold restore from a verified source with an inherited sector.
Require no promotion or replacement on changed claim, corrupt guest
storage, corrupt boot disk or changed firmware. Check the boot hashes
after fencing and after replacement, and require guardian cleanup.

### Replay reviewed disk sets

Using just the expanded PC disk, its independent hash, and the five
runtime files from the matching ARM archive, exercise admission,
gateway rotation, managed I/O and supervisor loss with cold restore.
No managed OS or firmware rebuild and no direct QEMU loading are
allowed. Refuse either profile swapped with the other, a symlink,
a changed firmware image, an incomplete set and a selector without
a PC disk. Retain the source-build suites.

For Linux portable execution, require a real run in a private directory
outside Git using only the tested runner, runtime dependencies, the two
reviewed guest profiles and media files. Record the executable digest.
Reject profile substitution and use of the portable switch with unrelated
suites. Retain ordinary checkout revision capture on other runs.

Package into a new private output directory. Refuse changed input,
verify both the outer hash and the extracted member manifest, expand
the compressed PC disk to a regular file and exercise recovery from
the extracted runner with only runtime programs on PATH.

### Removable UEFI diagnostic installer

Build one removable image with x64 and AA64 fallback loaders. Run the
writer under both OVMF and AAVMF against new, disposable files only.
Require exactly one enrolled, empty, whole 512-byte-sector target,
matching the requested profile and capacity. Reject absent, ambiguous,
wrong-size, nonempty and interrupted targets without additional writes.
Read back every changed extent before committing the header. After
shutdown require full image digest, partition checks and a separate
PC boot and Pi FAT reader trial on the outputs. Retain the image and
logs. No physical disk, system firmware or shared network is in scope.

For the USB path, boot the same fallback image via emulated xHCI.
Require x86 firmware to provision both the PC and Pi targets over USB.
Include a writable SATA and NVMe stand-in on successful x86 runs and
compare their contents after shutdown. Retain AArch64 qualification
as an independent writer host.

For measured-capacity builds, require an enrollment page specific to
the exact board and whole-disk digest. Refuse a stale enrollment of
the same size. Include a trial with a final partial 4 KiB page on both
disks and require the backup GPT to pass independent inspection.

### Firmware inventory before media selection

Build a separate inventory-only image with neither writer nor payload.
Report visible whole-disk byte capacities and logical block sizes over
the firmware console without disk writes. In QEMU check x86 and ARM
USB enumeration, x86 SATA and NVMe distractors and unchanged data.
Check x86 display-only output against the serial-backed reference
after clearing the console. The probes must shut down autonomously.

Compare QMP block statistics after guest-requested poweroff and before
quitting each emulator. Require positive reads and zero writes, write
errors and discards for the boot image, internal distractors and
untouched targets. Verify positive target write counts for successful
installs and a failed write for the injected header error. Preserve
whole-disk comparisons as an independent check.

Refuse an otherwise eligible read-only enrollment with zero attempted
writes, and require the firmware write and flush methods before any
body change. Revalidate enrollment between body flush and header commit.

### Overlap source hashing with direct pre-copy

Compare three unchanged and three candidate direct file-backed v7
clock runs with the same stop-read, context backoff, seven-service
receiver, IPC and independent disk transfer settings. Preserve ordered
source hashing of the bytes actually used, cross-frame token detection,
all receiver readbacks, refresh limits, frozen state checks and the
ownership protocol. Use only two source buffers and one queued frame
per digest worker. Join on every path, including missing tokens, failed
I/O and budget exhaustion. Inject final RAM corruption and require no
dispatch. Check a low page limit before the ownership transition.
Report frozen sweep time alongside dispatch, application receipt and
write visibility. A faster sweep cannot substitute for the five-second
application and dispatch limits.

Repeat with bounded token search scratch space. Check token lengths
1 through 64 across every split, including one-byte fragments, empty
updates and absent tokens. Run the frozen QMP comparison and refusal
checks again on the combined change.

The series checker must report frozen sweep duration and pages,
reject inconsistent byte counts, buffer counts and mixed pipeline
profiles, and still read older unlabelled traces. Run each group of
three through the same strict callback gate.

### Bounded middle FP-context waits

Compare at least three fresh stop-read clock transfers per policy
on the same two-buffer build. Keep the twelve-attempt limit, source
resume checks and conservative storage and timer waits. For the new
policy require a real fourth or later FP-context retry to demonstrate
a changed delay. Check actual minimum elapsed waits independently,
reject mixed policies, and retain every deadline miss and cancellation.
Keep the strict five-second application limit. Do not change defaults.

Report cumulative rejected suspension bounds separately from the
last suspension. Exclude sleeps while running. Include the callback
measurements in JSON even for a valid cohort missing policy coverage,
and require the checker to exit unsuccessfully in that case.

### Quorum transaction exit waits

Record launch-to-reap time for real quorum transactions without
extra synchronous log events. Compare at least three v7 stop-read
clock moves per wait implementation using the same original context
policy. Preserve transaction order, credentials, durable logs, stale
writer denials, failure status, deadlines and child reaping. Exercise
real child success, failure, timeout and fallback waits. Replay both
cohorts against the strict callback deadline, report cancelled runs
and compare transaction durations separately from end-to-end time.
Inject a storage mismatch and require no commit or dispatch.

For context transfers with transaction telemetry, replay the observed
window from source storage revocation to dispatch. Reject missing
transaction times, inconsistent instance or sequence, mixed wait
implementations and a missing successful ownership grant. Keep the
earlier transfer receipts readable when no transaction metrics exist.

### Guest shell counters during direct clock transfers

Use the same clock workload, source memory, disk transfer, IPC
pressure and retained HTTP download for at least three moves with
shell counters per FP priority. Use nice 0 and +10 only for the
competing FP witness. Require the same witness at both ends,
a stable shell identity, three ordered guest counter records and
the usual guest callback, RAM, FP, storage and dispatch checks.
Reject mismatched trace and receipt, mixed priority groups and
unsupported profiles. Compare the host relay interval and guest
run queue delay separately. Retain missed deadlines, failed moves
and cancellations. No new prerequisite for ordinary transfers.

### ARM diagnostic worker turnover

After the 128 original protected calls and trace overflow, retire the
first worker's authority to submit samples. Require denial of its old
request and a forged successor request, a correctly attributed write
fault on the successor's unmapped page, and suspension by the observer.
The successor must verify a clean 4 KiB page, reject an old epoch,
complete its own call with distinct state and reject replay. Check the
same protocol through direct and FAT firmware boots in QEMU. Recompose
a control with an accidental write grant to the retiring worker and
require the test to detect it without a pass. Preserve both existing
fault controls and starvation. Build a new Pi image, require the new
ordered serial evidence for hardware intake, and keep physical boot
open. This is static PD replacement with broker revocation. It cannot
establish dynamic CSpace reclamation or native cluster membership.

### Direct clock migration without shell counter collection

Exercise the identical direct v7 clock transfer and retained HTTP callback
with the FP witness at nice +10 but without shell CPU sampling. Require
the original process identity and priority before and after migration.
Require three independent cuts, unchanged disk, RAM, clock, FP and TCP
checks, at least one shortened retry and the original exclusive five
second callback limit. Compare against sampled +10 trials. Reject mixed
series even when priority matches, missing profile observations, injected
counters, wrong priority and incompatible backoff. Report missed timing
separately from successful restores. Leave the default unchanged.

### Concurrent qualification events

Use eight synchronized producers on one private Linux local event log.
Require every writer and sequence exactly once in parseable JSON lines,
including embedded quotes and newlines, with each producer's order intact.
Keep sync_data per event. A short write or storage error must fail the
caller. Global timestamps are observations and need not sort by append.

### Direct v7 ownership replay

Before scoring a direct clock transfer, compare exported CPU, FP, device,
interrupt, timer and memory state with receiver readback. Recompute the
ownership identifier from the original receiver image, instance, disk and
guest state. Require one epoch-2 dispatch intent for the same destination
writer between commit and dispatch. Reject one-sided state changes,
coordinated changes on both sides without a new cut, bad counter offsets,
missing image observations on labelled runs, reused or changed dispatch
identity and out-of-order intent. Identify older incomplete evidence
explicitly. Do not award ownership reconstruction from partial receipts.

### Direct v7 retry counts by refusal reason

Compare split and context waits using the direct stop-read clock workload,
nice +10 without shell counters, seven service periods profile and IPC
pressure. Count block-busy and FP-context refusals separately across the
same twelve attempts. Keep virtual timer waits, source resume before
sleep, final cut eligibility and cancellation unchanged. Exercise at
least three fresh migrations and one changed wait. Score the original
exclusive five-second callback limit independently of restore success.
Replay must reject mixed policies, changed delays and missing declarations.
Require an incompatible configuration to fail before cluster launch.

For split with busy-cancel, withhold a live disk write across twelve
refused cuts. Require each source resume, zero wait on the final refusal,
a verified live original guest and disk, cancellation before transfer,
revocation after source exit and no receiver commit or dispatch.

Replay the held failure independently with qualification-check-fp-cancel.
Validate the refusal, resume, wait and quorum sequence, including the
denied stale target grant and release after provider revocation. Require
rejection after deleting a resume, changing a delay, introducing a commit
or changing the outcome of a denied grant.

For a recoverable hold, use busy storage with the same clock and
stop-read profile. Release the blocked operation on the first refusal.
Require a guest resume, durable completion, the full migration checks
and independent verification of both hold and retry sequences. Score
the held series separately from ordinary runs.

### VMM block drain hint during direct clock migration

For the v7 diagnostic, arm a private source generation on a block-busy
refusal. Publish completion only after the response pump observes an idle
device. Observe from the existing file-backed RAM while the guest runs.
Limit waits and reads, never bypass fresh suspension, all export guards
or the original application deadline. Reject stale or malformed generation
observations. Require three real, recoverable held-write transfers, a
persistent hold with twelve refusals and source survival, independent
trace validation and regression of the original split policy. Score timing
and functional correctness separately. Keep all other profiles unchanged.

On invalid observations also exercise the full cancellation path. Require
an explicit failure after cancelling the replica, checking source progress
and releasing the reservation. Inject a missing generation under both
recoverable and permanent holds. A guardian cleanup alone is insufficient.

### Final paused receiver RAM readback

On a direct v7 stop-read clock transfer compare a complete independent
receiver backing scan with the existing QMP dump and frozen source.
Require a paused target, identical validated frame map, exact byte count,
instance token and ordered digest. Corrupt a receiver byte after import
and require rejection before writer grant or dispatch. Run at least three
ordinary attempts each with QMP and backing readback. Preserve failures,
verify ownership and the five-second deadline separately, and reject
mixed or altered histories. Keep QMP as the default.

### Post-fence receiver RAM repair

Before the v7 source exits, sync and independently verify a private
512 MiB copy against the frozen digest. Keep the original direct path
unchanged by default. Exercise a protected clean transfer and three
post-import RAM corruption transfers. After a mismatch require the same
paused and isolated receiver, live staged ownership and both fences for
the exact cut. Permit one full rewrite from the pinned copy only. Check
the boot map, read the entire result through QMP and the receiver
backing, revalidate state and fencing and require normal admission,
writer exclusivity and guest continuity. Reject an invalid rescue copy
and repeated corruption without commit or activation. Replay events and
ownership, record the original deadline and separate recovery from
ordinary transfers. No host or controller survival claim.

### Receiver process loss after import

On Linux direct v7, kill the imported receiver after source exit and
before commitment. Require a reaped QEMU and storage provider, an
unconnected NIC, a denied old writer and staged ownership of the exact
cut. Boot one fresh receiver and provider only after teardown. Verify
the frozen disk and rescue RAM, restore into the new boot map and
repeat CPU, device, time, FP and full QMP and backing checks. Recheck
the fence before activation. Exercise three transfers and invalid RAM
and disk copies. Require rejection without commitment on damaged inputs,
independent ownership replay and separate scoring of the unchanged
callback deadline. This is a local receiver failure only.

### Reserved replacement on the direct v7 path

Before starting an additional receiver reserve a third 2048 MiB slot.
Exercise real contention, stale release and slot readback after release.
Prove both paused boards and providers are distinct and the source is
running before suspension. After losing the imported primary require
its exit and its provider's exit, both fences including slot ownership,
revalidation of the same admitted spare, original RAM and volume pins,
fresh import, exclusive writer grant and guest continuity. Run three
replacements with the original deadline. Kill the spare as well in a
separate trial and require staged ownership, no activation and no third
attempt. Regress cold replacement and reject altered admission histories.

### Parallel staging and verification on the reserved receiver

Keep the v7 replacement workload, slot and fence checks and five-second
application deadline. Require measured overlap for RAM and disk staging
and for independent QMP and file readback in three trials. Both reads
must match each other and the admitted digest. Change one spare RAM
byte before final scans and require rejection, no dispatch and staged
ownership. Reject absent or inconsistent durations, a substituted
stage PID and mixing serial and parallel histories.

### Post-flush UEFI disk body verification

Before replacing the 4096-byte enrollment page, reread the entire
flushed disk body and compare all records and implicit zero regions.
Inject a real QEMU read error in the gap after the primary GPT, armed
only after writing begins. Require one failed read, no failed writes,
the original enrollment page, refusal on restart and an unchanged
partial disk. Regress both architectures, internal disk sentinels,
all earlier fault cases, exact installed hashes and diagnostic boots.
Use private regular files exclusively. Keep this automatic writer off
physical machines.

### UEFI flush failures at both commit boundaries

Use disposable virtio disks and inject a backend flush error at the
first and second EFI flush separately. Require an observed failed flush,
no ordinary read or write errors, no commit message, and different
handling of retained enrollment versus a possibly visible boot header.
On a fresh firmware launch require no further writes and an unchanged
image in each case. Regress USB and virtio on the sized and fixed
diagnostics. Do not infer physical durability from firmware success.

On successful writes require another header read after the last flush.
Report readback success with persistence unverified. Reject the earlier
unqualified commit message on every path. Repeat both fault points on
both firmware architectures and compare the retries and read counters.
Inject a sector-zero read failure after both successful flushes.
Require explicit uncertainty, one failed read, zero failed flushes,
two completed flushes and the same write-free retry behavior.

### ARM diagnostic audit authority

Use an isolated collector with only one protected call channel. Record
ordered, bounded observer metadata for IPC outcomes, scheduling stop and
fault-driven retirement. Never export register contents, caller payloads
or a writable trace mapping. Exercise overflow with the collector absent
from execution until the successor finishes. Require exact loss and the
last 16 outcomes, including denials and epoch turnover. Deny both tenants
a valid trace read, refuse collector mutations, malformed reads, expired
and future cursors. Redirect the collector to a channel with no grant
and require explicit rejection after successor progress. Regress existing
fault probes and both QEMU boot paths. Build the Pi disk offline.

### Observer audit cost on virt

Build a separate QEMU-only control. After real fault stops and spinner
suspension, compare 12 alternating pairs of equal worker SWAP batches
over protected calls in one boot. Require exact slot values, call counts
and observer record counts. Report elapsed virtual counter ticks per
batch with frequency and signed median paired difference. Treat TCG
measurements as descriptive, with no hardware latency inference.

The preliminary EL0 counter read faulted before returning a value.
Use host monotonic timestamps at the serial batch boundaries instead.
Reject coalesced boundaries and retain raw pairs. Do not widen the
counter permissions or put the benchmark into a deployable image.

### Storage service death before receiver retirement

On a staged v7 cut with a reserved spare, require a real withheld write,
SIGKILL and reap the primary NBD service while the imported QEMU board
is still paused. Force a new read through its actual block frontend.
Require a fresh I/O failure, unchanged disk and a live paused board
before retiring the board. Require the same quorum fences, copy checks,
independent spare readbacks and writer revocation as parallel recovery.
Repeat three times, replay the sequence including provider order, and
measure the existing application deadline separately. Losing the spare
too must leave ownership staged without grant or dispatch.

### Concurrent rescue copy at the frozen source

Keep the storage-first fault and five-second limit. With the source
paused, concurrently read its pinned backing for the final dirty-page
sweep and the independently hashed and reread rescue copy. Join both
before source retirement. Require identical guest-order RAM digests,
the same frame list, post-join paused status and positive measured
overlap in three fresh trials. Reject mixed serial and overlap series
and inconsistent durations. Flip the last rescue byte in a private
control and require refusal before source retirement or dispatch.

For the double loss case, provide an independent Make replay command
that requires the unsuccessful run status, exact QEMU denial and read
error, ordered provider and VM exits, both failed rollback attempts,
linearizable staged checks and clean teardown. Reject omitted evidence,
changed actor IDs, a successful rollback or any activation event.

In successful storage-first replay require strictly advancing controller
markers from source storage revocation through callback. Publish adjacent
intervals and check their sum against the complete marker window. Keep
the separate application timer as the sole deadline authority. Reject
missing or reversed times and do not combine storage-first profiles.

Use the clock trial's relay observations to reconcile the resumed
download, covering ACK, FIN and callback connection. Require the exact
sum of the three download tail intervals, dispatch before submission,
callback between request and reply and matching result and event
fields. Retain only aggregate intervals in public excerpts. Reject
missing relay observations or impossible ordering.

Run the same direct v7 clock workload three times with compare mode and
no injected loss. Verify both receiver memory checks and replay ownership
under the same five-second limit. Report this control separately from
recovery trials, including timing failures.

### Parallel final RAM verification on planned migration

Preserve the no-fault v7 clock workload, original ownership sequence,
stopped receiver and full source, QMP and backing digest checks. Read
through QMP and the validated frame map concurrently without a spare.
Require two positive read durations, a consistent enclosing interval
and positive overlap. Keep the five-second application deadline and
compare three fresh trials to the serial control. Flip the last byte
before either reader starts and require matching reads that disagree
with the pinned source, rejected write, staged ownership and receiver
exit. Reject mixed spare, serial or missing timing evidence.

### Atomic owner readback

After the refused reverse transition, require one read-only etcd
transaction matching owner, cooldown and transition audit at one
snapshot. Require exact key/value pairs, a common modification
revision, durable owner and audit, and a positive cooldown lease
with at least 300 seconds remaining. Permit bounded transport retries
only for this read. Reject malformed or inconsistent replies. Exercise
the production lab client credentials against the private three-member
cluster and the planned guest migration. Keep the strict deadline.

In a separate disposable quorum, verify the real reservation commit,
then update an unrelated key. Require the original common modification
revision to survive a newer store snapshot. Rewrite only the audit
value to itself at a different revision. Reject this split, an audit
bound to the lease, a wrong predecessor, an unleased cooldown and a
different owner. Require the specific validation error in every case.

### Lost quorum during post-commit readback

Kill the decision worker after its successful owner change. Deny reversal,
then isolate the remaining controller endpoint from its last available
voter. Require all three normal snapshot attempts to terminate with a
quorum timeout and zero reply bytes. Reject any other error as evidence
of the fault. While still partitioned require a paused receiver, idle
private network and unchanged target disk. Resume the peer even on a
failed assertion. Before permitting a replacement, require a fresh
successful ownership snapshot, unchanged owner revision, correct audit
and cooldown, and absence of an activation claim. Require one winner
between two replacements, duplicate and wrong-cut refusal, guest progress,
disk and network continuity and clean teardown. Retain restart and
lost-permit regression results. Count the outage against downtime.

Require the replacement's claim transaction itself to compare the
verified modification revision of owner, cooldown and audit. A worker
without a verified revision must never claim. Send a stale revision
with the correct cut before racing the valid workers, require rejection,
and ensure no owner rewrite occurred. Reject zero or out-of-range
revisions and inconsistent operation types before launching etcdctl.

In three new private stores, rewrite exactly one of owner, cooldown
or audit after successful readback. Retain value and lease. Verify
each changed modification revision directly. Require the original
verified revision with the correct cut to lose each claim, no activation
record, and no candidate grant. No caller-supplied endpoints or stores.

### Ambiguous activation claim

Keep the existing deterministic process death after claim separate
from an actual claim attempted against a minority. For the latter
require a timeout with no reply, restore the quorum, and atomically
retire any unused slot. Require exactly one immutable, unleased record
for the original cut, either the timed-out worker's PID or an explicit
retirement. Reject stale owner, wrong claimant and duplicate claims.
Neither outcome authorizes dispatch. Verify zero running writers,
unchanged disks, disconnected network, reaped receiver and source
rollback refusal.

Also force the vacant-slot branch independently of timing. In a fourth
disposable quorum refuse retirement for the wrong digest and stale
revision, consume the empty slot once, refuse a second retirement, then
deny a correct late claimant. Validate the durable retirement record.

### Supervisor loss with a consumed activation slot

Use real two- and three-board ARM warm transfers, a private switch,
and a separate three-member mTLS store. After promotion and before
linking the paused destination, either kill the claimant after its
durable write or retire the empty slot. Require a denied duplicate.
Stop and kill the board supervisor. Reap its children. Require fresh
reconciliation processes to refuse cleanup while a PID, reachable
switch, disk lock, minority, stale claim revision or wrong disposition
prevents reliable fencing. Verify the cut and single durable activation
record in the same transaction that releases ownership and reservations.
Preserve the consumed record, bind a durable audit entry to its revision,
and reject replay after release. No new launch or recovery authorization
follows. Retain ordinary committed-phase regression coverage.

For each consumed disposition, also present the ordinary committed
phase without the claim proof. It must not bypass the guard. With
three slots, kill the cleanup process after the release transaction
commits and before its reply. Require no reply, durable audit at the
same revision, replay refusal, no owner or slot and no guest restart.

### Custodian loss before releasing a consumed slot

In the existing Linux supervisor harness, stop the original custodian
after board death and durable publication but before reservation release.
The outer test keeps only the voter processes and scratch lifetime, mTLS
administration and observation. Require real QEMU, a killed claimant or
retired slot, process and switch death, both disk identities and hashes,
a synced inventory anchored to the workload in etcd and a new principal.
Refuse live takeover, corrupted inventory, altered volume, substituted
source inode, lost quorum, stale authority and replay. Deny the replacement
write access to activation and inventory. Preserve the activation and
bind the takeover and release audits to the inventory in one transaction.
Exercise two and three slots, including lost release reply. Revoke the
replacement. No writer may restart. Regress ordinary supervisor cleanup
and existing cold takeover independently.

### Custodian loss with a live board and no publisher inventory

Stop the custodian while the stopped board supervisor, paused target
and switch remain its descendants. Use the surviving Linux subreaper
to observe their actual parentage, process state and disk descriptors.
Record disk identity and content while the guest is paused. Require
the normal inventory to be absent. Bind an independent witness digest
in the quorum. Deny both controller and replacement write authority
over that key. Refuse release without authenticated evidence and
while custody is live. Kill only the custodian, require SIGKILL wait
statuses for all adopted descendants and verify identical media under
exclusive locks before releasing. Preserve consumed activation, reject
damaged evidence, stale revisions, minority, lost-reply replay and
an altered disk. Validate claimed and retired slots with two and three
reservations and repeat ordinary published recovery.

Repeat with no quorum anchor at the moment of custodian death. Keep
the independent digest in the surviving observer, validate it against
the synced file and withhold release until after reaping the descendants.
Require an unauthenticated-inventory refusal with the whole tree gone,
deny attempts to substitute ordinary custody for witnessed custody, and
compare the exact selected key and absence of the alternate at release.

### ARM observer under collector pressure

In a QEMU-only Microkit composition raise the audit reader above both
tenants. Require synchronous polling of the last event, observation of
the first successful worker sample before its eviction, complete turnover,
exact retained records and loss count, and completion within five host
seconds at 1 ms per 10 ms. With the reader budget raised to 10 ms per
10 ms require repeated completed PPC batches spanning two seconds with no
worker entry or pass. Keep both variants off the boot media.

### Dedicated portable disk runner

From an extracted archive with no checkout, verify the runner rejects
unrelated developer commands, unsupported suites, wrong disk identity
(even with caller-supplied matching digest), absent lab mode and
unapproved guest profile queries before launching a scenario. Require
all four installed suites plus recovery after supervisor loss, matching
runner digests and guardian cleanup. Retain the desktop artifact and
two ARM virt profiles under independent digest checks. This change
limits command selection within a trusted Linux account.

### Voter port allocation

Force two actual TCP listeners on different Linux loopback addresses to
receive the same numeric port. The allocator must retain the first,
retry the second, return six distinct ports in transport order and
release all reservations on failure. Bound retries. Keep the gateway
EACCES requirement. Rebuild the extracted kit and require boot-disk
corruption to reach post-supervisor verification, refuse replacement,
and reap the seven children. Check all six recorded voter ports in each
successful run.

Require the identical six-port invariant before reopening persisted
members. Reject the observed duplicate across distinct IPs before
starting any member. Keep original endpoints on valid recovery.

### Soak console timing

Retain the first 900-second-budget failure and all complete cycle pairs.
For a new independent run report prompt time, remaining console budget,
probe window and completion time. Keep the profile's 180 second cap
for the Ubuntu probe, the original 1800 second process limit, all
network, console and transfer markers, and the full 24-hour duration.
Do not retry a failed command or join elapsed time across runs.

### Cold restart after witnessed activation loss

Enable only with witnessed custody, a paused target and a claimed or
retired activation. Require removal and reaping of the old tree, the
original takeover audit and release, revoked prior writers, intact
boot manifest and two equal exclusively locked volumes. Require an
independent expected sector image. A separate principal must atomically
claim an empty owner at a new revision. Refuse stale audit revisions,
conflicting media and any replay. Keep the original activation immutable.
Boot a new Buildroot guest on a private copy, check durable records,
a new sector and fresh networking. Require verified shutdown before
conditional release and revoke the temporary grant. No RAM continuation
or ongoing service claim. Run both slot counts and both dispositions,
preserve the cleanup-only control and inject changed media.

Repeat boot-manifest tampering after admission and before loading.
Require the new owner to remain reserved, the temporary role revoked
and no cold board launched. The parser must validate the exact bytes
it consumes against the pre-loss pin.

### Durable cold service after witnessed loss

Before granting a cold owner, reserve a new private volume exclusively.
Require the exact recovered disk and checked boot pair to survive scratch
cleanup. Bind the manifest pin to the conditional stop record. Until stop,
role revocation and verification, refuse an independent reader even with
the correct pin. Interrupt before stop and demonstrate that refusal after
lock release. On success restart in a separate process, read the recovered
sector and record stream inside Buildroot, verify fresh HTTP and a single
generation-sector change, then refuse the old pin. Reject modified media
before launch. Retain the existing disposable recovery profile.

### Reconcile a witnessed cold publication

Kill the controller after verified stop and revocation but before opening
the root. Require a new process to authenticate the original root against
a separately protected durable decision and recheck the complete first
generation before returning a usable pin. A normal reader must fail
while pending. Refuse missing decisions, substituted roots, malformed
records and changed disk bytes without clearing the gate. Require no
guest dispatch during reconciliation. A lost reconciliation reply must
be retryable at generation one. Require guest readback in another process
and reject reconciliation once the disk advances.

### Stop worker loss before durable local decision

Require the observer to retain exclusive custody across a separate
stop worker's death. Withhold the transaction result, kill and reap
that worker and revoke its credential. Publish no local decision
unless one linearizable quorum transaction confirms the original
start and the exact stop pin at their expected revisions with no
owner or spare reservation. Exercise death before sending and a
committed incorrect pin. Neither may produce a usable decision.
Kill the observer after the verified decision, reopen through
reconciliation and verify the records inside a new guest. The
cleanup guardian must retain its existing privilege boundary.

### SD controller check before raw pair publication

Add a paired export that runs the complete existing desktop and ARM
reader checks, then uses the Pi disk's own U-Boot over the QEMU
raspi4b SD controller. Require the complete current Pi payload and
its firmware digest success before explicit board refusal. Keep
the installed capacity and partition table intact. Isolate any
power-of-two capacity adjustment in a private overlay, check the
reported size and block counters, and compare the entire backing
file again before publishing either disk. Reject an untrusted DTB,
unpaired profiles and missing pins. No Pi 5 execution claim.

### Managed disk release after recovery

Boot installed PC99 and ARM virt media in QEMU. Both a lost gateway reply
and a killed supervisor must permit a fresh Linux guest to read its parent's
record and publish its own verified disk exactly once. Require one etcd
revision for the parent release and disk, another for child issuance and
attachment. Compare those revisions and exact identities through release.
After guest I/O and fencing, change a digest or delete and reinsert an
identical attachment. Require failed publication, original slot and claim
still held, no new disk or release, explicit failure and clean teardown.

### Supervisor loss at installed disk publication

[Issue 436](https://github.com/jordanhubbard/agentos/issues/436).
Sync the same recovery intent before either cut. Kill the supervisor
before sending the release or after its client exits without reading
the reply. Require both ARM processes already reaped and revoked, five
other children reaped, the same three voter identities at a higher
term, old credential rejection, verified boot media and full guest disk
readback. Infer publication from quorum state alone. Permit a conditional
retry only for the original held claim. Require one co-written disk and
release, a denied replay, and a cold replacement reading the old record.
Recreating the claim with the same value or changing the committed disk
pin must prevent replacement. Rerun the earlier seven-child restore case.

### Release transaction interrupted at the leader

[Issue 437](https://github.com/jordanhubbard/agentos/issues/437).
For installed disk recovery stop both private etcd followers, confirm
their stopped state and submit the actual release to the elected leader.
Require one additional started KV Txn, unchanged handled count, one
pending proposal and a live client before supervisor SIGKILL. Match
the client and five other adopted PIDs. Require the same voters at a
higher term than the interrupted leader. Use the reopened quorum alone
to choose conditional publication or validate an existing release.
Require a denied replay, no second writer, verified inherited record,
unchanged parent and a three-record replacement disk. Repeat across
three independent elections. Recheck pre-send, lost reply and both
conflict paths. Keep all faults within the private QEMU lab.

### USB transport admission for diagnostic installation

[Issue 438](https://github.com/jordanhubbard/agentos/issues/438).
The exported writer must require a whole USB target in addition to
enrollment, geometry and blank-body checks. Require a supported
single-instance device path and reject malformed paths. Boot the
exported writer on OVMF and AAVMF. Present correctly enrolled blank
SATA and NVMe targets under Q35 and virtio-blk under both firmware
profiles. Expect explicit transport refusal, zero writes and unchanged
disks. Verify both diagnostic outputs over USB with full readback and
the existing boot checks. Retain the virtio-only error injection
matrix on a separate private test build. Never export that build.
Use only temporary QEMU files. No physical write or deployment.

### Diagnostic writer display without serial

Use the same dual-architecture EFI writer for serial and display runs.
On x86 Q35 with EPYC-Milan-v2, OVMF, 1920×1080 VGA and no serial
port, require an enrolled SATA refusal with zero writes and unchanged
digest. Then require a USB PC99 readback message with explicit
persistence warning, positive writes and the pinned whole-disk digest.
Compare independently reviewed full frames at least eight seconds apart
while running. Observe firmware shutdown within 420 seconds, check the
boot device and internal sentinels and retain the serial fault matrix.
Require both reduced and desktop capacities. Physical panel readability,
firmware behavior and power-loss recovery need separate evidence.

### Fresh UEFI disk check

Require a pinned full desktop kit and a separate verifier image. Close
the writer QEMU process before opening each disk under fresh firmware.
Check PC99 on x86 OVMF and Pi 5B media on Arm AAVMF. Require full
read coverage on successful verification, including zero gaps. Check
an additional PC99 boot without a UART using two matching VGA frames
eight seconds apart. Require zero writes even on writable targets.
Reject SATA and multiple candidates. Flip a bit independently in the
header, a sparse gap and the last PC99 byte. Require distinct header
and body failures and a full scan for the last-byte case. Require both
host hashes to match their pins before, after and following reversal of
the injected errors. Never infer physical persistence from this test.

### Local Arm execution admission

Use Microkit debug on a single emulated Cortex-A57. Require all markers
in order exactly once within five seconds on both direct and verified
FAT boots. Check empty startup, malformed and wide child ID refusal,
controller-only access, three advancing samples from a busy first worker,
a second admission refused at capacity, wrong epoch and wrong owner
evictions rejected, suspension before handoff and permanent retirement.
Require the second child to fault on a write to the first page, then
4096 status replies with no owner, two retired workers and unchanged
progress. A QEMU-only build omitting the initial second suspension must
expose premature execution before any resume. Reject outstanding reply
warnings. Retain the three missing or corrupt FAT controls. Build the
Pi 5B image separately and compare its FAT files without executing it.

### Arm admission under IPC load

Extend local Arm admission with two passive private services. Before
dispatch require both passive transitions and the reviewed CNode layout
on QEMU and Pi builds. Verify one-word replacement and malformed input
without slot mutation. Require 4096 completed denials under continuous
load before eviction. Compare a service counter with the worker count,
allowing three preflight refusals and at most one additional request
counted by the service before suspension. Require both counters to stay
fixed through successor execution and 4096 subsequent snapshots.

Route a worker directly to the manager in a separate QEMU image. The
CNode comparison and private IPC probe must both detect the change.
Exercise worker cross-write, a raw status call through its fault slot,
and a passive service fault during a call after 4096 completed replies.
Use unchanged manager and second-worker binaries. Require the first
pair to retire without returning to the injection site, a fresh second
service, successful successor admission, then a fault on the attempted
cross-write. Keep all controls off the ordinary FAT images. Require
each direct and FAT scenario to finish within five seconds of host
launch through marker observation under TCG. No hard deadline follows.

### Private Arm management UART

[Issue 444](https://github.com/jordanhubbard/agentos/issues/444)
requires direct and verified FAT boots of the QEMU virt admission image.
Review the CNodes and secondary UART frame. Before START, require idle
status and zero counters. Reject corrupt, reordered, repeated, unknown
worker, stale generation, occupied and retired requests. Hold the last
byte of START for 100 ms and check the serial log for premature resume.
Require at least 4096 publications and observable progress before eviction.
Check the stopped counts through successor fault and queue wrap. Exhaust
all 255 sequence values with no rollover. On a separate boot hold worker
one active until 255, refuse another start and stale stop, then require a
successful final stop and reject replay. Bound each I/O wait to three
seconds and the command loop to 60 seconds per boot. Require QMP exit.

### Arm execution under quorum

[Issue 445](https://github.com/jordanhubbard/agentos/issues/445)
requires digest rejection before QEMU launch, an isolated three-voter
mTLS store, denied cross-role access, and a compare-and-swap decision
bound to the image, slot and worker generation. Refuse a stale proposal,
duplicate and competing decision. Require a zero-work observation before
activation, progress above 4096, and a stopped pair before releasing
the slot. With two voters killed require a terminal decision timeout,
no second launch, unchanged counters and QMP exit.

### Arm authority cleanup

[Issue 446](https://github.com/jordanhubbard/agentos/issues/446)
requires a Linux guardian. Pin three voters and one live Arm QEMU,
observe worker publications, kill the inner supervisor before eviction
and require a failed inner result. The guardian must reap the pinned
children and remove keys and sockets within 25 seconds. Preserve the
serial evidence, unrelated process and sibling file.

### Arm grant reconciliation

[Issue 447](https://github.com/jordanhubbard/agentos/issues/447)
requires two independent trials with worker one retired and the
successor still stopped. Discard a real transaction reply unread after
client success in one and require a minority timeout in the other.
Kill and reap all remaining voters. Restart the original three stores,
compare cluster and member IDs and require a higher term. Reconcile
by store state with no dependency on fault type. Never reissue an
already claimed dispatch. Require a fresh proposal after cancellation,
reject the original transaction and a duplicate claim, verify the
unchanged counters before START and observe exactly one successor.
Do not recover an uncertain UART write.

A third trial must discard the dispatch claim reply before any UART
write, restart all voters, confirm the durable claim, refuse another
dispatch and end the boot with worker two still stopped.

The timeout may resolve either way. Independently interrupt after
proposal and before submission, then restore the old proposal after
cancellation and submit the delayed transaction. Require rejection
before accepting a fresh proposal. After every restart verify the Arm
principal cannot forge or delete issuance, cancellation or claims.

### Cold Arm replacement after transport loss

[Issue 448](https://github.com/jordanhubbard/agentos/issues/448) requires
three fresh labs. Disconnect after seven START bytes, after one reply
byte to a complete START and after one reply byte to STOP under load.
Verify the serial outcomes independently. Restart all voters and refuse
duplicate dispatch. While QEMU is confirmed paused require both exit
publication and replacement admission to fail. Wait for that exact
child to exit before recording a fence. A fresh boot must observe
zero counters. Reject stale proposals, stale release and double claims,
then demonstrate at least 4096 IPC publications and stop the replacement.
Require the Linux guardian to leave no scratch or descendants.

A fourth run must kill an active QEMU after at least 4096 publications.
Refuse takeover until exit is published, require a SIGKILL wait status
and discard the exit transaction response before parsing. Require a
quorum read transaction confirming the exact fence before replacement.

### Portable Arm worker media

[Issue 449](https://github.com/jordanhubbard/agentos/issues/449)
requires a single Linux x86-64 archive with PC99, both original Arm
profiles and the admission FAT disk and U-Boot pair. Verify both media
files against compiled pins before launching a lab. Reject alternate
images, corrupt loader or disk, symlinks and unsupported commands.
Run all four admission suites from a clean extraction with no checkout
or compiler on PATH. Require U-Boot verification before every worker
boot, guardian cleanup and an existing two-architecture disk regression.
The original four cluster commands retain their existing identity
requirements. No physical installation or guest migration claim.

### HP and Pi admission media

Build both survivors and the Pi admission workload from source. Require
the Full HD HP witness and the Arm worker isolation checks before export.
Pin the Pi disk, FAT, reader, loader, payload and length together. Reject
mixed profiles. Require every payload sector read, zero SD writes and a
wrong-board halt under raspi4b for both guarded profiles. Keep earlier
unguarded media ineligible. Physical execution remains a separate gate.

### Consecutive Arm crash recovery

Kill the first replacement after it has independently progressed.
Require a second full restart of the same three voters with another
increase in term. Neither missing transport nor unpublished process
death authorizes takeover. Require a fresh grant bound to the third
child, rejection of earlier dispatch and exit replay, clean initial
counters, at least 4096 replies, stable stop and retirement. Require
the original UART cuts and voter regressions to remain green.

### Arm operator process death

Use separate operator and custodian processes. Kill the operator after
grant consumption before START, then in a separate trial after over
4095 replies. Require the exact SIGKILL status, a still running QEMU
child, paused takeover refusal, verified child exit, fresh dispatch,
clean progress and stable retirement. Check both source serial outcomes
and both direct and FAT boot paths. Rerun the consecutive crash cases.

### Recovered RAM at the ownership boundary

After recovery ownership commits and the disk passes its final host
check, require the paused receiver to retain its original distributor
and ordered frame map in clock-checked state 7. Hash the resident
512 MiB in guest order before permitting the recovered storage writer.
Reject a swapped pair of valid frame addresses and a bit flip in the
last byte of guest RAM. Neither damaged trial may admit a recovery
writer, issue recovery activation intent or reconnect the switch.
Require normal retained TCP and guest journal checks across controller
failure with the guard active. Retain failures and cleanup receipts.

### Recovery register readback after ownership commit

For #456, require a second v7 VMM export after the recovery commit
with no guest workload execution and no writer grant. Compare the
suspended CPU with translated CNTVOFF, vector bank, devices and
interrupts to the verified import, then rescan RAM. Require intact
direct and file-backed cases to resume the original workload over
TCP. Change CNTV_CVAL through seL4 in a negative run and require a
register mismatch, paused receiver, idle NIC, denied provider write,
no dispatch and complete disposable cleanup.

### Timed recovery readback

For #457, compare the original QMP dump and direct backing digest of
the same stopped v7 replacement after import for file and direct staging.
Require the full 512 MiB digest, token, map, unchanged export and
post-commit checks. Keep the five corruption and intact matrix cases.
Measure loss through application callback with a common granted fault,
prebooted third slot, seven short service periods, native IPC and
continuous writes. Require preserved TCP, FP, journal and complete
cleanup. Evaluate the strict five-second deadline separately across
repeated fresh runs. Preserve misses and source cancellations.

For the optional seven-vmm experiment require the original guest
25000/100000 reservation, a primary VMM 2500/10000 reservation with
a larger refill list, the same seven service bindings and a unique
post-bind diagnostic. Reject missing, repeated or inconsistent evidence.
Keep the baseline period unchanged. Evaluate full guest progress,
readback equivalence and native IPC pressure before interpreting timing.

Overlap only private file staging and retirement after all prior
children are reaped and exclusive disk custody is confirmed. Keep the
original file and RAM digest checks, bind staged data to the exact pin,
cut, image, instance and slot and join both operations on failure.
No writer or guest execution is authorized by the staging result.
Require a recorded overlap interval and rejection of a bad manifest
even if the retirement branch succeeded.

For the optional pipelined RAM copy, allow at most two owned 2 MiB
buffers. Hash exactly the bytes written, in guest frame order. Join
the consumer even on short input, excess data, wrong digest or write
failure. Retain all subsequent scans. Reject mixed copy profiles in
the deadline gate. Repeat fresh complete matrices under the same
schedule and load, retaining all misses.

### Source IRQ retries (#458)

Compare two fresh full retained-flow recovery matrices using spread
retries with the fixed schedule. Keep the 12 suspension limit and require
an empty GIC list, verified FP state and successful export. Measure first
request to final suspension separately from callback time. Report IRQ
samples only on completed v7 probes. Force withholding through attempt
12 and require source progress, no publication or fence, storage
revocation, slot release and cleanup. Preserve incomplete attempts.

### Guest timer pressure (#458)

Exercise repeated AArch64 Linux timer wakeups without kernel or device
changes. Count completed sleeps in a bounded per-instance file and verify
the original child makes progress on both sides of an intact recovery.
Keep the independent FP digest, writes, native IPC and TCP flow. Separate
timer and ordinary replay. Compare fixed and spread waits under the same
load. Count occupied samples, elapsed capture time and complete failures.
Preserve cancellations. Do not infer interrupt delivery from sleeps alone.

### Retained FIN acknowledgment loss (#459)

In the private direct recovery link suppress exactly one empty server
ACK covering the client FIN. Require an identical FIN sequence, covering
ACK, same tuple and a later matching server acknowledgment before the
callback SYN. Reject a new download, replayed data, reset, changed port,
unmatched ACK or inconsistent order. Check rollover and fragmentation.
Keep sequence numbers and client ports private. Require ordinary TCP,
FP, disk, native IPC and authority evidence, and exclude this single
fault trial from the deadline matrix.

### Observed timer maintenance before retry (#458)

In the QEMU v7 source VMM publish a private per-refusal generation
outside the transfer state. Advance it only after successful handling
of an IRQ 27 maintenance event. In the opt-in observer require one
bounded wait after each completed context or timer refusal and before
the next suspend request. Timeout only permits another ordinary probe.
Reject stale, missing, malformed or out-of-order evidence. Never grant
authority or clear a guest interrupt using this signal.

Compare two complete observed and fixed matrices with the same
250 µs Linux workload, native IPC and recovery profile. Preserve
per-attempt refusals, wait durations, completions, timeout counts,
capture spans and application intervals. Keep all integrity checks
and the 12-attempt limit. Require a real observed maintenance event
before claiming the signal worked. Keep effectiveness separate.

### Console level during source capture (#458)

Exercise the production in-flight MMIO predicate and acknowledgment
callback with a completion between device ACK and GIC EOI. Preserve
all status bits, deliver one reassertion after EOI and none after a
cleared level. Preserve the legacy path for transports without an
in-flight predicate. Count coalesced console completions only as a
source diagnostic. Require a nonzero count under real QEMU console
traffic before attributing coverage. Repeat fixed and EOI matrices,
including corruption cases and ordinary guest console regressions.

### One-command admission archive (#461)

In a private Linux checkout, pass only the reviewed archive to Make.
Require its pinned length and SHA-256 before starting tar. Reject a
same-length mutation, symlink or competing kit selector without
extracting or publishing. Use the embedded SD test DTB and enrolled
manifest. Require the desktop display witness, Pi payload readback,
SD wrong-board refusal with zero writes, both published disk digests
matching the independently recorded values and clean guardian exit.
Never open a physical target. Recheck existing directory-based export.

### Replay of the 24-hour mixed workload (#460)

Require a clean named revision, a complete parent result and at least
86400 seconds of ordered mixed/transfer pairs. Check the 1200 s guest
profile, native network assertion, distinct logs and workload IDs,
matching sibling handoff results, source fence, transfer, guest shell
and time, HTTP digest, volatile writes and guardian cleanup. A prefix
may provide statistics but must never return success. Reject reordered,
missing or repeated pairs, short histories, altered payloads and cleanup
failures. Retain failed controls. Check live process state separately.

For each completed pair, also require the mixed run's individual
authenticated SSH assertions, ordered NIC and ping exchanges, matching
forwarded port, native workload proofs, unique timing record and exact
serial capture. Check timing status, duration, clean source revision
and stable image, guest and QEMU configuration hashes. Reject swapped,
missing, redirected and inconsistent evidence using disposable copies.
Recheck both live prefixes without altering the running workspaces.

### Admission archive in the portable cluster lab (#462)

Build separate legacy and admission runners with disjoint desktop pins.
A new private extraction outside the source tree must expand the
reviewed HP and Pi disks, verify both hashes and the wrong-board stop,
then use that same desktop in duplicate membership and managed guest
trials with the Arm virt peer. Require guardian cleanup. Reject
altered archive bytes, legacy identity, alternate export and generic
rehearsal in the old binary. Never run the Pi disk as a virt peer.

### Guest monotonic clock across supervised recovery (#463)

Use the retained flow and timer pressure on file-backed v7 pre-copy
with independent guest clock sampling. Require exactly one initial
256-sample snapshot before suspension. For direct and file recovery
require the same origin, zero backward readings, advancing timestamps
and counters, consistent maximum gaps, continued timer progress and
successful vector verification. Check committed corruption cases have
no completion. Reject missing, mixed, duplicate and inconsistent
records in replay. Keep all original application deadline and storage
checks. A sample gap includes scheduling effects.

After the two rapid-sampling matrices exhausted on different cases,
compare a separate 65536-iteration EL0 delay profile with the original
8192 iterations. Preserve the 250 µs timer, all integrity thresholds and
the 12 attempts. Never pool the two profiles. Require two complete
same-profile matrices before qualifying deadline replay.

### Clocked supervised recovery under guest page pressure (#464)

Compare the retained-flow v7 timer workload with an opt-in 16 MiB
page writer in the timer process. Every successful sleep must complete
one tagged generation. Require independently observed advancement of
all 4096 page indices during the running refresh under an 8192-page
ceiling. Validate prior tags, index and generation before replacement
and check the final generation before successful exit. Verify the
original timer PID and advancing counts on the destination, clock,
vector bank, TCP download, application callback, storage and ownership
checks for direct and file recovery. Reject missing pressure, mixed
profiles and damaged state. Record exhaustion and all deadline misses.

### Guest callback scheduling with page pressure (#465)

Retain the concurrent baseline and run one serial matrix. Change
only the Linux FP witness scheduling to nice +10 for two concurrent
matrices. Require verified priority at arm and completion. Keep
the writer and all #464 checks unchanged. Reject mixed priorities.
Report the dispatch-to-callback window separately. Require all four
intact callbacks under five seconds before accepting the pair.

If the FP-only pair misses, test both guest load processes at nice
+10. Check timer priority in /proc at source and destination. Keep
the sleep, page, clock and progress requirements. Distinguish these
trials in replay and retain results for every priority policy.

### Host placement under guest page pressure (#465)

Test two concurrent 250us-pages matrices on disjoint host CPU sets,
one logical CPU per high-frequency physical core. Keep guest priority,
all existing recovery checks and the strict five-second limit. Record
the receiver CPU mask and bracketed host CPU and run queue deltas,
and measure the guest shell separately. Retain failed trials. Require
the two complete matrices to pass replay before claiming a timing
result. Host affinity cannot establish isolation or a worst-case bound.

### Receiver vCPU refill capacity (#465)

In the QEMU ARM execute-import profile only, retain the seven-vmm
service reservations, guest priority 150 and 25000/100000 µs budget.
Allocate a 1024-byte guest scheduling context from its existing pool
and request 56 extra refills. Check configuration and reject missing
or inconsistent serial evidence. Require two concurrent full page
matrices, CPU samples, fault refusals and the unchanged five-second
deadline. Compare with the default-capacity controls. Run make gate
on the default build. No default or physical platform change.

### Planned live transfer under simultaneous load (#466)

Use two separate AArch64 seL4 boards in QEMU with a running Buildroot
guest and prebooted destination. Start the transfer clock before
online disk replication and stop it on the application receipt.
Report receiver setup separately. Require running storage and RAM
passes, 4096 advancing pages within 8192 refreshed, the same timer
process progressing on the receiver, zero observed clock regressions,
retained TCP, verified disk writes, denied concurrent ownership and
independent final RAM checks. Require three distinct successful cuts,
retry coverage, less than five seconds for the final stop through
dispatch and for the callback from the first cut request, and less
than 60 seconds for the transfer. Retain every miss. Check damaged
state, nonconvergence and interrupted ownership separately. This
local test cannot qualify the physical network or cross-ISA moves.

### Dedicated SSH management environment (#467)

Boot a diskless management VM with a fresh host identity, one operator
public key, loopback-only SSH ingress and no network route to a tenant.
Require a real UID 0 interactive shell, writable private RAM, a pinned
host key and a live console from a separate target. Reject an unrelated
key, a changed host identity and new sessions after key removal.
Bound capture, preserve authentication diagnostics and power down the
management environment between roles. Exercise the real EFI writer on
a new disposable regular file, verify its independent digest and boot
that same installed disk under QEMU. Observe the writer and seL4
diagnostic separately over SSH. No physical provisioning or claim of
an onboard management NIC, physical UART or OS shell.

For [capture accounting](dec26/management-capture/), require byte-exact
SSH readback at 1 MiB, at the next byte and after disconnecting and
reconnecting the diagnostic stream. After three rotations require
exactly 2 MiB discarded, one full previous segment and the remaining
current bytes. A failed offset publication must stop management.
Check new-session revocation separately from diagnostic reconnect.

On QEMU ARM virt also require SSH to query the private management UART
on a separate channel, reject a stale epoch, start one worker, observe
increasing private progress, stop the worker and reject a replay. No
kernel debugger or raw cluster management socket is exposed.

Also boot the dual-architecture EFI writer under AAVMF on ARM virt,
observe Pi 5 media preparation over SSH and hash all 16 billion bytes.
The independent ARM runtime test uses virt-specific media.

### Installed admission enrollment (#469)

On private PC99 and ARM virt disks require operator-only enrollment
of a board-specific certificate and verified boot media. Require the
current enrollment as an atomic membership precondition. Exercise
missing, mismatched and withdrawn records before the first successful
join. Check two replacement boots, a clone and stale tokens, node and
controller policy-write denials, leader loss and final disk digests.
Existing active sessions require separate fencing on withdrawal.
Before leader loss, kill and reap all three disposable voters. Require
the same membership and enrollment key revisions after restarting from
their data directories. Recheck node and controller permissions.
After guardian-fenced supervisor loss, allow operator rekey only for
both retired generations together with matching previous certificates
and unchanged disks. Reject a bad media comparison and replay.

### Independent installed supervisors (#470)

Start a fresh Linux process for each attempt. Require two complete boots
of both installed profiles with distinct launchers and no surviving
launcher or board across a cold restart of all three voters. Check
cluster and member IDs, enrollment revisions, fresh boot nonces and
operator-issued expiring grants. Rotate the controller principal and
reject its predecessor. Deny access to operator and voter keys.
Refuse copied or rewritten records, changed media, incomplete publication,
expired or consumed grants, missing quorum and unresolved ownership
before starting either emulator. Lose a launcher after reservation and
require explicit fencing before release. Keep the operator and isolated
voter storage outside recurring supervisors. Preserve per-attempt
receipts and serial logs. This lab does not qualify physical fencing.

### Writable PCI guest disk precursor (#471)

For each of the pinned NixOS and Rocky PCI profiles, stage a fresh
ordinary file with a byte-identical ISO prefix. Keep the original ISO
read-only throughout. Identify the disposable tail with a random host
guard, require the guest to write a separate unpredictable 4 KiB block
and compare its direct readback with independent host bytes after exit.
Reboot from a new emulator with the same disk attached read-only.
Require an attempted overwrite to fail and compare all bytes again.
Check that the ISO and every other sector remain unchanged. Keep both
console logs and a failing result on any mismatch. This proves a data
write across cold boots. Installed root, update and boot from installed
state require their own tests.

### Rocky root preparation (#471)

Prepare a new blank regular-file image under isolated QEMU/KVM using
the pinned Rocky 9.9 Minimal installer. Use only a disposable virtual
target and offline packages. Require successful installer exit, an
ext4 root with a verified distribution release and usable kernel and
initramfs. Do not count this preparation boot as agentOS evidence.
Retain the installer serial log and inspect failures before retry.

For the separate agentOS root boot require a fresh Intel VMX VMM,
only the private installed disk on vda, guest PCI enumeration, ext4
root mount, systemd and the distribution login prompt. Reject the
installer, emergency or recovery environment, and kernel errors.
An unauthenticated prompt is insufficient for a functional login,
update, network or persistence claim.

For a Rocky session, provision a disposable public login key at install.
Destroy the private key with the run scratch. Pin the first boot's
Ed25519 server key from an offline partition copy after journal replay.
Require a separate cold VMX boot on the same disk, pinned loopback-only
SSH, PTY, identity, filesystem and process checks, restricted network
and package checks. Distinguish installed package verification from
package updates. Treat the first emulator exit as abrupt.

### NixOS installed-root prototype (#471)

Use the pinned 26.05 release and its corresponding nixpkgs, perform a
declarative build in private scratch and install its registered system
closure on a new ordinary ext4 image. Verify the init, kernel, initrd and
system profile. Require a fresh Intel VMX guest with no installer disk,
guest PCI block, network and console, mounted ext4 root, the distinct
installed hostname and a login prompt. Keep session and package
qualification separate. Record any store build or root failure.

For the installed NixOS session, provision only a disposable public key
outside the store. Cold-start again with the same disk and pin a fresh server
key provisioned before first boot. A trial with guest-generated keys left zero-byte files after journal replay. Require authenticated
root PTY, process and file operations, mounted vda root, a gateway ping
and a new Nix user profile installing and exercising a local store package.
This tests a profile generation change independently of system upgrades.

For both sessions require the guest to save its boot ID, machine ID
and mounted root UUID and sync after changing package state. On Rocky
verify both RPMs and upgrade which from 2.21-29 to 2.21-30.el9_6.
On NixOS change the user profile generation and exercise its packages.
Request poweroff and require the terminal VMM report described below before teardown.
Start a third VMX instance with the original pinned host key. Require a
new boot ID, matching machine and root identities, fresh authenticated
network and package checks, and another observed poweroff. Do not treat
a dead SSH connection or loss of console as shutdown.

For a stronger negative disk test, attach another writable regular file
at the second host PCI slot. Require confirmation from the real block
driver that both media initialized. The guest must see only vda. Require
a privileged write-open attempt through a newly created second virtio
disk device node to fail with a device error and compare the entire
unassigned image on the host after each exit. Use only fresh private
files. This tests the exposed device model under stock Linux.

The initial shutdown gate exposed unhandled VM exits. For the single
vCPU PCI profile, advertise ACPI S5 and accept only its PM1 sleep type.
Require a dedicated terminal report on the VMM's seL4 endpoint after
the authenticated shutdown request. EFI runtime shutdown can bypass
the final Linux printk. Retain console shutdown messages when present.
A disconnect, guest text, ordinary halt, reset, unsupported sleep
request or unhandled port must never satisfy this gate. Test reserved
bits, widths and profile isolation on the host. No physical power,
speaker or reset control is delegated.

### Installed launcher loss after admission (#472)

Extend the Linux cold-launch suite after the pre-boot case. Require two
live admitted emulators, identify both as children of the exact delegated
launcher, kill only that launcher and wait for each original child's
kernel-reported SIGKILL exit. Refuse a fresh acquisition before fencing.
Reject stale paired retirement, then conditionally retire both matching
incarnations and release their matching owner in one transaction.
Require a new admitted pair with distinct incarnations, unchanged input
media and no descendants. Scope is one surviving trusted operator.

### Installer-session repeatability (#471)

After the immediate shutdown acknowledgment race, schedule a five-second
one-shot guest timer after sync. Require the pinned SSH command to exit
successfully and require a subsequent VMM S5 event. For NixOS require
a version change in a dedicated user profile. Install the local FUSE
2.9.9 tools, use nix-env to upgrade to 3.17.4, verify replacement of
the old tool and run the new version before and after a cold boot.
Do not mount any FUSE filesystems or modify the system closure.

### Operator crash cuts (#473 and #474)

Run [both cuts](dec23/cold/README.md#fencing-operator-restart) with
private installed PC99 and ARM virt inputs. Require a durable proof
bound to both active incarnations. Test death after publication and
death while running under an independent Linux subreaper. Require
refusal before publication, after stale evidence and on replay. Restart
all voters before replacement and recheck original media and cleanup.

### Live receiver repair (#475)

Use the [live repair protocol](dec24/live-repair/README.md) on the
existing v7 live pages workload. Preserve the original timing and
retry requirements. Verify both complete fence pairs, independent
paused receiver scans, final storage ownership, TCP response, timers
and page progress. A corrupted rescue or second failure must block
activation. Keep deadline misses alongside functional results.

### Redistribution of the primary receiver reservation (#475)

Keep the same v7 repair workloads, full five-second callback and
stop bounds, retry coverage and 60-second transfer limit. Select
seven-guest40 explicitly. Require primary monitor and guest shares
of 10% and 40% in the receiver's serial evidence, seven unchanged
service markers and 56 guest refills. Check secondary client
configuration separately. Reject missing, inconsistent and mixed
profile records. Repeat both corruption controls.

### Receiver I/O at ten millisecond periods (#475)

Test seven-io10 only on the QEMU ARM v7 execute-import receiver.
Keep seven-guest40 CPU shares, client budgets, refill capacity,
source profile, live pages, recovery gates and timing limits.
Require seven unique serial bindings at 100/10000 us and reject
mixed or absent timing evidence. Compare first RX and TX progress,
relay latency and full callback on sequential transfers. Stop at
three trials with a shortened retry or extend through the first
such retry up to six. Preserve every trial. Check a corrupt rescue,
repeated damage and unprotected corruption before qualifying.

### VMM diagnostic delivery during activation (#475)

Select seven-ring for the same ARM receiver CPU allocation as
seven-guest40. Require the existing per-PD log page and send-only
notification before READY. From activation, send printf diagnostics
through this bounded channel. Keep lifecycle state, console traffic
and application evidence on their existing paths. Check the serial
sink for attributed activation and network messages and reject loss
notices. Retain the seven-guest40 trial count, shortened retry rule,
corruption controls and timing gates.

### First receive on the QEMU ARM board clock (#475)

Use seven-path for one diagnostic transfer under the same workload,
with the existing per-PD log channels. Require exactly one driver
and virtualizer reading, ordered between the VMM activation origin
and first observed change of its RX queue index. Recompute intervals
from raw evidence. Reject missing, duplicate, malformed or out-of-order
samples. No data bytes, network addresses, guest counters or additional
capability grants belong in these stamps. A diagnostic transfer cannot
establish the series deadline.

### Network-only replenishment experiment (#475)

Repeat seven-path as seven-net20 with only net_pd and net_virt
changed to 200 µs every 20 ms. Require both new serial bindings
and all five original 1000/100000 µs service bindings. Keep the
same driver, queue and VMM timestamp checks and all deadline,
retry and damage criteria. Never combine these profiles in a series.

### Buildroot PID 1 startup during migration (#475)

Use the same Buildroot kernel and initrd with initramfs_async=0.
Check the regenerated device tree differs only in bootargs. Reject
unpacking failure, /init execution failure and panic directly from
the CC console. Verify /proc/cmdline in each fresh live guest before
any migration workload. Require a new unmixed transfer series under
the existing repair, retry, timing and integrity gates. Preserve
the original boot failure. Successful runs cannot prove causality
or exclude a rare recurrence.

### Last installed exit witness lost before publication (#476)

On the installed cold suite kill the only operator with wait status
after both QEMU children and their launcher have been reaped, before
any seal is published. Preserve the previous successful recovery cases.
Restart all three voters. A fresh operator must fail the actual release
transaction. A fresh grant must not start another pair. Require unchanged
owner and running identities, no seal or retirement, and complete process
and scratch cleanup. A missing proof requires independent fencing.

### Independent witness before installed launcher loss (#477)

While both installed boards run, pin the operator's single launcher
and its PC99 and ARM virt processes before allowing the fault. Check
the live topology and current quorum identities around acquisition.
Reject publication while any descriptor lacks exit and reap evidence.
Kill the original operator after its waits but before publication.
Require the independently held descriptors and matching owner and
pair to publish a single-use proof. Restart all voters, consume with
a fresh replacement and replace both board instances. Retain all prior
cuts including the no-witness refusal. Never signal a PID from a log.

### Installed monitoring service (#478)

Start both installed emulators once under the confined launcher. A
separate mTLS principal may request health checks and read receipts.
Deny it writes to the owner, shutdown, grant, and receipt. Deny board
principals access to the request. Kill a client after publication,
retrieve the durable result independently, and restart all voters
without replacing either board. Bind fresh QMP checks and receipts
to the existing owner, ordered challenge, and both running identities.
Reject malformed, stale and repeated requests without changing the
receipt. Refuse duplicate launch. Only an authorized drain may reach
normal retirement and release. Bound execution and verify cleanup.

Before accepting a second probe rotate the monitor identity across
the voter restart. Check old read and write denial, receipt recovery
by the replacement, and rejection of whitespace around an otherwise
valid request without any extra QMP probe.

### Independent installed launchers (#479)

Use real installed PC99 and ARM virt media under separate confined
processes. Require exclusive admission by a fresh authorization and
matching media, rejection of duplicate and stale starts before QEMU,
peer disk and key denial, and a separately confirmed health response
from each node. Kill only the ARM worker. Verify the exact emulator
was reaped before allowing replacement. Keep the same PC99 instance
responsive across loss and replacement. Require new ARM identity,
normal drain, unchanged input hashes and zero child or scratch leaks.

Repeat with the PC99 worker lost after ARM replacement. Require fresh
ARM command-channel responses across the second fault, exact process
death and a new PC99 incarnation. Compare drain authority before quit.

### Replacement node credentials (#480)

In the installed-agent suite keep the original keys and actively try
them against the private quorum. Revoke each lost identity before
retirement. Require read and write denial and no rights for a pending
successor. Compare the old certificate, media, enrollment revision,
exact retired state and process-fence marker before changing enrollment.
Require stale revision and repeated rotation refusal. Attempt forged
current acknowledgements with revoked credentials before and after
a full voter restart. Require valid new responses from both replacements,
peer denials, unchanged boot media and final cleanup.

### Loss of a node credential issuer (#481)

Kill the issuing executable after publishing enrollment and a durable
intent in one transaction for ARM. For PC99 kill it after the grant
but before recording completion. Restart the three voters at each cut.
Require a new executable with no inherited phase or token to verify
the exact fenced incarnation, issuer identities, enrollment and intent
revision and read current role assignments before granting or recording
an existing grant. Refuse missing, stale or consumed decisions. Preserve
denial of old credentials, peer progress, new probes and safe drain.

### Concurrent issuer recovery (#482)

Require an exclusive, non-expiring quorum claim before issuing a
credential grant. Reject a contender during the original issuer's
controlled pause and after confirmed death and voter restart. Release
only the exact claim at a proven quiescent cut. Race two fresh processes
at the claim transaction, reject stale cleanup against the winner and
require a single completion coupled to claim removal. Preserve both
rotation cuts, probe and denial checks, consumed replay and cleanup.
No takeover on elapsed time or ambiguous role RPC.

### Grant RPC lost in flight (#483)

Use a separate installed-agents fault mode. At the ARM cut prove a
real UserGrantRole was pending inside the private leader with both
followers paused. Kill the issuer, require exact client exit and no
reply, and confirm the operation remained outstanding. Resume both
followers even on error. Retain the claim until the RPC has ended,
all three voters have restarted and the role has been read back.
Require one winning reconciler, no regrant if present, rejection of
stale cleanup, old identity denial and fresh post-restart probes.
Preserve the ordinary pre-grant and post-grant suite.

## Rocky disk EFI boot (#484)

Require the agentOS VMX guest to load the EFI application from an
installed disk, execute its installed kernel and generated initramfs,
mount vda1 and reach Rocky login. Do not offer fw_cfg boot blobs.
A missing loader must not reach Linux. Keep the direct boot regression.
Use only disposable regular files, never physical drives.

## NixOS disk EFI boot (#485)

Use a separate pinned configuration for /dev/vda1, build a complete
private disk with an EFI partition, boot through agentOS VMX with no
fw_cfg boot payload, and verify the expected installed system, root
mount, switch and login. Preserve the raw ext4 direct boot profile.

## Installed EFI guest sessions (#486)

Each distribution must reach a real disk-only login, authenticate by
pinned SSH in a second VMX process, verify vda1 and the disk boot
argument, reach the gateway, upgrade an installed package and power
off with the VMM acknowledgement. A third process must verify the
retained upgrade, different boot ID and unchanged machine and root
identities, then power off. Reject a modified partition table or EFI
partition at each boundary. Require clean guardian exit.

## Cold VMX storage transfer (#487)

After the session S5 report and QEMU exit, remove the disposable disk
from its launch path and retain it read-only. Reject anonymous TLS,
interruption after 1 MiB and a damaged complete copy without publishing
a destination. Transfer all bytes to another inode using the private
volume TLS channel. Require independent digest readback after sync,
exclusive publication and directory sync. Boot the new disk alone and
recheck the original digest after the destination exits. Require all
session checks from #486. No live or remote ownership claim.

## Child-spawn deadline evidence (#488)

Keep the peer counter, frequency and one-second deadline unchanged.
Record the sample number, traced bit and full observed ticks on failure.
Check a separate delayed diagnostic build fails with its observed sample,
then require the normal child-spawn test and complete gate to pass.

## Serial latency attribution (#489)

Under concurrent QEMU load retain 100 paired plain and traced requests,
the private pool pressure and the strict 62,500,000 tick deadline. Split
slow observations into IPC, producer and notification intervals without
printing inside the timed region. Vary one scheduling context period at
a time in disposable images to distinguish refill latency from trace cost.
Preserve misses and inconclusive runs. Require both child-spawn profiles,
host tests and the complete gate before accepting a change.

## Short-period serial pressure (#490)

Keep the default child test and ordinary boot settings. Build an explicit
AArch64 test variant with the parent and serial PD at 5 ms per 500 ms
each, unchanged refill slots, authority, log drain and peer deadline.
Require three waves of eight concurrent QEMU instances, 100 ordered plain
and traced samples each below one second per instance, original collector
stall/recovery, negative access, pool exhaustion, teardown and root fault
checks. Require distinct logs, bounded completion and per-run cost reports.
Reject profile mismatch and any missing, stalled or failing replica. Compare
to the original default, run the batch test, host checks and gate. This
measures progress of the tested participants, without a global fairness
or trace cost guarantee.

## Cold recovery before write grant (#491)

Run the planned live pages workload on seven-net20. After commit and
before granting storage or recording dispatch, require a paused receiver,
private idle NIC, source exit and unchanged disks. Crash and reap the
receiver and stop its provider. Prove stale takeover fails, reject media
damage before recovery, require every source record on the cold disk,
then admit exactly one epoch 3 guest. Check fresh networking, a new
durable write and release with no writer in under 120 seconds from loss.
Keep the post-intent case fenced. Neither loss is a migration success.

## Trace notification cost (#492)

Retain the original 4% direct and 64-call batch image as a control.
In an opt-in image publish each direct record immediately and share one
notification with the following decision batch. Charge notification and
drain to the traced batch, also report combined cost for all 65 calls
and actual time from direct request to observed consumption. Require all
deadlines below one second. Keep direct publication and end-to-end
latency distinct. Require exact interleaved outcomes, verified recovery
after 32 dropped appends, overflow and wrap tests, and no new authority.
Run 30 real boots per campaign. Reject incomplete and mixed campaigns
and retain the existing <5% median rate loss and <10% p99 increase
criteria. Report failures even if only one mode misses.

### Same-producer serial packing experiment

Compare a bounded collector change in a disposable image. Within one
ring drain only, package complete tagged lines up to the existing
serial write limit. Preserve bytes and order, never mix identities or
hold output across drains, retain long-line chunking, keep loss notices
separate, and account for every affected line on an ambiguous reply.
Require the real dispatcher host tests before boot trials. Do not
adopt a scheduler change or collector variant on a small trial alone.

## Loss after grant before dispatch (#493)

Run the Linux seven-net20 planned-parallel ARM workload with grant-loss.
After source exit and commit, kill and reap the paused receiver with a
private idle NIC. Require zero synced receiver writes, retained write,
flush, read and reconnect refusals, stopped provider and unchanged full
disks. With every other frozen restart predicate true, prove the exact
grant is present and reject an actual takeover. Require target-2 ownership,
no activation, no running writers and clean teardown. Replay adjacent
pre-grant recovery, corrupt disk and post-intent refusal as controls.

### Paired drain attribution (#492)

In an isolated diagnostic build, retain the 100-generation protocol and
all timing limits. Measure the traced batch through append, return from
signal and final tail observation. Count yields and require a consistent
breakdown for each sample. Compare against the original raw campaign
timings. Extra reads and reporting preclude substituting the probe for
a cost campaign.

## Installed Rocky EFI kernel upgrade and rollback (#494)

Use the Rocky 9.9 installer, a pinned set of four 741.38.1 RPMs from
BaseOS and a private disk. Check package signatures in the guest.
Require a new initramfs and kernel alongside 741.22.1, acknowledged S5
before changing boot selection, refusal of damaged boot material, and
disk-only EFI boot of the new kernel. Retain the original selection
for a separate rollback boot. Require the same machine, filesystem,
host key and durable state, fresh boot IDs, network and S5. Changing
GRUB configuration alone cannot establish a GRUB version upgrade.

## Remote management fencing (#495)

Use disposable Linux management VMs and a three-voter private etcd
cluster. Require pinned SSH and per-role mTLS transactions. Verify a
real, continuously syncing disk writer and TCP progress on a second
NIC while the management NIC is down and the first coordinator is dead.
Reject a replacement without both storage and listener custody, replayed
commands, stale controller credentials and a forged fence. Kill the first
node. Before recording the fence require an independently locked disk
and reserved service endpoint in a paused replacement. Require the second
coordinator to commit before its new writer starts. Inspect every complete
record for order and a single owner change after shutdown. Preserve failed
attempts and distinguish virtual resource custody on one trusted host from
remote physical power fencing.

## ARM management installer startup (#496)

Keep the pinned writer, firmware, SSH checks, disk hashes, live progress
markers and shutdown deadline. Record bounded host-only observations
of virtual CPU state, USB enumeration and firmware progress on a stall.
Exercise the diagnostic path with an intentionally paused emulator and
confirm that it fails the run. Distinguish a forced pause from a spontaneous
hang. Repeat all four roles on fresh disks and preserve failures. Require
a causal explanation before closing the intermittent startup issue.

## Offline GRUB upgrade and rollback (#494)

Exercise separate Rocky and NixOS EFI session profiles on private
regular files only. Require signed-index package hashes for two GRUB
versions, refusal of a modified candidate, exact EFI slot and full
partition validation, clean S5 before replacement, a changed boot ID
and the same SSH host identity, a version-specific command line over
pinned SSH and early serial, retained writes, and three disk-only boots
through old, new and restored GRUB. Keep installed kernels fixed during
this test. A successful cold replacement cannot prove power-loss safety.

The first Rocky trial exited on a PIT channel 2 command in GRUB 2.12.
Before repeating, test byte-only mode 0 programming, gate pause and
resume, terminal count, zero reload, isolation, malformed I/O and reset
using the guest PM clock. Require actual disk boot through GRUB.

## NixOS kernel generation (#494)

Use the same pinned expressions to prepare two verified offline NixOS
closures. Require each system, kernel and initrd pin, pinned SSH identity,
a guest-side refusal of a missing generation, selection, upgrade and
rollback across S5, distinct boot IDs and durable package and file checks.
Verify the active system path and running kernel in each guest and in
early console output. Keep the EFI loader fixed.

## ARM installer event loop (#496)

Compare 20 default and 20 fallback QEMU starts under the same syscall
tracing load. Alternate the backend by replica and round. Require all
fallback starts to reach the writer within 11 seconds without a monitor
request. Retain failures, timer trace and host wait evidence. Constrain
the change to the Linux AAVMF emulator process. Repeat the forced-pause
negative control and three complete four-role SSH trials with no monitor
traffic before successful readback. Exercise the standalone EFI path too.

## Scheduler observations during trace pressure (#492)

Before changing allocations, use a disposable single-vCPU instrumented
paired image. Observe the pinned kernel's postpone, idle and interrupt
paths in QEMU. Require the existing paired protocol verdict and all 400
ordered intervals per boot for three consecutive boots. Match each
interval to the guest counter and compare intervals below and above
half of the 50 ms replenishment period. Preserve timeouts and distinguish
system-wide events from attribution to a specific scheduling context.
Diagnostic runs cannot replace either 30-boot acceptance series.

## Paired scheduling refill pilots (#492)

Run three separate uninstrumented boots at each of 2, 8 and maximum
extra refills for the pressure participants. Keep object size, priorities,
budgets, periods and the paired protocol fixed. Require all protocol and
cost checks in all three boots to advance a candidate to 30 boots. Keep
the original campaigns and record every miss.

## Remote ownership arbiter (#495)

In the disposable fence lab remove direct owner writes from both controllers.
Use a fifth management VM with a distinct mTLS identity and fixed compare
conditions. Require refusal of a missing or mismatched intent, absent
resource proofs and a single proof in both orders. Crash and revoke the
successor with a pending intent. Observe the live arbiter reject incomplete
custody and then commit on the second proof without a new command. Recheck
stale and duplicate starts, storage and network exclusion, synced sectors
and full history. Keep the physical host, quorum admin and witness runner
inside the trust boundary.

For the voter-loss variant, remove the elected etcd leader after both
controllers have been revoked. Require a higher term, a surviving elected
member and linearizable readback of the old owner before the second proof.
Use all three tunnel endpoints in the management VMs. No automatic retry
is permitted after an ambiguous write.

For the four non-lab management roles require the enrolled key to obtain
the administrative shell and then fail a reverse TCP forwarding request
with the explicit OpenSSH forwarding error. A timeout or authentication
failure cannot count as rejection.

## Live-source resource fencing (#495)

Keep the five-VM crash test. In a separate QEMU scenario start a storage
VM with the only disk and a network VM with the only public service port.
Connect both workers over private per-resource links with mutually
authenticated peers. Exercise both orders of irreversible withdrawal
during a management partition with the original worker still issuing
data requests. Require an explicit refusal of the new worker before
activation and repeated old-worker refusals at both servers after
promotion. Never infer isolation from timeouts. Reject replayed grants,
cross-role proof writes, duplicate starts, stale epochs and takeover with
either proof absent. Check full synced sector history and the clean suffix.
Keep controller loss, elected voter loss and the diagnostic SSH regressions.
Record the remaining common host and provisioning trust boundary.

After the two pilot orders, unlink the resource and worker provisioning
keys and initrds from private scratch once booted. After activation remove
the arbiter and remaining voters. Suspend only the disposable scenario
process and require an independent observer to read advancing epoch-two
sequence numbers on the public socket while Linux reports it stopped.
Verify both resource servers still reject the old worker. A pause does
not establish recovery from supervisor death or physical host loss.

For promotion under suspension, pre-arm the arbiter, receiver and two
custodians only after both proofs. Require the receiver and servers to
report an explicit failed comparison first. Permit one fixed arbiter
request over a private stream only after the observer sees the stopped
worker. Require six increments from the replacement before resuming.
Then repeat the independent read with the arbiter and all voters gone.

## Launcher death before resource promotion (#495)

For both withdrawal orders repeat the live partition scenario through
loss of the controllers and one elected voter. Kill the process that
spawned the services after all four SSH commands have reported their
initial states. Require the test subreaper to observe SIGKILL and adopt
exactly five VMs, two voters and four pending clients. Only then release
the fixed arbiter request. Require all four successful exits and exact
replies. Require advancing replacement receipts and increasing stale
request refusals on both resource VMs, a held disk and port, a single
on-disk transition at the sealed cursor, an untouched suffix and complete
descendant cleanup. An unexpected death or absent barrier must fail.
This tests process lifetime on one Linux host with a surviving harness.

## Identify scheduling participants (#492)

In a private one-vCPU diagnostic image only, bracket each of the three
pressure participants' TCB scheduling binds. Map the bind argument to
a role inside a host QEMU plugin. Require exactly one distinct nonzero
TCB per marker and reject incomplete or repeated bindings. Publish
counts only. Classify every observed release enqueue in all 400 paired
intervals including an explicit other category. Reject mismatched totals,
malformed input and changed marker order. Require three complete boots
and the original deadline. Do not use plugin timings to accept cost.

## Requester refill pilot (#492)

Change only the pressure requester's extra refill slots to eight.
Retain budget, period, object size, serial and drain scheduling, all
ordered calls and trace semantics. Require three independent functional
boots without a plugin or markers and the existing deadline. Keep the
original cost gates on individual, batch and combined paths. Any miss
prevents promotion. Three passes only justify a full 30-boot trial.

## Requester period pilot (#492)

In a disposable paired image change only the requester scheduling
window from 2 ms per 50 ms to 1 ms per 25 ms. Preserve 4% CPU share,
full refill capacity, all service budgets, ordered calls, log drain and
the original one second bound. Require three uninstrumented boots and
the existing individual, batch and combined cost limits on every boot
before considering a 30-boot qualification. Retain all failures.

## Buildroot guest resource fencing (#495)

Exercise the pinned managed seL4 AArch64 board and its Buildroot guest
through both storage and publication withdrawal orders. Provide no local
guest disk fallback. Alpha must retrieve an instance-specific response
over virtio-net and sync it to the remote virtio disk. Keep that guest
running while its worker loses management and both services withdraw
access. Beta must boot separately, read Alpha's bytes and commit its own
response. Require explicit stale network and block refusals at the two
servers, new guest progress and offline verification of the whole volume
and writer journal. Reject a changed image before boot. This is a cold
guest start with shared storage and separate network connections.

## Guest access after launcher death (#495)

Start Alpha in a separate harness-owned board before partitioning its
worker. Require the same live Alpha board and authenticated console
after reaping the direct service launcher. Check the complete adopted
process set before release and prove Beta can retrieve and update the
remote data while Alpha receives separate read, write and network
denials. Validate both withdrawal orders and both offline regions.

## Instruction clock diagnostic (#492)

Keep the original paired guest and budgets unchanged. Use a disposable
TCG launcher with fixed instruction-clock shifts 0, 2 and 4 and idle
time advance. Require the original protocol checks and deadline. Stop
a shift on the first failure and retain it. On success repeat three
times per shift, preserving hashes, rates and percentiles. Never use
these virtual timings toward release qualification.

## Serial-only period (#492)

With the original measurement clock, halve the serial service budget
and period together. Keep the same 4% share, full refill capacity,
unchanged requester and collector and unchanged workload. Reject the
candidate if any of three pilot boots misses the functional checks,
one second deadline or any individual, batch or combined cost limit.

## Planned transfer with remote resource enforcement (#497)

Run the existing seven-net20 pages, journal, clock and established TCP
workload unchanged. Retain the release timing checks. Require separate
authenticated authorization of each published Ethernet frame and durable
remote acknowledgement of guest writes, plus local grant checks and
standby readback. Compare the complete remote volume with the final
destination image. A source must lose both lanes before Beta starts.
Check early, partial, repeated and stale operations, progress on both
sides, independent server counters and teardown. Preserve timing misses.
Exercise both withdrawal orders and interrupt the transfer before,
during and after grant with controller loss before qualification.

## Remote journal write grouping (#497)

Compare the original sector exchanges with one authenticated write of
up to 16 contiguous sectors per exchange. Preserve the original guest
write and flush behavior, single active credential, complete byte
comparison, synced receipt, stale refusal and overflow bounds. Test
a final-sector write and reject an extent that crosses the end.
Use the original retry policy and all timing limits. Keep the two
campaigns separate and report individual misses.

## Live resource transfer retry policy (#497)

In the grouped-write lab compare the existing context and drain
policies. Retain the same timing windows and the same 12-attempt
ceiling. Use the existing generation-checked drain hint only to time
a retry. Require an actual completed drain observation, shortened
context retry and changed waits across a minimum of three consecutive
successful boots. Preserve misses and stop a campaign on functional
failure. Keep the default local transfer on context.

## Selective log wakeup diagnostic (#492)

Compare a test-only badge mask with the all-client scan. Preserve the
existing write-only notification right, ring identities, CPU budgets,
complete ordered output and paired deadlines. Require all single and
coalesced masks to cover each intended slot, including the last slot,
and all three cost checks in three original-clock pilot boots before
any wider campaign. Keep this change out of normal images.

## Source block cadence under live load (#497)

The first grouped drain completed after 1321 ms of waiting. Exercise
the existing 1000/100000 µs source block service bindings on the
remote live profile. Keep the three 1% shares, seven-net20 receiver,
drain policy, exact byte check and every deadline. Require all three
binding records at launch and reject mixed series. Stop a series at
the first functional failure. Require all three boots, both withdrawal
orders and the existing retry coverage before qualification.

## Short record copy (#492)

Inspect the linked requester for a freestanding memcpy call on small
record publication. Pilot a bounded inline copy for contiguous records
of at most 32 bytes together with the badge experiment. Retain wrap,
loss and complete-page equivalence and test each short length on the
host. Keep original deadlines, wake accounting and all measurement
windows. Record original and new calls in the linked image and all
three trials before considering a larger series.

## Live resource socket latency (#497)

Test TCP_NODELAY at both ends of each private resource connection.
Keep per-operation pinned mutual authentication, the full disk sync,
exact wire byte checks and both ownership proofs. Run the sector
profile with drain backoff, storage then network then storage first.
Require three consecutive functional transfers, both timing limits,
a shortened retry and a completed drain observation. Preserve all
misses and stop on functional failure. Recheck all three interruption
points before adopting a change to the live profile.

## Missing application intervals (#497)

On an ambiguous HTTP download, preserve relative TCP data ranges
and acknowledgement offsets on the private test link. Distinguish
repeated sequence space from missing bytes even across 32-bit wrap.
Refuse mixed clients and truncated traces. Bound the report by retained
samples. Exclude payload, endpoint identifiers and absolute sequence
numbers. A diagnostic cannot turn a failed transfer into a pass.
Test out-of-order segments, overlap, gaps, wrap and missing observations.

## Word copies in the serial IPC path (#492)

Inspect the linked requester before and after replacing little-endian
byte assembly with compiler word copies in a disposable checkout.
Check all request and reply words including unused bytes, labels,
length clamp and 4-byte alignment against the byte model. Preserve
scheduling, trace format, call and wake counts, and all timing limits.
Run three paired QEMU boots without probes. Require all cost comparisons
on every pilot before promotion or a new 30-boot campaign.

## Coupled resource and guest replay (#497)

Reconstruct each guest trial with the existing live checker. Require
one unique paired resource run per trial, both seal orders across the
series, controller and voter loss, ordered partial refusal and grants,
blocked stale I/O, mutual-authentication rejection, disk equality and
cleanup. Bind identifiers and deadlines to the replayed guest data.
Reject missing, spliced and reordered evidence and retain deadline
misses in the report. Require observed drain, changed wait and shortened
retry for a drain campaign. Keep ordinary local series independent.

## Source block service under immediate TCP writes (#497)

Repeat the sector drain series with the earlier live-block source
patch. Keep the same 1% block reservations with 100 ms periods,
the seven-net20 receiver and one authenticated session per request.
Use paired resource and guest replay and the exact same timing limits.
Keep ambiguous transfer failures and any relative TCP diagnostics.

## Combined word copies and bounded collector packets (#492)

Two word-copy boots met direct limits. Test the same copies with
the existing bounded same-producer collector packet patch to reduce
serial submissions. Require the dispatch integration checks including
truncated acknowledgement loss, the original direct and batch checks
and all three cost limits on three paired boots. Preserve both labels,
all 65 outcomes and every deadline. Use no kernel or timing probe.

## Resource profile binding (#497)

Reject an apparent series assembled from different storage protocols
or TCP policies even if the same guest profile passed on both.
Compare the management build recipe, worker and owner sources,
guest I/O protocol and NBD provider using per-run SHA-256 manifests.
Reject absent, malformed and duplicate required entries. Treat this
as a consistency check of trusted local inputs, without remote attestation.

## Controller evidence latency (#497)

Measure 128 single-writer appends to new private evidence files on
each local ext4 device. Compare explicit fdatasync with O_DSYNC using
the same record bytes, open per record, append and close. Require
byte-for-byte readback after the final close. Do not disable durable
writes, move the active soak, change mount settings or use memory
storage. Evaluate an independent disk using the unchanged live
profile only if the measurement warrants a resource placement test.

## Reserved event file in the live transfer worker (#497)

Limit the experiment to the dedicated Linux checkpoint-fp-move
worker with independent resource lanes. Keep one complete write and
fdatasync per event, valid newline-delimited JSON after each success
and the existing launch ordering. Never reuse an old log. Preserve
earlier records on capacity or write failure and stop on error.
Exercise concurrent writers, a short write and exhaustion before VM
trials. Record the selected mode and reject mixed replay. Compare
the original sector workload without socket or schedule changes.
Keep both seal orders, drain coverage and all timing checks.

## Automated live fence campaign (#497)

One Make command must run three independent guardians, request both
seal orders, retain every failure and replay the actual paired paths.
Continue through a timing miss only when the fresh guest proof,
resource transcript and exit status agree on a deadline-only failure.
Stop on malformed, ambiguous, missing or unrelated evidence. Never
report a passing series after any miss. Use the same limits, guest
workload, CPU sampling and existing timeouts. Verify path validation
and execute the real QEMU campaign.

## Campaign replay after a rebuild (#497)

The first campaign completed all three guest transfers but failed
to launch its own replay from a deleted executable path. The final
checker must run from the same Linux executable image even when its
old name is unlinked. Keep the process deadline and compare aggregate
output against a separate invocation on the same receipts. Test
self-exec after unlinking only a disposable copy.

## Live source block periods with reserved evidence (#497)

Compare 2500/250000 µs and 1000/100000 µs on the three source block
services against the earlier 10000/1000000 µs default, all at 1%.
Keep the seven-net20 receiver, standard sector exchanges and sockets,
reserved event log, twelve retries, validated drain hint, existing
clock and five-second gates. Require all three actual source bindings
in the source boot log and replay, reject mixed periods and keep
the older busy-only profile separate. Require three consecutive guarded
transfers, both seal orders and complete retry coverage. Retain every
miss. Do not accept a campaign merely because shortening a period
eliminated all busy observations.

### Collector scheduling window (#492)

In an isolated paired image halve only the log drain reservation and
period to 1000/25000 µs. Retain the requester and serial service at
2000/50000 µs, the 4% CPU shares and all refill slots. Run three
separate uninstrumented boots. Keep the original controls, all 100
generations, ordered decisions, failure recovery and deadlines.
Each publication, batch and combined timing must meet both cost limits
on every boot to justify a 30-boot campaign. Record all misses.

### Pending writes during independently fenced live transfer (#497)

Run three consecutive real ARM transfers per source period with the
existing reserved drain profile and both withdrawal orders. Arm the
test storage provider for one actual 4 KiB journal write immediately
before requesting export. Include the wait in the application gap.
Require first-cut block refusal while held, release, source resume,
a completed drain observation and exactly one durable held write by
the revoked source PID before withdrawal. Replay must reject omitted,
duplicated or misattributed completion evidence and mixed trials.
Keep the existing retry, stop, transfer, integrity and connection
checks. Report induced contention separately from ordinary runs.

### Target frame spacing diagnostic (#497)

After a repeated TCP range, test one receiver network service period
(20 ms) between target ingress deliveries in a disposable checkout.
Wait before requesting publication authority. Keep the full original
frame, authorization per frame, guest, source, unpaced outbound path,
TCP options, deadlines and exact byte gates. Require real pending-write
tests and record observed spacing without payloads. Reject a trial on
any missing frame, stale acceptance, retry miss or timing miss. This
experiment caps frame rate and cannot qualify unpaced networking.

### RAW receive buffer lifetime (#497)

A successful nonempty RAW_RECV lends the frame to the single serial
consumer until its next RAW_RECV on that handle or close. Interleave
another real driver delivery after the first reply and before the copy.
Check both distinct payloads in order, odd frame lengths, bounded
overflow, return to empty, recycling and teardown. Reproduce the old
failure first. Keep TX separate and do not add shared frames or grants.
Require host regressions, OS gate and unpaced fenced transfers.

### Held write with bounded storage extents (#497)

Use the same fixed driver, 100 ms block service period, ordinary
network and a held journal request on each cut. Test the previous
grouping patch in isolation. Require all extent bounds tests, both
seal orders, all three transfers within both five-second bounds and
the transfer limit, actual drains and retry coverage, full disk
readback, no stale authority and all ordinary integrity checks.
Do not mix grouped and single-sector results.

### Receiver log ordering experiment (#497)

After the FIFO correction, hold the source period at 100 ms and test
publishing the first RX diagnostic after notifying the next component.
Preserve the original counter sample sites, two clock records, payloads,
all scheduler shares and the default sector protocol. Keep the original
unpaced network. Require the same repeated live workload and failure
criteria. Do not pool this diagnostic with any other variant.

### Optimized management executable (#497)

Compare an isolated build with optimization enabled for the host
xtask package only, with ordinary checked arithmetic, existing tests
and original guest images and sector exchanges. Require exact active
configuration and the standard three consecutive held-write 100 ms
transfers under all existing limits. Record any failed builds.

### Publication port allocation (#497)

In the split-resource lab have QEMU bind an ephemeral loopback port
before recording it in the ownership protocol. Verify exactly one
nonzero IPv4 TCP forward to 10.0.3.15 port 8181 on the publisher and
none on the other service or workers. Reject duplicate, missing,
wildcard and malformed forwards. Retain the later disk and port
exclusion probes, active stale denials and interruption checks.

### Retained live publication channel (#497)

Compare the held-write 100 ms source series with a lab-only persistent
frame transport. Keep the resource identities, mutual TLS pins, lane
bindings, per-frame ownership checks, fresh stale probes, exact bytes,
timers and cleanup. Permit one ordered frame stream per lane on the
network service only. A stream provides no grant. Require refusal on
a retained stream after withdrawal and before grant, plus a positive
frame after grant. Interrupt the arbiter before, during and after grant.
Require all three transfers to meet existing retry, transfer, stop and
application limits for qualification. Preserve aborts and misses.

For a separate combined trial use the challenged transport and the
existing grouped write pilot. Keep the 16-sector maximum, validate
extent boundaries, sync each write, check the entire remote disk and
require the same held-write, ownership, integrity and timing evidence.
Never pool grouped and sector samples. Keep the independent fault
campaign tied to its exact worker binary.

### Primary receiver cadence (#497)

In a distinct opt-in ARM receiver profile, compare a 4 ms reservation
every 10 ms with 40 ms every 100 ms for guest zero. Keep 56 extra
refills, the primary monitor at 1 ms every 10 ms, secondary reservation
and all seven service budgets unchanged. Check both allocation and
reconfiguration, reject mismatched serial markers and mixed series.
Use the grouped, challenged held-write lab with the existing three
withdrawals, individual application, stop and total limits, integrity,
authority and retry gates. Repeat arbiter loss at all three boundaries.
No default or physical scheduling claim follows from these measurements.

### Network reservation diagnostic (#497)

Use a disposable receiver variant with an explicitly different guest
contract. Assign the primary guest 36% instead of 40% and the two
network services 3% each instead of 1% each. Keep the sum at 42%,
the monitor at 10% and the other five services at 1% each. Preserve
secondary reservations, the 10 ms primary period, the 20 ms network
period, authority and all workload and timing limits. Require exact
per-client host checks, compiler and serial evidence, three ordered
transfers and the same failure cases. Reject mixed reservations.
Never reduce an admitted guest's budget to enable this experiment.

### Requester scheduling window (#492)

On the same paired control revision as the collector pilot, change
only the requester to 1 ms every 25 ms. Keep full refill capacity,
all authority, the existing control and original serial and log
reservations. Verify the paired root flags, run three uninstrumented
QEMU boots and check ordered outcomes, loss, stalled-collector
progress, one-second limits and all cost thresholds. No aggregate
claim without a separate 30-boot campaign.

### Requester burst limit (#492)

Test a requester alone at 500 µs per 12.5 ms while serial and drain
each retain 2 ms every 50 ms. Check the compiled root flags and image
hashes. Preserve all refill slots, original paired protocol, unmodified
guest clock, loss, stall and output checks and one-second deadlines.
Require three consecutive uninstrumented QEMU boots under both cost
limits in direct, batch and combined measurements before a 30-boot run.
Compare with the earlier all-participant and requester-only trials.

### Paired trace evidence integrity (#492)

For each generation reject a drain shorter than the traced calls
plus the intervening untraced interval. Odd generations include
the untraced individual call and even ones the untraced batch.
Reject a repeated timing series even if a new wrapper changes the
file hash. Reproduce both failures on copies, retain the original
30+30 verdicts and measurements exactly, then check the new pilots.

### In-place paired batch production (#492)

Keep both request loops, the individual publication, all measured
boundaries, MCS reservations, ownership, notifications and drain
checks unchanged. In the traced batch, construct the 64 outcomes
directly in a contiguous free span, publishing only after validation.
Use ordinary append for wrap or insufficient space. Check all 4,080
head positions against the reference writer, including full, invalid
and wrapping cursors. No head change before commit or on abandonment.
Run three fresh QEMU pilots with no scheduler instrumentation.
Require the original protocol, one-second bound and individual,
batch and combined limits on each before starting a new 30-boot run.

### Direct p99 phase attribution (#492)

Keep original guest clock reads and cost thresholds. On paired images
report the actual second-largest individual sample in each mode after
all 100 generations, breaking ties by earlier generation first. Check
that its identity, phase sum and total match that order statistic and
that neither paired observation charges a direct signal. Require these
records for new paired boots and preserve replay of historical series.
Reject missing, duplicate, swapped, wrong-rank and corrupt records.
Run three functional paired boots and retain all latency misses.

### Phase diagnostics across 30 paired boots (#492)

Use the original scheduling and append path with p99 reporting to
characterize the variance of direct requests. Retain all 30 attempted
boots including misses. Require 100 ordered pairs per functional boot,
one-second deadlines, raw log digests and replay, with rank and phase
checks for both modes. Count how often IPC alone already exceeds the
plain p99 times 1.10. Keep the original per-boot cost verdicts for
direct, batch and combined measurements. No aggregation can rescue a
failed boot. Do not mix in the in-place or short-period pilots.

### Individual median cost under paired pressure (#492)

In a disposable paired image retain the existing timestamps through
IPC for both modes in all 100 generations. Print them after the
measurements. Keep the original reader checks and validate every
IPC duration against its matching total, including peak and p99
components. Identify the two observations defining each median and
separately rank the IPC and remaining times. Never add medians of
independently ranked components to infer total cost. Retain three
boots and compare against a second three-boot run changing only the
fixed-record copy path. Use the same unmodified cost limits, service
budgets, timing boundaries, authority, loss and failure checks.

### Fixed copy without median diagnostics (#492)

The short-copy instrumented boots all met the direct rate limit but
one crossed the p99 limit. Remove only the median diagnostics, keep
the paired p99 reader, and run three new pilots with the copy change
on the current source. Require three functional passes with the same
deadline and cost thresholds on each for a new qualification campaign.
Do not promote on the strength of the component medians alone.

### Release queue residence during individual IPC (#492)

On the pinned single-vCPU diagnostic image, bracket each of the 200
direct requests at start, return and finish. Observe entry into the
kernel release queue, removal by awaken, dispatch, and idle entry.
Keep guest ticks separate from host elapsed time. Verify distinct
bound identities without exporting register values. Match each direct
interval to serial generation, mode and guest ticks including p99.
Retain three functional boots and reject malformed sequences. Report
whether any observed release wait spans at least 25 ms for the
requester or serial service and whether this occurs before or after
IPC return. No performance qualification under the diagnostic plugin.

### Sporadic requester under direct trace load (#492)

Compare a paired image using seL4_SchedContext_Sporadic only for the
requester with the original constant-bandwidth configuration. Keep
2 ms every 50 ms, all refills, other bindings, capabilities and original
trace protocol and clock unchanged. Require a post-configuration
serial marker and compiled flags. Run three boots without the plugin,
checking all original costs, ordered functional assertions, loss and
deadlines. Reject the candidate on any miss. Do not claim equivalent
temporal isolation from equal nominal shares.

### Shorter release windows for both IPC endpoints (#492)

The release queue observations implicated both requester and serial
but no long collector wait. In an isolated paired build test 800 µs
per 20 ms on those two scheduling contexts, keeping every 4% share,
all refills, collector at 2 ms per 50 ms, capabilities, clock, workload,
loss checks, one-second bounds and cost limits. Confirm both settings
in serial after successful configuration. Run three fresh boots on
the original writer and three with the previously measured inline
copy. Reject on any cost or protocol miss. Collect a separate
scheduler diagnostic if the latency limit still fails. Preserve
the original profile for comparison.

### Batch release attribution (#492)

The first dual-window boot lost 24.8% batch rate. In a separate
instrumented diagnostic mark batch start, the boundary after all 64
IPC replies and before publication, and end after observed consumption.
Match each marked interval to the actual generation and trace mode.
Require at least 64 serial dispatches before the publication marker,
ordered functional passes, 200 windows per boot and three boots.
Separate host times before and after the marker. Account for waits
of at least 10 ms on either side, matched by role. Preserve misses,
verify negative replay cases and exclude instrumented runs from cost
qualification. Retain the original writer and both 20 ms periods.

### Deadline-limited cursor polling (#492)

In disposable paired pressure images, replace the batch yield loop
with acquire loads of the existing consumer cursor bounded by the
same guest clock deadline. Do not grant a timer, scheduling control
or a new notification. After the last timed pair, require the same
wait to expire with notification withheld for 10 ms and the ring
unchanged. Require subsequent service progress, 32 losses and
successful drain recovery. Reject missing or duplicate timeout proof.
Compare three uninstrumented boots each at the original 2 ms / 50 ms
and dual 800 µs / 20 ms endpoint settings. Require the existing
ordering, one-second deadlines and <5% rate loss and <10% p99 increase
for individual, batch and combined costs on every boot before a
30-boot campaign. Preserve all misses. Active polling spends the
requester's own budget and is confined to the experiment.

### Replay of paired and control collector failures (#492)

Offline qualification must verify real serial lines for readiness,
the last batch, exactly 32 dropped writes and subsequent recovery
in sequence. Reject missing, duplicated, reordered, incorrectly
attributed or altered evidence even if the host PASS text still
quotes those strings. Separate serial content from the process
verdict and refuse ambiguous boundaries. Exercise the parser on
both paired and control boots and on the retained six cursor trials.

### PL011 stalls on the trace path (#492)

Limit failed TX-full flag reads per request including the port prefix.
Limit busy waits at init and baud change. Preserve old control and
client configuration on failure. Account only payload bytes accepted
by the UART and explicitly reject unavailable hardware or transfer
memory. Require owner checks before any device work. Exercise stuck,
partial and recovered writes, status, ownership and configuration in
the actual driver on the host. In a QEMU log-ring test image force
TX-full after a prefix, verify the error and byte count over IPC, an
unconfirmed-message notice, no suffix or replay and successful later
output. Regress log isolation, collector failure, paired pressure,
host checks and the default gate. No new production probe interface,
no physical timing or cost claim.

### Identical untraced workload timing control (#492)

A separate diagnostic adds two untraced direct requests and two
untraced batches per generation after the existing paired protocol.
Use the same status validation, rejection schedule, alternating order,
clock, budgets and pressure. Confirm both control labels execute the
same code. Require 100 observations per label for each interval, full
paired outcomes, withheld wake, loss and recovery in three boots.
Record the original median rate and p99 comparisons in both directions.
Reject diagnostic logs from normal qualification even when the
standard paired rows pass. No subtraction, change of threshold or
promotion of these samples into a cost campaign.

### PL011 deadline regression (#492)

After a default gate miss, retain the phase record and first image
hash, repeat the default gate at the original threshold and separately
repeat the same child test. Compare with the existing pressure profile
at 5/500 ms for both endpoints in all three waves of eight boards.
Require 100 generations per successful boot, verified pool exhaustion,
denials and recovery, unchanged images per wave and both maxima below
one second. No replacement of a failed default trial with another
profile and no assumption that host times are repeatable.

### Default Arm serial service period (#492)

Two runs of the same default image exceeded the one-second limit in
plain generation 2. Test 5 ms per 500 ms for the ordinary Arm serial
service only, holding its one-percent share, priority, object size and
refill settings. Preserve the parent and collector at 10 ms per second.
Keep explicit receiver and batch schedules, direct timing boundaries,
the 24-board short profile and the one-second deadline. Verify both
endpoint settings after successful kernel configuration in the normal
child test. Retain the two pre-change failures, rerun child checks on
the failing CPU set and require the full gate plus log-ring regression.
Continue reporting cost separately. Do not infer a physical bound.

### Direct signal attribution (#492)

Observe the ordinary Arm service reservation after the near-second
notification interval. Place the middle marker immediately before
the traced signal or the equivalent plain end timestamp. Require
one serial dispatch and return before that boundary, 200 windows
and all 100 alternating pairs per complete boot. Retain the three
traced phases in guest ticks, require exact reconstruction of every
sample, and match requester, serial and collector dispatch and
release waits on the host clock. Classify intervals at least 250 ms
long, separate exposure before and after signal and inspect the worst
case. Retain three captures including failures, verify malformed-input
rejection and exclude the plugin from cost claims. Leave the default
kernel, budgets, authority, IPC and deadlines unchanged.

### Requester refill storage on ordinary direct notifications (#492)

The first diagnostic observed a requester queued for about 991 ms
after the signal boundary and before collector dispatch. In a separate
trial retain the direct 10/1000 ms requester, 5/500 ms serial reservation,
collector, notification, slot ownership and deadlines. Increase only
the requester SC storage by three size bits and enable its maximum
extra refills. Require exact post-configuration confirmation, three
uninstrumented boots, 100 pairs, protocol and stall recovery, one-second
deadline and the original <5% rate loss and <10% p99 increase. Retain
failures. A pilot cannot replace a 30-boot cost campaign.

### Refill attribution (#492)

The first larger-SC boot peaked near 496 ms through notification.
Use the same direct diagnostic to observe whether that delay is now
on another participant. Require the larger-SC confirmation exclusively,
the same 200 matched windows and phase sums, exact outcomes and 100
pairs on each of three instrumented boots. Reject profile mixing,
changed phase sums and duplicate telemetry. Compare waits by role,
retaining misses and separating these measurements from cost.

### Direct dispatch composition (#492)

Count complete traced windows in which post-marker dispatch visits
collector, serial, collector and requester in that exact order. For
these windows separately report host median time from marker to first
collector dispatch, each of the next three dispatch gaps and the gap
to finish. Retain all other windows in the totals. Check that the
five component durations exactly cover the post-marker interval.
Dispatch gaps include scheduler and kernel time. They cannot be used
as thread CPU consumption or substituted for guest timing.

### Register-only collector writes (#492)

Compare three paired boots on the current base to three with a separate
short write label, keeping all status calls, scheduling and trace checks
unchanged. Require malformed short frames to fail before UART access,
foreign slots denied and partial receipt recovery via test-log-rings.
Preserve ordinary frame rejection and the same rate, p99, loss and
deadline criteria. Require all three pilots before the longer campaign.

### Serial scheduling alone in the paired profile (#492)

Compare three boots each with serial at 800 µs per 20 ms and 4 ms
per 100 ms. Keep requester and collector at 2 ms per 50 ms, preserve
4% shares, extra refill counts, original writer, full IPC and untraced
controls. Require a serial receipt after successful configuration of
all three roles. Reject a profile on any protocol, deadline or cost
miss. Check the original 100 pairs, ordering, denials, loss and recovery.
Compare with the three unchanged paired boots in trace-short. Record
different burst and latency bounds even though shares are unchanged.

### Batch scheduling evidence (#492)

Require the batch and paired test images to report a unique post-bind
receipt after timings for requester, collector and serial, all with
extra refills and 2000/50000 µs. Reject absent, conflicting, duplicate
or misplaced receipts in live checks and prevent unmarked archives
from passing a new qualification. Retain historical timing replay.
Run both real QEMU profiles and negative reader tests. This is a
test-image check, with no scheduling or capability change.

### Overlapping end copies (#492)

In a disposable paired test, copy contiguous 16–32 and 64–128 byte
records with two bounded inline transfers of half the upper size.
Exercise all ring offsets, branch edges, short space, wrap and loss
against the byte reference, including unaligned exact-size sources
under sanitizers. Inspect linked requester code for external calls.
Preserve the post-bind receipt and require all original protocol and
cost limits on three paired pilots before a qualification campaign.

### Compact status event (#492)

On the paired image only, move formatting of a successful, validated
direct status response to the collector. Preserve the immediate ring
publication and charge formatting through the paired drain. Use the
immutable parent label and a reserved record in the pressure protocol.
Reject other identities and malformed, surplus or out-of-range fields
as status evidence. Verify exact output through the host serial driver,
full 100-generation ordered QEMU stream, original controls, stalled
collector, loss and recovery. Require all three cost limits at each
of three boots before any campaign.

### Scheduling drift injection (#492)

In a disposable paired build, deliberately give serial 4 ms per
100 ms while leaving the required binding check unchanged. Expect
a real boot to complete 100 ordered batches and fail specifically on
missing scheduling evidence. Require the unmodified profile to pass.

### Contiguous status and decision batches (#492)

Keep the original paired and control images. In a separate Arm pressure
profile run each status call immediately before its own 64-call batch,
alternating which mode goes first. Keep the 4% post-bind requirement,
direct publication, one wake, ordered events, reply checks, collector
stall, 32 losses, recovery and all original deadlines. Require each
mode's full 65-call elapsed time to include both measured segments and
all intervening work and remain below one second. Match the traced
elapsed time exactly to observed consumption. Preserve the component
sum and require both sum and full elapsed costs, plus publication and
batch, to meet the original <5% median rate loss and <10% p99 increase.
Reject mixed profiles, missing and malformed rows, inconsistent
durations and duplicate workloads. Run three pilot boots and compare
actual time to consumption with three unchanged paired controls before
any 30-boot qualification claim.

### One-word serial status requests (#492)

Use a disposable Arm pressure build with a separate label for a
one-word status request and three-word response. Preserve every
logical field, 4% scheduling receipts, authenticated endpoint badge,
full-frame rejection rules, stall checks, loss, ordering, deadlines
and cost limits. Compare all five fields with the ordinary service
and test high slot bits, wrong lengths and foreign slots on the real
endpoint. Require zero unused error fields and exercise stale registers.
Compare three boots each of the interleaved and adjacent workloads
to their archived full-frame controls. Report absolute guest ticks
as well as overhead. Reject lab captures in normal campaigns. No
new transport in deployed images or promotion on a partial pass.

After the timing pilots, verify parity again with a nonzero TX counter.
Send a valid legacy close payload under the reserved status label.
Require a malformed-frame rejection and verify the slot remains open
with all counters intact. Follow a successful query with foreign-slot
denial and recheck zero padding. This extra boot is a protocol test.

For separate diagnostic boots, use the pinned single-vCPU kernel
and QEMU plugin header. Bracket each direct IPC with Arm HINTs.
Record successful fast returns or the predecessor of the slow path
for both Call and ReplyRecv, without reading memory or registers.
Require 200 complete windows per profile, identify extra invocations
separately and report both normal and one-word paired results. Keep
instrumented results out of the performance comparison.

### Passive serial IPC with a notification budget (#492)

Disposable Arm paired images only. Bind the driver's existing scheduling
context to its existing bound IRQ notification before resume. Preserve
the three configured 4% reservations, priority, capabilities, slots,
close checks and wire semantics. Require a root receipt only after
successful binding. Distinguish the cost now charged to callers from
the unchanged reservation sizes. Test both legacy and one-word status
calls. Check three real boots per wire for unchanged one-second limits,
ordered decisions, pressure, denial, stale authority, stall and loss.
Use independent plugin boots for evidence of Call and ReplyRecv paths,
with 200 direct windows per image. Require actual PL011 input, IRQ
delivery and subsequent progress before any driver claim. Preserve
the active baseline and reject lab captures in normal campaigns.

For the normal Arm driver, run identical paired full-frame boots before
and after the IRQ dispatch fix. Send two independent eight-byte bursts
into QEMU's PL011, require exact cumulative counts and clean flags before
any read polling, check the shared-slot bytes, then finish all 100
generations. Exclude stimulated runs from timing qualification.

### Installed EFI disk fencing (#498)

On private nested Intel VMX, require both Rocky and NixOS to boot from
disk, upgrade through SSH and shut down with VMM S5. Require provider
write receipts for each QEMU PID in the upgrade and restart. Admit a
second local NBD connection before source withdrawal. Under the durable
I/O lock remove the old grant before copying. Require EPERM for read,
write and flush on that retained connection plus refusal of reconnect
before transfer and again after the receiver shuts down. Keep the
failed TLS, truncated copy and corrupt copy checks. Require distinct
destination storage, unchanged retired digest, SSH identity and package
persistence. Reject unexpected capacities. Preserve the original ARM
epoch test. No physical or independent-host claim.

### Paired campaign failures (#492)

Preserve nonzero returns in the 30-boot replay. Report a drain timeout
only if serial and launcher agree on that failure. Reject duplicate
or conflicting markers and never admit the failed boot to cost totals.
Retain the original log hash and last visible peer for diagnosis.

### Packed outcome experiment (#492)

In an isolated paired image keep the active full-frame service, authority,
clock, period, signal count, deadlines and original UART lines. Encode
the actual 64 per-call decisions in 16 hex digits, together with the
compact direct event. Exercise malformed input, wrong writer, every bit
position and both extreme patterns through the host serial dispatcher.
Measure three QEMU boots and retain misses. Exclude experimental receipts
from normal qualification.

After the three pilots, run 30 additional fresh packed boots with the
same controls. Keep original pass limits. Require the exact packed
marker, scheduling evidence and distinct numeric sequences, and retain
all failed processes. This separately reported trial cannot certify the
ordinary image.

### All direct call phases (#492)

In a separate diagnostic image retain every full-frame IPC interval,
from the same two timestamps already used in each direct sample.
Require 100 ordered rows per boot, both rank cross-checks, schedule
receipts, every IPC interval bounded by its measured total, and lab
exclusion. Alternate three ordinary and three packed boots. Compute
an optimistic floor for the traced elapsed distribution using the IPC
intervals alone with the observed schedule held fixed. Keep all actual
measurements and limits authoritative.

### Host CPU and guest replenishment (#492)

For three separate paired diagnostic boots, require 400 alternating
direct and batch intervals each, with one return or end-of-calls
boundary, guest clock checks, exact role binding and verified scheduling.
Collect host vCPU thread CPU time, run queue delay, context switches,
seL4 enqueue, wake, dispatch and idle events. Separate matched queue
residence from host off-CPU time and report overlaps without adding them.
Reject inconsistent or incomplete rows. Use a controlled host suspension
as a positive control for detecting off-CPU time. No instrumented run
counts toward the release cost gate.

### Full-frame Arm requester (#492)

Run three paired boots with no timing plugin. Retain the existing eight
MR wire format, service, 4% scheduling, one-second deadlines, output
ordering, stall and authority tests. Check allowed and denied responses
against the legacy client after sampling including all payload bytes.
Require rate loss below 5% and p99 increase below 10% for direct,
batch and combined results in each pilot before expanding. Preserve
every failure. Qualification still requires a separate 30-boot series.

### Collector private snapshot (#492)

Use a dedicated lab image. Require bounded byte copies before release
of each producer slot, including wrap and immediate producer reuse during
the first UART write. Check retained bytes and new bytes on successive
drains through the serial dispatcher. Repeat isolation, collector write
fault, PL011 pressure and three paired boots. Preserve scheduling,
loss checks, original deadlines and complete ordered serial evidence.
Ring release after copying is an earlier acknowledgement boundary.
Even passing pilot costs cannot qualify the original synchronous
collector or establish physical delivery latency.

### Cross-stream replay order (#492)

Reject a batch delivered before its own direct decision and a direct
decision overtaking the previous batch even when each subsequence
is individually valid. Reject conflicting launcher verdicts. Exercise
an altered real log, replay the complete campaign and rerun the live
paired profile. Do not recover missing fields by splicing serial lines.

### Timing report framing (#492)

Keep timing prefixes and all their numbers together through the newline
in one bounded serial request. Preserve the original synchronous
collector and all measurement endpoints. Check paired, adjacent and
unpaired pressure, IRQ input and default child-spawn. Require 100
complete timing rows per applicable series and the existing checks.
Exercise deliberate interleaving as a negative and do not treat the
UART as atomic across multiple messages. Run the default gate.

### Parallel bundle publication (#499)

Use a disposable Arm tree. Invalidate the generator outputs individually
and together. Require one generator invocation for each parallel build,
all three products present, byte equality between both binaries and
their embedded object sections, and repeated complete paired report
receipts. Keep earlier failures. Exercise the uninstrumented build and
the trust anchor and image verification gates on the corrected rules.

### Child completion and requester scheduling (#492)

After exhausting the pool, compare the original probe before waiting,
the same probe after verifying the notification, and a probe after
both notification and suspension. Keep generation zero, resource
allocation, revocation, authority, status decisions, collector, clocks,
deadlines and 2 ms / 50 ms scheduling unchanged. Measure from pool
exhaustion through suspend, reply and authority checks in each order.
Measure time in the wait and the complete serial probe separately.
Archive every attempt across three rotated triples on one CPU set.
Require 100 complete windows per successful run, byte-identical images
per variant, exposure of non-probe costs, original functional checks,
and all three cost tests before considering a revised policy. Keep
instrumented variants outside release qualification.

### Child response ownership (#500)

Remove the only child mapping and child frame slot after checking the
signal badge, before mapping the response in the parent. Check the
slot is absent for each generation. Keep the normal read-fault oracle
for the independent withheld page. In a separate image have the final
child continue stores into the former gift mapping and require root to
identify a data write at the exact address and child fault badge. Run
the ordinary boot on both sides of that image. Preserve all 100
reclamation cycles and the paired protocol. Test that invalid image
selection fails closed. Run the OS gate and host regressions.

### Retype fan-out under trace pressure (#492)

Compare 1, 8 and 32 chunks per retype in three rotated triples.
Use the same 16 KiB objects, source, slots, authority, clocks and
reservations. Require the same positive chunk count in all generations,
a final single-object refusal, no stale first or last capability,
and unchanged paired checks. Report calls and allocation elapsed ticks
outside the original cost intervals. A reduction in allocation calls
alone cannot qualify tracing. Reject lab images for release and keep the
existing 30-boot and per-boot cost requirements.

### Trace series and current child authority evidence (#492)

A standalone timing transcript cannot establish the current handoff.
Require every qualifying serial stream to contain the ordinary kernel
fault, withdrawal, endowment, pressure, refusal and teardown receipts.
Reject missing, duplicated, conflicting and out-of-stream evidence.
Keep previous timing JSON reproducible but prevent historical receipts
from establishing the current authority gate. Replay the 30 framed
boots and the current paired boot, and preserve all misses.

### Fixed paired pressure footprint (#492)

The rotated diagnostic observed exactly 60 successful 16 KiB objects
per generation. For CHILD_SPAWN_TEST=4 require one 60-object retype,
then a one-object refusal in the next slot. Check both endpoints of
the populated range after revoke. Inject off-by-one counts and require
failure before the first timed call. Leave other pressure modes and
all measured intervals unchanged. Require a new paired receipt after
100 generations. Run a fresh 30-boot series and replay. Keep setup
efficiency separate from the original three trace cost gates.

### Retiring a paused receiver grant (#501)

Require #493's exact grant-only phase and local live controller to
observe a paused receiver, idle private NIC, child death, zero synced
writes, invalidated storage key, retained connection denial, provider
exit, source fence and unchanged journals. Keep the ungranted and
post-intent refusal tests intact. Deny altered grant PID, cut and
replay. Retire the grant and advance ownership under one guarded
transaction after staging and checking a fresh disk. Require a new
epoch-3 cold guest, fresh networking, journal verification, durable
write and release within 120 s. Inject disk damage before staging
and require no takeover. This is local crash recovery without RAM
or connection continuity.

### Long checkout command-channel tests (#502)

Reproduce the six SUN_LEN failures in the original long Linux path,
then use the same checkout and real Unix listeners for all six tests.
Keep each socket in its original private directory, avoid process-wide
directory changes and remove the socket on drop.

### PL011 transfer pages (#503)

On AArch64 assign each allowlisted serial caller its own transfer
frame. Keep the existing client VA and slot ABI. Root uses its own
page. Bind driver routing to the entire kernel badge and a read-only
provisioning map. Fail before access on unknown identities or missing
pages. Use real host dispatch to test same-offset cross-client TX, RX,
reopen and invalid identity cases. In the Arm IRQ test put a sentinel
in the parent's window for the collector slot and require it to survive
real collector traffic, both RX bursts, pressure and stall recovery.
The shared-page control must fail. Run the host suite, log isolation
and collector failure probes, child tests, paired trace and OS gate.
This changes neither physical UART broadcast nor admission authority.

### PL011 operation authority (#504)

Keep normal Arm diagnostics output-only. Refuse input and baud
changes before hardware access, retain foreign-slot denials and
avoid queuing bytes or recording input counts and errors in an
unauthorized slot. In the IRQ image allow input only to the pressure
parent, with no configuration authority. In the contract image
authorize the test runner for both. Exercise the old driver failure,
the ordinary denial and both positive profiles on Arm QEMU. Check
revocation by slot reuse on the host and retain the original log,
paired, guest console and OS regressions.

The first #504 contract run split TAP point 7 around entropy diagnostics.
Require all 16 points intact on three consecutive Arm boots with strict
parsing unchanged. Retain the rejected transcript.

### Full-width PL011 request headers (#505, #492)

Before any client or device operation verify the full seL4 length,
cap count, label, opcode and byte count. Require the Arm caller to send
three malformed CLOSE requests on an owned sacrificial slot, with an
upper opcode bit, upper length bit and wrong label respectively. Reject
each with BAD_ARG, full frame and zero length and payload. Confirm the
slot remains open before closing it normally. Preserve an unmodified
driver failure, valid UART IRQ bursts, TAP, host and system gates.
Allow reading just the declared request words if all current operation
sizes are checked first. Keep fixed 8-register frames, existing replies,
unchanged pressure, clocks and cost gates. Repeat 30 boots and replay
without changing the untraced baseline or omitting any timing misses.

### Local controller cancels an unconsumed dispatch (#506)

Only admit seven-net20 under the same live controller between durable
target-2 intent and the first possible resume. Keep the existing loss
refusal and require its grant-only guard to fail. Require QMP paused,
idle network, child reaped, NBD key rotated and revoked, zero synced
writes, provider stopped, source fenced, same original disks and a
rechecked private copy. Bind single intent and grant to the exact PID
and cut. Reject mismatched activation, mismatched grant and replay.
Record cancellation, retirement, target fence, owner and audit atomically
without deleting intent. Require a fresh epoch-3 guest serving the exact
journal. Damage must stop before recovery admission. Preserve ordinary
planned migration, pre-intent recovery and ambiguous-intent refusal.
Controller replacement, dispatched guests and independent hosts are excluded.

### Longer requester reservation under fixed pressure (#492)

Try three sequential boots in a disposable pressure image after #505.
Double only the parent's burst and period to 4 ms per 100 ms with the
same refill capacity and 4% share. Require the exact post-binding report
for one parent, one driver and one collector. The other two retain
2 ms per 50 ms. Keep every protocol, deadline and cost check. The ordinary
verifier must reject the variant. Reject promotion on any timing miss.

### Bounded PL011 receive and visible loss (#507)

Keep both eight-byte IRQ checks and the private-page marker. On Arm virt
send 640 patterned bytes without a client read. Require STATUS first to
report all arrivals and a distinct software loss bit. Read exactly the
first 511 bytes in order, then require the next eight bytes with sticky
loss and no hardware error. Reject missing, duplicate or unordered
receipts. Retain a negative control using the old service. On the host
hold RXFE clear and require at most 64 DR reads per call, continuation,
per-slot isolation and flag reset on reopen. Preserve the foreground
pressure, deadline, authorization and system gates. This bounds work per
poll assuming MMIO completes, without promising IRQ scheduling fairness.

### Same-ring serial write coalescing (#492)

On a private build pair at most two complete adjacent tagged records
from one drain snapshot when both fit one existing UART write. Preserve
all bytes, tag each line, leave producer and wake policy unchanged, flush
before publishing tail, never replay uncertain bytes and count
unconfirmed messages individually. Test full and ambiguous replies
on the real host dispatcher. Require three sequential Arm pressure
boots, all existing checks, no timing misses before consideration for
promotion. Label the lab transport and keep it out of ordinary replay.

### Arm UART open limits and control capacity (#508)

After two simultaneous OPENs, deny a third on the same full caller
badge even with a different port. Require an empty slot field and a
distinct quota reason. Prove this on seL4 Arm virt against the old
driver and the change, then close, reopen and check RPC progress.
On the host fill all ordinary capacity with different badges before
any control client opens. Require room for both root channels and one
collector regardless of opening order. Prove repeated denial cannot
consume a reservation, stale closes fail, and real close returns
capacity. Preserve all eight offsets, input policy and existing gate.

### December 24 · #460 retained evidence

For the pinned 24 h gate require one complete history, terminal success,
clean matching source, no skipped or double-counted pairs, successful
cleanup and no surviving service workloads. Preserve each private SSH
session alongside its boot. Check the actual ordered nonce responses,
profile and port, a stable handoff image, transfer byte and time agreement,
and the completed HTTP payload. Mutating individual witnesses in copies
must invalidate replay. Replaying a prefix never qualifies elapsed time.
Keep the interrupted history and other revisions separate.

### PL011 full-width reply encoding (#492)

In a private build change only the Arm serial reply encoder.
Keep the eight registers and every header, status, length, denial,
badge, IRQ, ring and timing rule. Compare all register words to the
existing byte codec including stale tails for lengths 0, 4, 8 and 20.
Require host integration, actual serial isolation and three consecutive
paired boots on one image, with all function, timing and authority
checks, before promotion to a new 30-boot qualification. Preserve misses.

### Serial cost by invocation order (#492)

Replay every board log in the quota campaign. Verify its stored receipt,
pressure, schedule and authority before counting it. Stratify individual,
batch and combined elapsed ticks by execution position using generation
parity, retaining 1500 measurements per cell and all 30 boots. Require the
combined interval to be the sum in the same generation. Report medians,
nearest-rank p99 and the number of waits at least 25 ms. Pin the output in
a regression test. Keep all per-boot limits and misses in force.

### Paired trace instruction clock diagnostic (#492)

In a private Arm QEMU tree compare three boots each at 8, 16 and
32 virtual ns per instruction. Require an identical image per variant,
all original pressure, authority, drain, ordering and functional checks,
and the existing wall-clock qualification path to refuse diagnostic logs.
Retain every miss. Compare publication ticks against the original copy
and exercise any candidate under ordinary timing before adoption.
Instruction counting changes the timing model. It cannot satisfy the
30-boot gate or establish physical latency.

After the three ordinary short-copy pilots met every limit, require
a fresh 30-boot paired campaign without the diagnostic launcher. Pin
the image to the ordinary pilots. No retries or pooled substitutions.
Replay the logs and require all boot, schedule, authority, fixed pressure,
cost and deadline checks before any adoption. Keep the default writer
if the series misses.

### Paired trace deadline breakdown (#492)

Use existing timestamps only after a failed one-second drain deadline.
Require one bounded record containing generation, traced direct duration,
intervening plain call or batch, traced batch including drain and total.
Retain the original fatal verdict. Reject impossible sums, overflow,
duplicate or misplaced rows and any expired row in a passing capture.
Retain older failure replay. Inject a real pause between segments and
inside the batch on separate private images. Require correct attribution
and nonzero exits. Exercise the ordinary image and host and board gates.

Run a new unchanged-clock 30-boot series on the normal writer with the
failure-only report. Keep all failures, compare archived replay and
inspect any natural expirations without inferring a phase from peer count.

### Contiguous workload under matched pool pressure (#492)

Before comparing scheduling, demonstrate the historical adjacent mode
can pass its functional gate without the paired mode's fixed pressure
receipt. Require the same 60 allocations, rejected 61st allocation,
boundary revocations, authority, budgets, trace loss and collector
recovery as the ordinary paired image. Preserve 100 alternating
individual plus 64-operation windows per mode and all four cost checks.
Reject replay of absent, duplicated, misplaced or conflicting pressure
proof. Compare three boots with the deployed writer and three with the
private short-copy pilot. Keep both earlier baselines. No adoption
without an ordinary 30-boot qualifying series.

### Paired Arm service under host placement changes (#492)

Use the original paired image and clock on a shared i9-14900KF. Rotate
three profiles across three trials each. Restrict these test processes
only to CPU 28, CPU 8, or CPU 8 with a per-task minimum utilization hint
of 1024. No changes to shared governors, reservations or priorities.
Record live QEMU thread affinity, effective utilization hints and policy.
Require one image across all profiles. Retain all functional, pressure,
authority, cost and one-second requirements. These are diagnostic pilots.
Do not mix profiles in a qualifying series or equate a hint with a
measured CPU frequency. Require three clean pilots before considering a
new campaign for a specific profile.

After CPU 28 met individual limits and missed batch p99 on all three
boots, run the remaining combination with the same per-task hint on
CPU 28 on the same image. Keep these three additional boots separate
from the rotation and require all the same checks.

### Caller-funded serial status with fixed pool pressure (#492)

Rebase the private status transport onto the full-width serial driver
and retain the ordinary production build. Reuse the existing IRQ
reservation. Before timing, require agreement of all 20 response
bytes with a full status exchange and rejection of long, empty and
high-bit requests with zero data. Check ownership on compact requests,
including foreign slots, and preserve full-frame processing. Verify
one IRQ binding and all three 2/50 ms reservations. Run three pilots
each on the ordinary and short writers, with 100 alternating pairs,
fixed allocation pressure, authority and loss recovery. Keep lab
markers ineligible for release. Explicitly exercise receive interrupts.
An unsupported change in budget attribution cannot qualify by timing.

### Trace series launch identity (#492)

For the no-guest Arm trace modes bind both QEMU input files to the
measured run. A concurrent rebuild after staging must not alter either
selected file. Require cleanup on both normal and failed paths. Preserve
earlier timing and authority reports but require 30 matching loader and
system hashes for a qualifying series. Reject missing, malformed,
duplicate or misplaced labels and mixed images even with distinct valid
timings. Record the receipt from the same bounded read as the log hash.
Verify real launches against independently hashed inputs, exercise the
ordinary 30-boot gate and offline replay, and preserve all cost misses.

### Serial dispatch order under trace pressure (#492)

In private Arm pressure builds count requester yields after each of
100 shared notifications. Compare three boots each with serial at
100 and 155, between collector 160 and requester 150 for the second
case. Verify effective binding requests after successful SetSchedParams.
Retain the 2000/50000 reservations, service protocol, syscall ordering,
ordinary pressure, loss recovery, alternating control, one-second drain
and every existing cost. Preserve misses. Count zero and nonzero yield
generations separately. Any miss rejects promotion. Exclude diagnostics
from qualification even when they pass costs. Recheck receive, denial
and quota behavior at the changed priority.

### End-to-end paired drain cutoff (#492)

The paired wait must stop yielding when the original direct request's
one-second deadline is reached, including intervening work. Keep the
existing elapsed verdict and fail even if tail catches up late. Measure
time before the wake and after its return, yields and unfinished drain
on failure. Check generation, ordering and arithmetic against the
existing timeout evidence. Older failures remain readable. Reject
priority experiments and timeout rows as successful qualifications.
Withhold a real wake after a plain batch in a private build, check
failure at the first observed cutoff and retain the timing evidence.
Test the unaffected batch-only path. Repeat the paired series on
ordinary images and retain the existing cost and scheduling gates.

### Corrected dispatch-order controls (#492)

Initial static priority assumptions came from the image metadata.
After the missing scheduling receipt, inspect the compiled descriptor.
Use collector 235 and requester 150 throughout, and compare serial
100, 155 and the actual default 225 with three boots each. Preserve
the original diagnostic failures. Keep the observer, schedule, costs
and one-second limit fixed for the comparison. Check RX on 155.
For release builds align the two stale image entries with the static
descriptor. Require the existing binding receipt to check priorities
150/225/235 as well as budget, refill and successful installation.

### Arm general-register serial transport (#492)

Compare identical pressure launches with ordinary code generation,
general registers for the serial driver alone, requester alone and
both. Check disassembly of both objects, unchanged authority, full
message semantics, grants, ordering, schedule, 100 generations,
loss recovery and deadline. Three boots per variant. Retain all
failures, compare direct, batch and combined costs and run the
IRQ and negative protocol checks on the driver candidate. Check
whether kernel floating-point ownership changes actually occur on
the request path with a separate diagnostic before attributing timing.
Do not promote a timing miss or qualify instrumented boots.

### Serial runtime closure (#492)

The first driver-only diagnostic still crossed the kernel FPU owner
path on essentially every call. Inspect the final linked memory helpers.
Build a private Arm-only serial runtime from the same source with
general registers, leaving all other PDs unchanged. Repeat three
ordinary pilots, RX, driver ELF inspection and ownership observation.
Keep earlier failed attempts. Reject any claim of an FPU-free service
unless the actual marked request path confirms it. Existing cost,
scheduling, loss and authority limits apply.

### Explicit serial FPU disable (#492)

Compiler changes did not stop the observed kernel owner calls. In a
private pressure build link the Arm serial PD with only general-register
memory helpers, and have root set and read back the supported FPU disable
flag before resume. Verify the linked code, successful PD startup,
unchanged status, RX and denial paths and zero serial owner requests
during the 400 measured windows. Compare three uninstrumented boots with
every existing limit. No kernel modification or authority expansion.

### Requester and serial FPU policy (#492)

With zero observed serial owner calls, also build the isolated pressure
requester with general-register code, including its private spawn,
authority and memory dependencies. Read back both flags. Require zero
observed owner calls for either participant, guest progress, unchanged
child authority and full protocol. Repeat three ordinary pilots, IRQ
checks and all existing limits. Do not change the child or guest flags.

### Constant trace writes with disabled FPU (#492)

The two integer-only endpoints reduced observed absolute medians but
missed the direct cost in all three ordinary pilots. Cross over plain
and inline fixed-length append in that exact configuration on CPUs
28-31, alternating which executes first in three pairs. Preserve
message bytes and wrap/loss semantics, recheck both final ELFs, require
consistent image hashes per variant, pressure checks, scheduling and
every unchanged deadline and cost. No pooling across variants.

### CPU-matched unmodified control (#492)

The original group used CPUs 28-31 while both FPU-disable policies
used CPUs 12-15. Run three additional unmodified boots on 12-15 in
the same private workspace with the same toolchain. Check complete
image identity, baseline, traced medians, tail, functional failures
and integration costs. No claim of causality from nonconcurrent groups.

### Paired null workload sensitivity (#492)

For each verified identical control boot, keep both timings of a generation
together. Exchange A and B in either both or neither of each consecutive
odd/even pair, with the same exchange in direct and batch. Count joint
strict p99 misses across all 2^50 assignments. Compare a small instance
against exhaustive sorting with ties and exact 110% boundaries. Refuse
unverified inputs. No cost credit or change to the release series.
