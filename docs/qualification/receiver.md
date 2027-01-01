# Independent guest state import and durable cold recovery

[Pipelined QMP receiver readback](dec27/live-qmp/) reduced final scan
time in three matched trials. All six application receipts missed the
five-second deadline. The report separates scan time from guest impact.

See [cancellation before first resume](dec24/intent-cancel/README.md) for the surviving-controller case.
For committed ARM receiver loss after a storage grant, follow [the cold recovery procedure](dec24/grant-recovery/README.md). A trusted local supervisor needs both process exit and verified storage revocation before it can retire a grant. Dispatch intent blocks this path.

December 20, 2026. Use the [lab dependencies](runbook.md),
[acceptance criteria](acceptance.md) and [TCB limits](../TCB.md).
The tested profile is one Buildroot guest with 512 MiB RAM, one vCPU,
GICv2 and emulated block, net and console devices. Both boards are
QEMU 10.2.1 virt-10.2 Cortex-A57 TCG with 2 GiB each and the four-board
SDK's qemu_virt_aarch64 MCS release kernel. All processes run locally.

## ADR · keep the execution boundaries separate

|Test|Boundary|Success means|
|---|---|---|
|Independent import|One fresh seL4 boot consumes just the guest artifacts|Registers, emulated queues, interrupt data and RAM match. The new guest stays stopped.|
|[Independent execution](execution.md)|Separate test-only receiver after local source exit|Live shell, memory, durable writes and existing TCP flow survive a new board boot.|
|Planned handoff|QEMU transfers the entire board while the harness copies the disk separately|The original shell, memory token, uptime, writes and TCP challenge survive.|
|Crash recovery|The active QEMU process dies after a post-transfer sync|A third board boots cold from the latest durable disk under a new epoch. Process memory and network sessions are lost.|

An outer migration stream includes states unavailable to an EL0 VMM.
It remains the execution control. Blindly injecting an IRQ from an occupied
list register risks duplicate delivery. The independent receiver refuses
that case. Keep general activation disabled until an atomic cut covers FP/SIMD, pending
faults and replies, hardware interrupt state, timer delivery, outstanding
backend work and full negotiated device state. A second Linux login would
show a cold boot and cannot validate an independent resume.

## Reproduction

Use an isolated Linux checkout. Each test replaces board outputs. Use
the [runbook](runbook.md) for SDK and tool setup. Keep the developer
keys, all evidence and temporary files private. Retention requires roughly
577 MiB extra per snapshot. Allow space for a temporary 2 GiB receiver
memory file, the frozen source image and temporary QMP extent files.
The receiver now hashes those dumps in guest order and checks the full
length and instance token without retaining another assembled ram.bin. The first command needs no retained
files. Run the following commands serially.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
make qualification-checkpoint-import
make qualification-checkpoint AOS_KEEP_CHECKPOINT=1
```

Set `export_run` to the **second** printed evidence directory. Preserve
the exporter's trusted event log separately from the files being moved.
For this same-host test use the following commands after the export ends.

```sh
export AOS_CHECKPOINT_DIR="$export_run/sensitive-checkpoint"
export AOS_MANIFEST_SHA256=$(jq -er 'select(.event.sensitive)|.event.manifest_sha256' "$export_run/events.jsonl")
make qualification-checkpoint-load
unset AOS_CHECKPOINT_DIR AOS_MANIFEST_SHA256
```

Publication stages and syncs all six files with mode 0600 before renaming
the containing directory and syncing its parent. The loader requires a
private directory owned by the caller, pins it by file descriptor, opens
fixed names without following final symlinks, rejects hard links, verifies
sizes and hashes and boots against a disposable disk copy. Linux /proc
must be mounted. The manifest pin verifies artifact identity. A controller
that can replace both the pin and input already has full authority. No
network credential, storage lease or portable kernel capability is implied.

```text
source VMM --private pages--> trusted lab controller --verified bundle--> private staging
source QEMU reaped before direct import                         |
                                                               v
fresh root --local frame map--> stopped VMM <--host writes while QEMU paused
                                  |            |
                        TCB / vCPU readback    +--> fresh libvmm queues
                                  |            +--> GICv2 software state
                                  +--> block virtualizer --> driver --> copied disk
```

[Receiver code](../../xtask/src/qualification/handoff/checkpoint/import.rs)
uses a shared QEMU RAM file only in the explicit stopped import mode.
It unlinks the file after opening. The host has full emulated memory
access. Root publishes destination-local frame addresses on a VMM-only
page. The host excludes both control pages and requires 256 unique
aligned frames. Trust in the local VMM is essential. No controller may
run against hostile tenant data or a live fleet. This diagnostic
configuration adds no formal assurance.

### v5 layout

[The ABI](../../kernel/agentos-root-task/include/contracts/guest_export.h)
pins the SDK layout and the single-vCPU libvmm distributor map. Require
the same build inputs on both sides. The harness checks the following
little-endian files. Treat a change of SDK or layout as incompatible until
requalified. Earlier v2 through v4 fixtures are historical evidence.
See [v5 results and the bounded source retry](queue-cut.md). Older pins
cannot make old layouts compatible.

|File|Size and semantics|
|---|---|
|manifest.json|Instance, component hashes, register counts, memory geometry, counter frequency and frozen guest ticks. `restorable` stays false.|
|ram.bin|512 MiB in guest frame order. Source physical addresses are excluded.|
|cpu.bin|480 bytes. 36 user words followed by 24 seL4 vCPU register words.|
|devices.bin|560 bytes. Three 23-word records followed by six MAC bytes, carrier and negotiated STATUS bytes. GPA ranges cover descriptor, available and used rings including event fields.|
|interrupts.bin|4656 bytes. 4096-byte GICv2 distributor, version, four list register shadow IDs, backlog length and 64 slots. IRQ IDs are encoded as ID plus one with zero for unused. No callback pointers.|
|disk.raw|64 MiB. Instance marker at 1 MiB. Only the handoff destination writes the additional marker at 2 MiB.|

[The VMM](../../platform/guest-vmm/guest_vmm.c) detaches the fresh guest's
SC before readiness. It validates device bindings and disjoint ring ranges,
reconstructs pointers from local mappings and reads sector 2048 through
its own block client before setting DRIVER_OK. The input register, device
and interrupt bytes are cleared before re-export. The host compares
digests and obtains a second full RAM dump via QMP. Only then does the
VMM translate CNTVOFF. At the new pause instant, physical counter minus
offset modulo 2^64 must equal the frozen guest ticks. CNTV_CVAL must match.
The SC stays detached. A failed validation can be retried before applying
state. A partial apply requires disposal of the receiver.

## Evidence

* [Direct import](dec20/checkpoint-import-ogR7IE.json) took 35.555 s for
  the full test including both builds and boots. It checked an incorrect
  disk instance, overlapping queues, a frequency mismatch, altered GIC
  identity and occupied list register. Positive samples had no pending
  queue entries. Backlog reconstruction with nonempty queues remains unproven.
* [Retained export](dec20/checkpoint-kMWBKK.json) and a [separate
  load](dec20/checkpoint-load-GyhE3e.json) passed. The latter started no
  source. Receiver counter 305748853 minus offset 18446744072492805526
  gave 1522494943 guest ticks after wrapping. CVAL remained 1526974332.
  Full-file hashes before and after loading matched.
* The loader refused a [wrong pin](dec20/checkpoint-load-0erPpQ.json),
  [linked CPU file](dec20/checkpoint-load-KXEGYD.json) and two [damaged](dec20/checkpoint-load-SihHT5.json)
  [CPU inputs](dec20/checkpoint-load-jCnAUX.json) before starting QEMU.
  The private test inputs included a 479-byte truncation and same-length
  corruption. Only the refusal is a pass for these negative tests.
* Earlier [v2](dec20/checkpoint-import-6b1VUD.json) and
  [v3](dec20/checkpoint-import-okkfOk.json) results record the initial
  independent import and the clock and block checks.

## Durable recovery experiment

Run these in order. Use a fresh checkout if a previous build was interrupted.
Keep retention off for the fault matrix. Only the pinned offline test
consumes an existing snapshot. All other commands generate their own
instances. The standard integration suite now calls the checkpoint probes
without retaining sensitive data by default.

```sh
make qualification-fast
make qualification-cluster
make qualification-failures
make qualification-checkpoint-idle
make qualification-checkpoint-abort
make qualification-checkpoint-quorum
make qualification-checkpoint-loss
make qualification-checkpoint-recovery
```

The [coordinator](../../xtask/src/qualification/quorum.rs) matches
the leader endpoint to its launched process using an agreed term and
member list. An early implementation used the position in the status
array. That order differed from launch order during tests. The new
[ordered events](dec20/cold-order.jsonl) show the second process killed
and an election from term 2 to 3 with a new leader ID. The harness then
stops one of the two survivors, requires a linearizable read to time out
and rechecks ownership after the process resumes. The credential and
cooldown boundaries from the [earlier tests](followup.md) still apply.

The [post-write test](../../xtask/src/qualification/handoff/checkpoint.rs)
begins with a planned quorum-backed whole-board migration. Once the
target acknowledges a synced second write, the harness kills it. After
both processes have exited the harness checks every disk byte against
the expected image and stages a separate copy. Only then does the
controller change the epoch.

```text
target-2 -> fenced-2 + durable disk hash -> recovered-3 -> released
               |                            |
               +-- reject old disk          +-- reject second claim
                                            +-- reject target-2 release
```

The controller stores the observed target disk hash with the fence and
compares that hash and the fenced epoch in the next transaction. The
client rejects a premature claim, a claim with the pre-cut hash, a duplicate
and a stale release. The recovery node boots a new kernel, gateway and
console session, checks that /tmp/w, /tmp/data and /tmp/fetched are gone,
reads both tokens from vda, writes a third at 3 MiB and pings the gateway.
After shutdown the host checks the entire third disk and both originals
before releasing ownership. No old TCP connection or RAM is preserved.

|Case|Observation|
|---|---|
|[First post-write crash](dec20/checkpoint-recovery-ZF25Di.json)|24.664 s from kill request to service challenge.|
|[Verified election and crash](dec20/checkpoint-recovery-cj5fN6.json)|3.478 s planned suspend to resume acknowledgement, 7.431 s to complete the challenge. Then 24.452 s from crash to successful cold challenge.|
|[Planned move](dec20/checkpoint-quorum-JXU7sl.json)|3.623 s to resume acknowledgement, 6.317 s to challenge.|
|[Loss before activation](dec20/checkpoint-loss-hqlTKy.json)|No surviving writer or automatic fallback. The stale claim failed.|
|[Idle](dec20/checkpoint-idle-cgC6k3.json) and [abort](dec20/checkpoint-abort-1rf0mR.json)|2.877 s and 1.332 s to acknowledgement respectively. Retain the [idle workaround limits](followup.md).|
|[Cluster](dec20/cluster-6mD70g.json) and [interruption](dec20/interrupted-1zPJFc.json)|Local no-disk placement and interrupted handoff passed.|
|[Gateway outage](dec20/partition-HQEPak.json), [volatile restart](dec20/recovery-i4YR9m.json) and [storage exhaustion](dec20/storage-pFVnCh.json)|Management survived gateway loss. Cold boot lost volatile data. A full fence receipt store prevented activation.|

The fence is a local process wait reported by a privileged controller,
with disposable etcd data. A surviving controller has access to the
latest raw disk on the same host. No physical power fence, failed disk,
independent controller takeover, replicated volume, new host placement
or credential rotation was tested. With unknown writer state or a missing
latest volume, hold the workload offline. Do not revert the owner record
or attach a stale disk. The 120 s check applies to this local experiment.

The [third post-write trial](dec20/checkpoint-recovery-vKOGva.json)
measured 22.993 s from kill request to cold service after integration
wiring. The [fast suite](dec20/fast-oSm80t.json) and a second [offline
load](dec20/checkpoint-load-nivF6O.json) passed. The 13 changed
implementation files in the [source record](dec20/receiver-source.sha256)
matched the final receiver and recovery lab at b0ec8537f6. Verify those
hashes in a checkout of that commit. The subsequent pressure-test change
also edits root scheduling under a separate test flag.

The [45 board records](dec20/import-gate.txt) are from a successful
`make gate QEMU_TEST_TIMEOUT=300` on the first stopped-import development
snapshot. It included host tests, with remoteos-sdl skipped. These default
boards omit the diagnostic export flags. The v4 changes ran through the
specific scenarios above and a fresh host and policy check. The entire
expanded integration sequence was not repeated as a single invocation.

For private logs and command transcripts see
`_build/evidence/dec20-import/` in the shared checkout. An early Rust
compilation error in imp1.log preceded all successful imports. Logs record
modified scratch checkouts and absolute paths. The harness ran in short
local clones with matching submodules. Only receipts and selected
metadata belong in version control. Both deliberately retained test
snapshots were discarded after validation. Reproduce with a new instance.

### December 20 streamed receiver checks

For current builds see [receiver volume observations](dec27/import-volume/).
A generic rejection alone cannot establish that the receiver read the
staged volume. Preserve both read samples with the original guest and
resource records when evaluating live campaigns.

The [structural refusal experiment](dec27/reject-poll/) times the
remaining invalid submissions separately. Each now requires a cleared
volume sample after the receiver is paused. Keep the default 250 µs
controller sleep. Bounded immediate polling did not consistently reduce
this part of the handoff.

[Independent stopped import](dec20/checkpoint-import-B8ev6j.json)
matched both RAM digests and left activation disabled. A separate
[retained export](dec20/checkpoint-TxCOHG.json) loaded on a
[fresh board](dec20/checkpoint-load-SWTi9U.json) using the trusted
manifest digest from the exporting run. For each negative case we copied
the private bundle into a fresh mode 0700 directory, retained the original
manifest pin and replaced byte zero of the indicated file with 0xff
after checking it differed. Both [disk](dec20/checkpoint-load-aW2Gb8.json)
and [RAM](dec20/checkpoint-load-uf4fU6.json) were rejected by component
name before any QEMU launch in the load run. The private test snapshots
were removed after validation. To reproduce, generate a fresh bundle
with the commands above and run `make qualification-checkpoint-load`
on each separate copy with the same trusted pin. Never alter the source
bundle or reuse a failed staging directory.

## Exact import buffers

The [controller](../../xtask/src/qualification/handoff/checkpoint/import.rs)
previously hashed local files, closed them and reopened the same names
to populate the paused receiver. The independent re-export checked the
result later. A changed file could therefore reach the device or
register importer before detection.

The new path reads each fixed object once into a bounded buffer. It
requires 480 CPU bytes, 560 device bytes and 4656 interrupt bytes.
It rejects nonregular files, final symlinks, size mismatches, trailing
data and incorrect digests. Only those checked arrays supply the
register and device submissions. The controller checks QMP pause and
streams 256 frames of 2 MiB through one buffer, updating SHA-256 in
guest order as it writes the same bytes at receiver-selected offsets.
It checks EOF, compares the final digest and confirms pause before
submitting any state. This avoids reopening RAM or buffering another
512 MiB. Independent re-export and disk verification still apply.

A RAM error can leave a partially populated, unusable receiver.
Discard that process without dispatch. Source exit may already have
occurred. Never treat an incomplete import as a release or authorize
an automatic rollback from this local failure. Host mappings, QMP,
the controller, private scratch and manifest trust remain privileged.
Pause observations cannot exclude concurrent tampering by the host.

### December 20 import tests

The [receipts](dec20/import-buffers.jsonl) correspond to the
[source hashes](dec20/buffers-source.sha256) on 6cdbc2d481.
Use the export and load commands above. Export r4KjLn published a
private checkpoint. In liKz0v a new receiver matched the RAM, CPU,
device and interrupt digests without a source boot or execution
grant. Load took 11.805 s including build and startup. The export
suite itself includes a whole-board transfer. Only the later load
establishes independent stopped import.

To repeat the five file controls, copy the owner-private checkpoint
into a fresh private directory, retain the original manifest digest
and change the last byte of just one component in the copy. Set it to
1 if zero, otherwise 0. Repeat load separately for cpu.bin, devices.bin,
interrupts.bin, disk.raw and ram.bin, restoring each copy before the
next run. Require the matching component error. All five failed at
the input stage. Never commit snapshots or application data.

For the second integrity boundary, eMB3PS used a disposable warm
writes run on CPUs 10,12,14,16 with seven short services and native
IPC. A test operator with the same UID watched events.jsonl for
`staged` after source exit, then changed offset 536870911 of the
worker's private ram.bin from 0 to 1 before it was consumed. The
receiver returned `modified ram.bin`. No verified-buffer, commit or
dispatch event appeared and the guardian reaped all children and
removed scratch. A missed injection window is inconclusive. The unit
test also covers truncation, extensions, wrong digests, symlinks and
noncontiguous frame order.

Two [sampled activations](standby.md#host-cpu-observations-during-receiver-activation)
used the same warm writes profile. [Raw samples](dec20/import-samples.jsonl)
use the same host clock as the TCP measurements.

|Run|CPU mask|Dispatch ms|Callback ms|Write gap upper ms|Shell ms|Minimum IPC rounds|
|---|---|---:|---:|---:|---:|---:|
|ax5RFV ordinary|2,4,6,8|3267|4010.238|4390|6439|1344|
|szhSgz spare|24,26,28,30|3440|5512.693|5979|8776|784|

Both passed integrity, ongoing write, TCP, IPC and ownership checks.
The spare missed the callback goal by 512.693 ms. In that trial the
last data to SYN span was 1461.219 ms with 5.623 ms recorded host
run queue wait. Neither test supports a guaranteed service bound.

## Replacing a receiver after a bad RAM transfer

The Linux qualification target uses the existing three-slot admission
protocol, separate paused receivers, native IPC pressure, one in-flight
TCP transaction and the guest write stream. Allow 512 MiB more private
scratch than the spare test. Use an idle checkout and the same SDK,
guest artifacts, etcd and QEMU as the other warm writes trials.

```sh
AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_RECEIVER_CPU=1 \
  make qualification-checkpoint-spare-corrupt
```

The test controller syncs and verifies a second private RAM file before
reaping the source. A running source and a successful replica check
alone cannot authorize the spare. The existing quorum transition binds
the guest state, image, disk and clock to one staged transfer. Only
then does the fault injector flip the final byte in the primary RAM file.
It uses a single owned regular-file descriptor and the ordinary 256-frame
importer against the real paused destination. The test requires a digest
mismatch. An I/O error, short stream, trailing data or invalid frame map
cannot count as this refusal.

The controller confirms pause, checks the private switch is idle,
reaps the failed process and checks all three disk hashes. After a
stale rollback attempt is denied and quorum confirms staged ownership,
the controller checks the second file against the original digest
again and replaces the bad file by rename. The spare uses its own
frame map and the ordinary importer, including full readback. The
commit still requires the staged digest. Compare the primary and
spare process IDs in events.jsonl, then check for one dispatch, the
guest callback, continued disk prefix, challenge and final release.

To exercise double corruption in a disposable lab, observe
`replica-verified` in events.jsonl. Change the last byte of the worker's
private ram.replica before the second verification. Require the primary
rejection followed by a replica error, no selection or dispatch and
no remaining descendants. A missed window establishes nothing. Leave
the record staged on error. A controller cannot infer a new owner
from the absence of a writer.

This experiment injects one specific failure. It does not enable
automatic retries in other paths. Both RAM copies depend on the same
host and filesystem. The controller, owner UID, storage and all QEMU
instances share the existing lab trust boundary. The disk, device,
interrupt and CPU state have no new independent redundancy here.

### Replica observations

The [receipt extracts](dec20/spare-replica.jsonl) and
[host samples](dec20/spare-samples.jsonl) cover the [pilot](dec20/replica-pilot.sha256)
and [final](dec20/replica-source.sha256) builds. The final injector
requires one link and uses one descriptor for the mutation and
import. Only a typed digest error qualifies as the expected rejection.

|Run|Path|Dispatch ms|Callback ms|Write gap upper ms|Shell ms|Records|IPC rounds minimum|
|---|---|---:|---:|---:|---:|---:|---:|
|iQwVEW|Pilot primary corruption|3958|5475.178|5969|8212|13|1168|
|vzaXYS|Final primary corruption|4962|7390.035|7886|10369|13|704|
|UYY6t8|Final spare without RAM corruption|3068|3911.693|3954|6599|15|1232|

Each activation used the original staged cut, dispatched the recorded
spare once, preserved the in-flight request and acknowledged prefix,
and released the third slot. Both primary corruption runs missed the
five-second callback goal. Their CPU masks and host load differed,
so these data cannot isolate the cost of copying the replica.

In uBc5Ri and sqD5Gv an external same-UID lab operator changed the
replica's last byte from zero to one after initial verification.
Both reported the primary digest rejection and then
`staged RAM replica changed`. Neither reached replica selection,
commit or dispatch. Cleanup reported zero remaining children and
scratch removal. No test exercised independent physical storage,
survival across host failure or a general controller restart.

## Verifying attached standby storage

A staged raw image has three relevant identities in the warm lab.
The quorum cut binds the expected content digest. The controller
retains the descriptor it used to create the standby volume. The
emulator opens the file for the guest. A pathname can be replaced
with an identical copy while the emulator keeps using the original.

The [standby verifier](../../xtask/src/qualification/handoff/checkpoint/warm.rs)
checks the length, unique link, device and inode before and after
hashing 64 MiB with positional reads on the controller descriptor.
The copy cursor stays intact. Linux additionally requires the same
device and inode among the paused QEMU child's open files via procfs.
QMP checks the one writable raw backend, configured name, capacity
and flush policy. The controller checks pause around the read and
rechecks the volume before committing and after the commit barrier,
before linking the switch. A restricted procfs view can prevent
qualification. Only Linux provides this additional attachment check.

This assumes an honest QEMU, host kernel, private scratch and trusted
host operator. Descriptor presence alone cannot establish how a
malicious emulator serves requests. These observations cannot exclude
a concurrent host write after the check. The harness still verifies
guest readback, the complete disk delta and the frozen source. No
guest or PD receives a host file descriptor or inspection authority.

### Disk fault trials

In a private Linux checkout with the existing warm test dependencies
and enough space for three boards, run these commands sequentially.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
unset AOS_RECEIVER_CPU
AOS_RECEIVER_CPU=1 make qualification-checkpoint-spare-disk
make qualification-checkpoint-disk-after-commit
AOS_RECEIVER_CPU=1 make qualification-checkpoint-warm-writes-spare
AOS_RECEIVER_CPU=1 make qualification-checkpoint-spare-corrupt
```

The first test flips the final byte on the paused primary after its
copy passed verification. Only a content mismatch qualifies as the
expected rejection. The controller verifies the NIC is idle, reaps
the primary, verifies the original and transfer disks, checks staged
ownership and uses the already admitted spare. Check the rejected PID,
spare PID, original cut, commit, final volume check, single dispatch,
acknowledged prefix, existing TCP transaction and release of slot 3.

The second test injects the same fault after commit. The controller
must observe the mismatch while paused, keep the NIC disconnected,
reap the receiver, reject stale rollback and confirm target-2 ownership.
Neither a release nor a restart is authorized by the failed activation.
The other commands exercise ordinary spare replacement and bad RAM.
All trials use private regular files on the same host.

### Cold restart before first dispatch

Run in separate clean build trees or one command at a time.

```
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-disk-recovery
make qualification-checkpoint-disk-uncertain
make qualification-checkpoint-disk-after-commit
make qualification-checkpoint-warm-writes-recovery
```

The first two trials continue from the same committed disk fault. The
trusted lab controller owns both QMP paths throughout. It waited for
source exit before staging, held the destination paused off-switch
through commit, detected a digest mismatch and waited for destination
exit. A missing activation key alone cannot establish this history.
Never apply this protocol after losing that controller or its evidence.

For recovery the controller verifies both frozen disks and reconstructs
the complete expected contents from the instance and sequence numbers.
It syncs and verifies a third private copy and verifies the original boot
inputs. With one voter already dead it pauses a second, requires a
linearizable read to time out, resumes the voter and confirms ownership.
No mutation is submitted during that outage. One transaction compares
target ownership, the source cut digest, the commit audit record and
absence of a claim, target fence or recovery entry. It binds the target
fence to the frozen disk hash and creates the epoch 3 owner and audit
entry. A wrong cut and replay must fail. An ambiguous outcome stops
the run. Only confirmed admission permits a new boot.

The Buildroot guest checks all record sectors, a zero target-marker
sector and missing volatile files, writes a new marker and pings a
new private gateway. The previous TCP session and RAM are lost.
The host compares the full resulting disk and unchanged origins before
release. The uncertain trial kills a decision process after its durable
claim. That claim must exclude recovery even without a permit response.
After possible activation use the later durable volume and the separate
active-writer protocol. This local experiment cannot fence remote writers.

### Bounded disk pre-copy

On Linux use the independent Buildroot receiver with a 64 MiB private
raw volume. Run each trial in its own build tree or in sequence.

```
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-disk-precopy
make qualification-checkpoint-disk-budget
AOS_RECEIVER_CPU=1 make qualification-checkpoint-disk-precopy
make qualification-checkpoint-warm-writes
```

The source QEMU retains the only executing guest during both online
passes. The controller reads the source through a read-only descriptor.
It compares 64 KiB ranges, writes differing 512-byte sectors to the
paused standby and syncs the result. It checks the paused state, idle
NIC, private file identity, receiver attachment and full digest at the
start and end of each successful pass. The seed includes the instance
marker. Refresh follows at least three acknowledged guest writes.
Require a later source write before the first suspend attempt.

The online digest describes the bytes sampled during that pass. The
guest may change previously scanned sectors. An online image cannot
authorize takeover. After suspend, the lab still produces a complete
independent frozen transfer file and RAM export. After source exit,
it compares the verified file to the standby and applies only remaining
differences. Require the final digest and the usual paused-volume
checks on both sides of the ownership transaction. A failed final
reconciliation leaves the workload stopped. Do not activate either
machine on a guess about ownership.

The regular refresh and final pass each allow 1 MiB of changed sectors.
The budget probe allows one sector on refresh, rejects the next change,
checks continued source progress, reaps the standby and cancels its
reservation before challenging the original shell. It stops the writer,
verifies the disk and releases ownership after exit. This probes bounded
refusal under an artificially low limit. It does not measure sustainable
dirtying rates.

For each complete pass the comparison alone reads 128 MiB. Digest and
attachment checks add I/O. Event delta_bytes measures positional writes
to the standby, excluding the independent transfer file. Seed and refresh
timings include pre- and post-checks. Final timing includes the scan,
patch and sync, excluding surrounding verification. No network transport,
kernel dirty log or RAM pre-copy is involved. RAM remains stop-and-copy.

### Private block receiver process

On Linux, in an isolated checkout with the same prerequisites as the
bounded disk pre-copy trial, run these commands sequentially.

```
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-replica
make qualification-checkpoint-replica-lost
make qualification-checkpoint-replica-cut
make qualification-checkpoint-replica-slow
make qualification-checkpoint-warm-writes-recovery
```

The [block receiver](../../xtask/src/qualification/replica.rs) is a
one-use xtask process. The controller launches it after reserving
source epoch 1 and before starting the background writer. It gives the
child one endpoint of an unnamed Unix stream, an empty private directory
and a workload ID through the launch environment. The receiver checks
Linux peer PID and UID against its parent and effective UID. The parent
keeps the other endpoint. There is no listener. A connection is scoped to
one workload and one epoch. A local identifier alone confers no access.

The receiver creates its own replica file and alone writes it. The
controller keeps an in-memory shadow and sends only changed sectors.
The receiver never needs to open the source or any QMP path. Exclusivity
relies on cooperative processes, private scratch and a trusted host.
The launcher and receiver run under the same UID. This process split
provides no security boundary against a hostile process with that UID.
The receiver has no store credentials in its protocol and grants no
dispatch rights. Physical storage fencing and authenticated remote
transport remain open.

#### AOB1 format and lifetime

The fixed 32-byte binding contains four magic bytes, 16 ASCII hexadecimal
workload bytes, an eight-byte source epoch and a four-byte sequence
starting at 1. Integers are unsigned big endian. A one-byte final flag
and a four-byte count precede ordered pairs of four-byte sector index
and 512 bytes of payload. The source finishes each update with the
32-byte SHA-256 digest of the intended 64 MiB image. Limit a connection
to five updates. Check ranges, strict ordering, count, binding and the
entire synced replica before echoing the binding and digest. A failed
update can leave a partial file. No partial file is eligible for import.

The final pass runs with the board frozen, concurrently with guest
export. The receiver creates and syncs a separate seal containing the
binding and digest and syncs its directory before replying. The lost
reply case injects process exit 86 at this point. Require EOF, the
expected child status, exact seal, full disk readback and agreement
with the frozen source. Never resend a final update on ambiguity.
Only publish target.raw after the export and block worker both succeed.
The subsequent quorum transaction compares reserved ownership and
binds the full cut including the disk hash after source exit. The local
seal itself cannot authorize activation or restart.

The cut trial closes the sending direction halfway through one sector.
The slow trial paces one 512-byte sector per round with a three-second
delay and requires more new guest bytes than acknowledged bytes in
each of three consecutive rounds. Both require receiver exit without a
seal, no published disk, standby cancellation, stale promotion refusal,
continued source identity and disk verification before normal shutdown.
The slow case measures a deliberately constrained local path. These
trials still scan a full file, keep a 64 MiB shadow, copy the final
image into the paused standby and stop the guest for RAM transfer.

### Direct RAM pre-copy on ARM virt

Use the Linux prerequisites for the private block receiver above.
The source and standby are independent seL4 boots. Run one scenario
at a time per build directory. The fault trials deliberately damage
only a private paused board's guest RAM.

```
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-ram-precopy
AOS_RECEIVER_CPU=1 make qualification-checkpoint-ram-precopy
make qualification-checkpoint-ram-reject
make qualification-checkpoint-ram-late
make qualification-checkpoint-replica
```

The [host controller](../../xtask/src/qualification/handoff/checkpoint/precopy.rs)
has QMP access to both boards and direct write access to the paused
receiver memory. This trusted diagnostic path can bypass guest isolation.
Do not expose the sockets, backing files or logs to workloads. The
trusted VMM and root task must describe the correct private frames.
Range, alignment, uniqueness and exclusion of the control and interrupt
pages cannot independently establish ownership of physical memory.

1. Reserve the receiver and start the disk replica and guest writer.
   Take a short suspension to read the v5 export page. Pin the ordered
   guest map of 256 independent 2 MiB frames. Resume the guest before
   collecting any RAM. The new board stays paused with no switch link.
2. Read the running source in guest order via QMP spans up to 32 MiB.
   Copy all 512 MiB into the receiver's own validated frame map.
   Hash the source stream independently and compare an ordered readback
   of the receiver. This running image may be inconsistent.
3. Check the previous digest before refreshing. Compare each 4 KiB
   page and write only differences. Check the complete result again.
   Require writer progress and a running source. There is no kernel
   dirty bitmap. A page that changes twice between passes can compare
   equal. Byte counts describe writes to receiver memory only.
4. Suspend again. Retain the interrupt checks and bounded retries.
   Freeze the source board, check that both frame maps are unchanged
   and reconcile one last time during the final disk barrier. Require
   independent readback before source exit. Only the final digest enters
   the ownership cut. The two running images have no activation authority.
5. Require a fresh check of the map and every byte before handing the
   import to the VMM. There must be no assembled ram.bin. Preserve the
   original device, timer, queue, negative import and post-import QMP
   checks before committing ownership. The normal control command
   continues to use the assembled stop-and-copy path.

The early fault flips the final guest byte after seeding. Require a
specific digest rejection before refreshing, no sealed disk, cancellation,
continued source shell identity and later verified writes. The late fault
flips the first byte after source exit and staged ownership. Require the
receiver to remain paused and disconnected until reaped, stale rollback
refusal and staged-1 ownership. Treat this outcome as unavailable.

The layout pause measures the CC suspend request through the resume
reply. Each RAM pass includes checks and digest costs. Dispatch and
callback timings start at the final suspension sequence for pre-copy.
The full-copy control includes its earlier rehearsal in that interval.
Use the independent write-visibility bounds to assess service effects.
QMP dumps can stall emulated execution. Reduced writes alone cannot
establish reduced downtime or a portable live migration mechanism.

### Live FP state

Run the following on the ARM qualification host with clang and lld.

```
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-board
make qualification-checkpoint-fp-damage
make qualification-checkpoint-fp-guest
make qualification-checkpoint-fp-reject
```

The private switch serves a static user process to the same Buildroot
kernel and initrd. The process sets 32 distinct Q registers, FPCR and
FPSR. The cut must see its EL0 spin PC and both instance tags. A shared
control byte releases the loop after resume. The host checks the hash of
the resulting 528 bytes. Damage clears only Q31 after whole-board restore
and requires that precise alternate hash.

**Critical M6 blocker in v5.** The captured 36 user and 24 VCPU words
in guest_export.h omit this register bank. The v0.8.0 release SDK has
HAVE_FPU enabled. In the repository seL4 pin e60776ac,
include/arch/arm/arch/64/mode/machine/fpu.h saves this state privately
in the TCB. src/arch/arm/object/tcb.c has no architecture transfer
implementation. Never inspect kernel memory to fill this gap. Restrict
independent execution to disposable experiments. The whole-board
control includes the source kernel and its internal state.

#### Decision on the experimental v6 path

Whole-board snapshot can retain the source TCB but requires moving
every PD and its authority together. A kernel ABI extension would
require a separately maintained SDK and proof review and is outside
this repository's kernel policy. Instead, the dedicated fp-guest build
uses an EL1 register routine in the existing guest address space.
The source and receiver must agree on the diagnostic version. No
ordinary release build or retained v5 import dispatches this routine.

The new diagnostic keeps the control page at 4096 bytes. It narrows
64 pending IRQ identifiers to 32 bits each, retains their range checks,
moves link state to word 438 and uses words 439 through 504 for the
register bank. The trusted controller expands pending IDs into the same
interrupt file format as v5. It hashes the bank separately and binds
the digest to the ownership transaction. A damaged copy of the bank
must fail the same file reader before the good copy is staged.

Only a controlled EL0 loop is eligible. With the guest budget detached,
the VMM saves guest scratch bytes and sets a fixed PC, masked EL1 mode
and physical addressing. The routine uses only the existing guest TCB,
stage-two mappings and scheduling context. After a bounded completion
check, the VMM detaches the budget again, checks the exact stopping
instruction and restores scratch and control state. The receiver wipes
the input fields and runs a fresh save before host readback. Neither
the guest kernel nor initrd requires a migration hook.

This is a TCG-only diagnostic. The guest image and probe are trusted
test inputs. The procedure assumes exclusive RAM, no DMA, no other
vCPU, and the emulator's cache behavior. It cannot establish safe
execution against a hostile guest. No SVE, SME, debug state, PMU,
passthrough devices or arbitrary-PC restoration is qualified. Discard
the private boards on failure. Never apply this path to tenant state.

The pending-timer diagnostic isolated a failure before the routine's
first instruction. Changing only the resume flag still timed out.
Mask CNTV_CTL for the routine, then restore its saved value. Masking
DAIF alone did not suffice in the lab. A missing completion marker or
unexpected PC after unbinding terminates the attempt. On a failed
source register save the VMM refuses progress, so the controller must
time out and reap the private environment. There is no automatic
rollback of that partially changed TCB.

The source publishes retry state 11 if the PC, mode or LR shadow
prevents capture. The controller retries within its twelve-attempt
limit. The receiver must refuse the first instruction beyond the loop
before testing a valid submission. The fp-reject command flips one
bit in Q31 in the paused receiver after file verification. The VMM
loads the bytes and exports the modified register contents again.
The controller must observe exactly that change, refuse ownership
transfer and confirm staged-1. This leaves the workload unavailable.
The controller is trusted and can read the entire machine through QMP.

Follow-up work covers arbitrary
instruction boundaries and guest-independent validation. Never use
this positive control as an admission rule for general workloads.

#### No eligible cut

Run `make qualification-checkpoint-fp-abort` with the same seven-service
IPC settings. This links the unchanged probe at 0x420000. The host
checks a tagged PC in the relocated loop but the VMM still only accepts
the original loop. On retry exhaustion the harness resumes the source,
checks that the original disk has no published successor and verifies
the blank standby is paused and disconnected. It reaps that standby,
cancels the quorum reservation, denies a stale promotion and then
checks the live registers, original shell, clock, volume and later
writes before ending the trial. An unexpected lack of eligible cuts
in the positive trial still fails that trial after cleanup.

This exercises a cooperative cancellation while the controller, source,
quorum, switch and storage all survive. An interrupted register routine,
an unsafe guest fault or an ambiguous fence requires separate recovery.

### Address-independent EL0 handoff

Use the same inputs as the v6 diagnostic. The following experiments
run serially per checkout. They use separate disposable boards.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-stock
make qualification-checkpoint-fp-move
make qualification-checkpoint-fp-pair
make qualification-checkpoint-fp-mismatch
make qualification-checkpoint-fp-fault
unset AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC
make qualification-fp-reuse
```

The v7 source and receiver have the v6 byte layout with a distinct ABI
version. Only the opt-in QEMU builds set GUEST_FP_TEST=7. The live
source header must describe the expected layout and be unpublished.
The blank receiver must have a compatible header, paused board,
isolated NIC and verified backing volume. Both headers come from the
running test, via QMP and receiver memory respectively. Validate them
before the first suspension and check the ABI again at export and
import. A real v6 standby in the mismatch command exercises cancellation,
reservation release, stale promotion denial and renewed source work.

A clean capture requires AArch64 EL0t, a four-byte aligned PC and
empty LR shadows. Check the saved mode before entering the fixed EL1
routine. The PC identifies the interrupted instruction and never sets
the routine's entry address. An EL1 or occupied cut gets a retry. A
blocked vCPU, an outstanding fault or a failed routine can still stop
the trial. This is restricted to a single trusted Linux vCPU under TCG.
It does not establish safe handling of arbitrary exceptions, lazy FP
state in other guest kernels, hostile memory races or physical caches.

The observer pins the captured bank at suspension, checks the later
source dump, verifies the component file and compares the receiver's
post-load register save with the pin. The receiver clears its input
before this save. A second QMP export compares every component. The
ownership transaction binds the bank digest. A misaligned PC and a
kernel-mode state must both be refused. The fault scenario changes
Q31 after file verification and checks the same digest comparison.
The controller reaps the paused target and retains staged ownership.
This cannot automatically recover a source that has already exited.

The stock command uses the guest's existing BusyBox sha256sum with
/dev/zero. It checks user-time progress for the same background PID
and separately checks the shell, volume, memory and network. It has
no probe download. A live user-mode cut can interrupt any runnable
process. CPU counters do not establish which process was interrupted.
The move command instead runs the ELF workload relocated to 0x420000,
which was refused in v6. The pair command uses two processes with
separate control pages, outputs and complementary hexadecimal tags.
Only after transfer does the test use registers and PC to identify
the active probe. Linux must also return the other register bank
correctly from its context switch. The expected patterns are test
oracles and provide no input to import or activation policy.

For the primary probe, retain the PID from the initial arm receipt.
Before releasing the spin loop, require the same shell variable, PID,
Linux comm and runnable state via /proc. Require a successful wait,
then request the digest separately. A missing receipt fails the run.
See [observations and failed trials](results.md#address-independent-el0-handoff-and-guest-reuse).

#### Register hygiene during managed reuse

The separate managed Buildroot image enables GUEST_FP_REUSE_TEST.
It has no snapshot page or migration controller. Before each start it
runs the save routine on the fresh TCB and requires 528 zero bytes.
During irreversible DESTROY the ordinary runtime detaches the guest
SC. Only then may this test suspend the retiring TCB, load a generation
pattern, independently save it into a poisoned buffer and compare
all words. The ordinary teardown revokes the execution pool. The
host requires two console proofs, retired handle rejection and ordered
zero, dirty and revocation evidence across reconstruction in the same
running VMM. On failure discard the private board. The reuse test
does not establish that debug state, caches or device state are clean.

### Diagnosing ambiguous probe exits

Investigate the ZkQrac and
Cor1aL failures. The opt-in setting below is for the disposable
single-probe board and v7 move scenarios only. The normal path still
requires the PID, runnable identity, wait status and exact register
digest. These observations add shell work after resume. Avoid using
their elapsed times as baseline performance.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-board AOS_FP_OBSERVE=race
make qualification-checkpoint-fp-board AOS_FP_OBSERVE=held
make qualification-checkpoint-fp-board AOS_FP_OBSERVE=done
make qualification-checkpoint-fp-move AOS_FP_OBSERVE=race
make qualification-checkpoint-fp-move AOS_FP_OBSERVE=held
make qualification-checkpoint-fp-move AOS_FP_OBSERVE=done
```

The race mode samples immediately on the guest console. A faster
background job may already have finished. Held mode waits for the
HTTP subprocess to create the served file after the transfer and
any callback. It blocks completion of that job until after the
register digest. Done mode requires the job's fetched file first.
The observations cover job phase, not the lifetime of a TCP socket.

A single guest command writes twelve ordered PID, comm, state, shell
PID variable, signal-zero status and fetch phase samples to /tmp/obs
and sends the rows over the console. The next command independently
counts and hashes that file. The host compares the numbered records
after CRLF normalization, then checks the wait and register result.
Any disagreement fails the run. A signal-zero disagreement with
valid samples is retained through the register check. The fp-delivery
event counts command bytes including CR and decoded reply bytes
including echo and job notifications. These counters cannot measure
lower-level frame loss. The two commands share the trusted CC path.
They offer no independent attestation against a hostile guest or VMM.

Run these negative controls separately. Both commands must fail.
Inspect the result and events files to distinguish an injected fault
from a build error, transport timeout or unrelated failure.

```sh
make qualification-checkpoint-fp-move AOS_FP_OBSERVE=exit
make qualification-checkpoint-fp-move AOS_FP_OBSERVE=gap
```

Exit sends SIGKILL to the armed process inside the disposable Linux
guest. Require wait status 137 and a missing proc entry. Gap suppresses
record 3 during guest output, leaving the file intact. Require twelve
generated records, eleven received and a sequence error. It exercises
detection of omitted output without claiming a CC transport fault.
Both injections happen after activation. Discard the boards. They do
not test rollback or recovery of a committed guest.

### Staged v7 register recovery

The previous single-receiver refusal still terminates with a staged
owner. The following lab cases reserve one spare in addition to the
source and primary. They require three 2048 MiB QEMU boards and a
local three-voter etcd cluster. Use the v7 prerequisites above.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-spare
make qualification-checkpoint-fp-exhaust
make qualification-checkpoint-fp-fault
make qualification-checkpoint-fp-reject
make qualification-checkpoint-spare-disk
```

The two new scenarios use the relocated ARM Linux workload. The
controller tests competing capacity claims and reserves slot 3 in
the same transaction as the owner transition. Before suspension it
checks both independent receivers against the source ABI. Each has
its own private volume and detached network. After the source exits,
the controller stages the original cut and deliberately flips a bit
in Q31 on the primary. Only the specific confirmed corruption in
these fault scenarios exercises the replacement path. Other errors
fail the trial.

The primary must still be paused, with an idle NIC and the expected
disk open. Reap its process and verify all three populated disk paths
before the next attempt. Reject a stale rollback. A read-only etcd
transaction compares the staged owner, original source fence, absence
of the target audit entry and the slot reservation. A missing or
ambiguous result stops the trial. Only then may the operator reuse the
admitted spare. The spare goes through the complete original import
path using the same manifest, timing origin, writer history and open
HTTP connection. Commit again compares the immutable fence, owner and
slot and rejects a mismatched digest and duplicate promotion.

The exhaust case injects the same corruption on the spare. Require
two reaped receivers, zero running writers and an unchanged staged
owner before lab cleanup. The spare is consumed on selection. There
is no unbounded retry, automatic source restart or durable operator
takeover here. These tests cover a live trusted local controller and
an intact staged copy. Losing the controller or the only good cut
requires a separate recovery path.

To test the admission check in a disposable checkout, apply
`git apply docs/qualification/dec20/fp-retry-mutant.txt` and rerun
`make qualification-checkpoint-fp-spare` with the settings above.
The patch changes only the expected digest in the read transaction.
Require a failed comparison, a staged owner in the failure branch,
no fp-replace event and no activation. Discard the mutated copy.

### Overlapping disk and RAM staging

For the two v7 spare scenarios, select the copy strategy explicitly
with the same IPC load and service period. Run one at a time per build
tree. The second command is the default for these scenarios.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-spare AOS_FP_STAGE=serial
make qualification-checkpoint-fp-spare AOS_FP_STAGE=parallel
make qualification-checkpoint-fp-exhaust AOS_FP_STAGE=parallel
```

Each attempt starts with the normal receiver readiness checks, including
verification of the blank disk. Validate the v7 control ABI and frame
map and open the fixed-length 512 MiB RAM file. In parallel mode a
scoped worker copies the frames in guest address order while hashing
the consumed bytes. It uses positional writes on a duplicate memory
descriptor. The caller alone controls QMP and stages, synchronizes and
verifies the 64 MiB disk. Both operations must finish before the caller
rechecks paused status, NIC isolation, frame map and ABI. A failed
operation aborts the trial and cannot trigger spare activation. The
trusted controller owns both files and the worker shares its address
space. The worker is not a new isolation domain.

The fp-stage event reports microseconds for initial validation and
readiness, the two jobs and their joint wall interval. Disk time
includes the standby-populated event sync. Joint time includes thread
creation and join in parallel mode. The separate fp-submit event
measures malformed submissions and the final VMM submission to stop
acknowledgement. The subsequent independent register and RAM readbacks,
fence comparisons, commit, activation and application checks remain
mandatory. No copy to the spare starts before the primary rejection
and reaping checks complete.

### Delayed ARM cuts and source resumption

Use the same private v7 spare setup. Run the following on separate
disposable builds or one at a time. Omit AOS_FP_CUT for ordinary
admission starting at the second suspension.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-spare AOS_FP_CUT=third AOS_FP_BACKOFF=legacy
make qualification-checkpoint-fp-spare AOS_FP_CUT=third AOS_FP_BACKOFF=short
make qualification-checkpoint-fp-spare AOS_FP_CUT=fourth AOS_FP_BACKOFF=legacy
make qualification-checkpoint-fp-spare AOS_FP_CUT=fourth AOS_FP_BACKOFF=short
make qualification-checkpoint-fp-spare AOS_FP_CUT=fifth AOS_FP_BACKOFF=legacy
make qualification-checkpoint-fp-spare AOS_FP_CUT=fifth AOS_FP_BACKOFF=short
make qualification-checkpoint-fp-exhaust AOS_FP_CUT=third
make qualification-checkpoint-fp-spare AOS_FP_CUT=cancel
```

The earliest attempt is a lower bound. A rehearsal can coincide with
a genuine refusal. Only the fp-retry event's withheld field means a
clean suspension deliberately went unused. Inspect the corresponding
fp-cut state, mode and occupied LR count. Each trial still requires
an aligned AArch64 EL0t PC, a published state of 1, empty LR shadows
and verified register bytes. Both strategies resume the source
before sleeping. Legacy uses 137, 274, then 411 ms. Short uses 23,
46, then 69 ms. Legacy remains the default. Short is opt-in for v7
spare scenarios. Neither controller resets the handoff clock.

Host monotonic timestamps in microseconds bracket the control calls.
On each retry the interval from suspend acknowledgement to resume
request is a lower bound on the scheduling interruption. Request to
resume acknowledgement is an upper bound. For the final handoff,
use the receiver activation request and the observation of state 10
on a stopped board in place of the resume pair. This bounds the
interval to the VMM enabling guest execution. It cannot establish
when the first guest instruction retired. The VMM also runs a short
register-transfer routine on the guest TCB while the workload is
stopped. Keep dispatch, application callback and disk visibility
measurements separate.

Cancel withholds every clean cut, up to the existing twelve attempts.
The original source must run again. Both isolated boards must be
reaped before cancellation. The final release checks the cancelled
owner and matching slot 3 in one transaction, deletes both and checks
slot absence with a linearizable read. In a disposable checkout,
apply `git apply docs/qualification/dec20/cuts-slot-mutant.txt`
and rerun the cancellation command. The test controller deliberately
reassigns slot 3 just before release. Require transaction FAILURE,
the cancelled owner and a subsequent holder of other. Discard this
checkout after the negative run.

### Receiver publication order

The controller observes a response by polling shared RAM and stops
QEMU. That stop can occur before the publishing C function returns.
After independent verification the controller overwrites the same
word with the next request before continuing QEMU. The old caller
could therefore mistake a legitimate next request for failure.

The VMM now returns a private boolean from both
`export_suspended_guest` and `import_stopped`. Each success still
publishes its response with a release store after all validation.
The next request is still acquired from shared memory. A failed
internal operation takes the failure path regardless of the mailbox.
There is no new control opcode, kernel grant or guest change.

To exercise the ordering, use a disposable tree per run. Set
`AOS_RECEIVER_PERIOD=seven` and `AOS_RECEIVER_IPC=1` and run
`make qualification-checkpoint-fp-move` after applying one patch
with git apply. The patches live in docs/qualification/dec20.
For the old variants restore **only** platform/guest-vmm/guest_vmm.c
from 351f3a6423 in the disposable tree before applying the patch.
Never combine the patches. Discard each private checkout after use.

|Patch|Required outcome|
|---|---|
|cuts-oldread.txt|Old export waits for the next request before returning. Rebase fails before state 7.|
|cuts-old.txt|Old rebase waits for the execute request before returning. Activation fails before state 10 after commit.|
|cuts-ordered.txt|Both waits on the fixed code. Require complete guest handoff including HTTP, registers and writes.|
|cuts-fail.txt|Private failure before publishing the rebase response. Require failure before state 7 and no commit.|

A post-commit error does not justify restoring source ownership.
These lab commands tear down their private machines and store. A
real operator must fence both sides and retain the durable cut
before attempting recovery.

### Repeated suspension diagnostics

Run the cancellation case above with both AOS_FP_BACKOFF=short and
AOS_FP_BACKOFF=legacy. Preserve source.serial even if the controller
times out. An incomplete register save leaves the original guest
quarantined. Do not retry on that guest or promote either receiver.
A missing marker means the expected store was not observed. The
sampled PC category alone cannot establish whether the thread ran,
faulted or was blocked. An unexpected stop position with a complete
marker is also unsafe. Neither diagnostic includes raw register values.

In separate disposable checkouts, apply one of
[the omitted store](dec20/cuts-marker.txt) or
[the wrong expected PC](dec20/cuts-position.txt) using git apply
and run the cancellation command with legacy timing. Expect failure
on the first eligible save. Check the corresponding serial diagnostic,
the quarantine line, no fence or promotion and complete process
cleanup. Remove the disposable tree before any positive trials.

### Asserted virtual timer on a v7 source

The earlier source quarantine in kkY3kT had a virtual timer reporting
expiry. Six other saves with the same control bits succeeded. This
observation supports a conservative admission rule, without establishing
which fault, if any, blocked that TCB. See Arm's [Generic Timer guide,
page 9](https://developer.arm.com/-/media/Arm%20Developer%20Community/PDF/Learn%20the%20Architecture/Generic%20Timer.pdf?revision=c710e7a7-9f52-4901-8c9d-91b19f44f9c7#page=9)
and [libvmm VPPI handling](../../libvmm/src/arch/aarch64/fault.c).

If ENABLE and ISTATUS are set and IMASK is clear, the v7 source
publishes retry (11) before replacing RAM, writing registers or
rebinding the scheduling context for the save routine. The controller
independently reads the low three bits of word 319. With asserted
status it requires 11 even at a clean EL0 PC. The fp-cut event's
timer_asserted field reports this observation. EL0 eligibility alone
still does not authorize a transfer. A timer can become due after
sampling. Keep quarantine on uncertain completion. Receiver readback
precedes the counter offset translation and uses its own clock origin.

Use a separate disposable tree per patch. Apply with git apply and run
the v7 spare command with period seven and native IPC. These patches
alter the diagnostic snapshot, never the physical timer.

|Patch in dec20|AOS_FP_CUT|Required outcome|
|---|---|---|
|due-once.txt|unset|Refuse the first otherwise eligible cut. Require a later verified transfer.|
|due-always.txt|cancel|All attempts return retry. Require no FP save, continued source writes and release.|
|due-bypass.txt|unset|Invalid publication after a save. Require host rejection before fencing.|

### Retain and inspect a complete v7 guest cut

Use either command below on a trusted private Linux test host.
Omit AOS_KEEP_CHECKPOINT to keep the default scratch-only behavior.
The move case retains the **original** source disk even after later
writes on the target. The exhaust case retains the good cut after
two corrupted receiver readbacks have been rejected and reaped.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-move AOS_KEEP_CHECKPOINT=1
make qualification-checkpoint-fp-exhaust AOS_KEEP_CHECKPOINT=1
```

Set export_run to one printed evidence directory. Use another
checkout for the loader. The pin must come from a trusted event log.
The package is plaintext and includes all tenant memory. Protect the
directory and remove the copy after the experiment. Never commit it.

```sh
unset AOS_KEEP_CHECKPOINT AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC
export AOS_CHECKPOINT_DIR="$export_run/sensitive-checkpoint"
export AOS_MANIFEST_SHA256=$(jq -er 'select(.event.sensitive)|.event.manifest_sha256' "$export_run/events.jsonl")
make qualification-checkpoint-load AOS_CHECKPOINT_FAULTS=1
unset AOS_CHECKPOINT_DIR AOS_MANIFEST_SHA256
```

The optional fault sweep uses private copies of the authenticated
stage. Allow an additional 1.3 GiB. It checks pin failure, mixed
version, stale cut, linked FP file and one changed byte per component.
The repaired copy must stage successfully before QEMU starts. Actual
import uses the original verified stage. Omit AOS_CHECKPOINT_FAULTS
for normal loading, including v5.

The seven files include a 528-byte fp.bin with the complete vector
bank, FPCR and FPSR. The manifest records the original execute image
digest and ownership cut. The fresh offline image has execution
disabled. It runs the VMM's register-transfer stub on the guest TCB
and independently exports state again. The original workload stays
stopped. The loader recomputes the cut from readback. A matching cut
does not establish freshness, lease ownership or permission to resume.

### Checking frozen disks concurrently

For v7 spare and exhaust trials only, parallel verification is the default. Compare these commands
in both orders on separate build trees with the same IPC workload.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-spare AOS_FP_VERIFY=serial
make qualification-checkpoint-fp-spare AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-exhaust AOS_FP_VERIFY=parallel
```

The fp-readback-rejected event measures verification of three files
after reaping the rejected board. The verified-before-activation event
measures two after successful counter translation. Both report verify_us
in host microseconds and parallel_verify. Each path requires the original
digest. The controller checks the first file and joins up to two scoped
workers before advancing. The controller retains all QMP and ownership
operations. Attached-volume identity checks and commit checks remain
serial. The worker threads share the trusted controller address space.

In disposable trees, apply [the disk mutation](dec20/due-disk.txt) or
[the stale fence](dec20/fp-retry-mutant.txt) separately. Repeat the
parallel spare trial. Require rejection of the changed frozen copy
or a failed transaction before spare selection. A source that never
reaches an eligible cut cannot demonstrate either refusal.

### FP wake and process identity

The guest helper has the exact command name (fp). The controller
records PID and start ticks from [Linux proc stat field 22](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)
after the helper signals readiness. At wake the test allows three
reads, clearing the fields before each. Only a successful read with
matching PID, command name, runnable state, shell child ID and start
ticks permits the single control write. The wait status and independent
register digest remain mandatory. This is a workload oracle for a
controlled lab shell. It is unsuitable as a security identifier or a
general parser for processes with spaces in their command names.

Apply one patch per disposable tree and run the FP move command with
period seven and IPC pressure. [First read EOF](dec20/due-retry.txt)
requires a subsequent successful read and completion.
[All reads EOF](dec20/due-unreadable.txt) requires exit-unreadable.
[Wrong start tick](dec20/due-identity.txt) requires exit-identity.
Use AOS_FP_OBSERVE=exit without a patch to require a confirmed
SIGKILL. Inspect fp-stop.console and fp-exit.console as applicable.

### Reload after two rejected register banks

The v7 exhaust command still stops with no writers by default.
The opt-in path uses the trusted controller, one private switch and
the same local three-member etcd store throughout. Run these separately
with the [lab setup](runbook.md). AOS_KEEP_CHECKPOINT remains optional.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-exhaust
make qualification-checkpoint-fp-exhaust AOS_FP_RELOAD=1
make qualification-checkpoint-fp-exhaust AOS_FP_RELOAD=1 AOS_KEEP_CHECKPOINT=1
```

The controller syncs a private copy of the manifest and all six
components before corrupting any receiver. It keeps the manifest pin
in memory. After both register readbacks fail, the controller requires
both QEMU processes to have exited and checks the original staged cut.
The reload uses a fresh scratch directory, validates all components,
and recomputes the cut with the original execution image. The only
external input retained for communication is the original switch and
its client sockets. A new paused board boots with a separate NIC, disk
and frame map. Its guest state comes from the authenticated copy.
The controller checks a new readback before committing ownership.

```text
source reaped → staged-1 → primary rejected and reaped
                          → spare rejected and reaped
                          → verify package and reserve reload
               reloading-1 → isolated board, independent readback
               target-2    → attach switch, activate, verify, reap
               released    → remove owner and spare reservation
```

The reloading-1 transaction checks owner, slot 3, source fence,
original admission audit and absence of prior reload and destination
records. A duplicate claim and the old staged commit must fail. Commit
checks the reload record, owner, slot, original fence and cooldown.
The controller never grants simultaneous writable execution. This
depends on local process exit, controller custody of every QMP socket,
and correctly functioning local storage. The laboratory does not
provide independent physical fencing. The disposable store and scratch
package do not survive controller loss as a recovery service.

Use separate disposable trees to apply exactly one patch with git apply.
Run the reload command without AOS_KEEP_CHECKPOINT. Preserve the failed
result and events. In the five negative trials require no successful
target-2 transaction, switch link, dispatch or application receipt.

|Patch|Effect and required result|
|---|---|
|[withdraw](dec20/reload-withdraw.txt)|Move all seven loose files aside before loading. Require successful execution from the sealed copy.|
|[tamper](dec20/reload-tamper.txt)|Truncate the private FP component. Reject before admission.|
|[slot](dec20/reload-slot.txt)|Transfer the reservation to a different holder. Reject the admission and leave ownership staged.|
|[fence](dec20/reload-fence.txt)|Replace the source fence after fresh readback. Refuse commit.|
|[death](dec20/reload-death.txt)|Kill the new paused board. Require failure before importing its RAM.|
|[minority](dec20/reload-minority.txt)|Reap another disposable voter after fresh readback. Require a failed quorum operation and no retry.|

On an uncertain controller or storage outcome, keep all writers
fenced. Preserve the original cut, audit revisions and logs. Establish
actual board exit and obtain a fresh linearizable ownership read
before any intervention. There is no supported manual resume command.
Do not treat a standalone loader receipt as a restart permit.

### Retention during reload

Combining both switches changes when plaintext is saved. Run only
on a trusted Linux host with private evidence storage. Allow another
576 MiB plus metadata for the retained copy and additional space for
the independent stopped load. Use the source and receiver dependencies
from the v7 trial.

```sh
AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 \
make qualification-checkpoint-fp-exhaust AOS_FP_RELOAD=1 AOS_KEEP_CHECKPOINT=1
```

Require source exit, fencing and staged ownership before fp-sealed.
The controller then copies the sealed components to a private temporary
directory in the evidence filesystem, verifies them, syncs the files
and directory, renames the directory and syncs the parent. The sensitive
event records the manifest pin. Require fp-retained before either
receiver rejection. The scratch copy is the live reload input. The
evidence copy is never used to authorize a writer. The controller
does not reconstruct a second package after the target starts.

**Even a failed run can now contain an entire guest.** Protect the
evidence directory, including partial files after abnormal termination.
Keep an independent trusted log of the pin and fence. Never share the
plaintext package or accept a new pin from the files after a failure.
An existing publication is a hard error. Do not overwrite or merge
generations. Use a fresh run directory. Follow the [stopped import
procedure](#retain-and-inspect-a-complete-v7-guest-cut) with the
original event pin. Verify the cut, source_boot=false and activated=false.
Use the site's secure disposal procedure for temporary guest data.

The live quorum, controller sockets, and application connections are
outside this package. A later successful activation can make the cut
stale immediately. Controller death during or after commit still requires
independent fencing and ownership reconciliation. This lab has no
automatic restart from retained files.

To reproduce [the failure trials](results.md#retention-during-reload),
apply exactly one fixture per disposable checkout before the combined
command above. Keep the loader on a separate clean checkout. Check
the terminal result and event order even for commands expected to fail.

|Fixture|Expected result|
|---|---|
|[Withdraw working files](dec20/reload-withdraw.txt)|The guest completes and releases ownership. The original package still loads stopped.|
|[Truncate scratch FP state](dec20/reload-tamper.txt)|Reject the working copy before admitting the fresh board. The retained FP bank is intact.|
|[Lose the second voter](dec20/reload-minority.txt)|Lease failure before ownership commit. No switch connection or dispatch.|
|[Terminate the worker](dec20/salvage-kill.txt)|SIGKILL after fp-retained. Require an unsuccessful guardian result, scratch removed and no surviving children.|
|[Occupy the publication path](dec20/salvage-collision.txt)|Reject publication. The previous sentinel survives and no new manifest is published.|

In all four negative trials, require no successful target ownership
transaction. On a normal control run omit AOS_KEEP_CHECKPOINT entirely
and check the absence of both the sensitive event and directory.

### Fenced v7 move timing

The two-provider [busy disk test](volume.md#exercise-a-busy-arm-source)
supports the same staging and frozen-file verification controls as the
spare lab. The default fenced move keeps its original staging order.
Compare explicit serial and parallel variants on distinct build trees.
Both retain paused receiver checks and the independent provider readbacks.

```sh
make qualification-checkpoint-fp-fenced AOS_FP_STAGE=serial AOS_FP_VERIFY=serial
make qualification-checkpoint-fp-fenced AOS_FP_STAGE=parallel AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-fenced AOS_FP_STAGE=parallel AOS_FP_VERIFY=parallel AOS_FP_STORAGE=damaged
```

The third run must fail after the commit and before a writer grant.
Repeat the first two with AOS_RECEIVER_IPC=1 and AOS_RECEIVER_PERIOD=seven
for native load. The fp-retry events time failed or withheld suspensions
and resumes. The final_stop fields bound the last stop between the
suspend request and acknowledgment and the target activation handshake.
The upper bound is activated_us minus request_us. The lower bound
is activation_us minus suspended_us. These bounds exclude earlier
attempts. Continue to evaluate the full application_us including
any initial fault hold and retry delays against 5000000 microseconds.
The HTTP result measures one connection with a controller-held half
response. It is workload specific.

### Source RAM backing comparison

Use the [two-provider setup](volume.md#arm-v7-fenced-move) on a trusted
Linux host. Allow an additional 2 GiB of private scratch per file-backed
source. Keep scratch on protected local storage. The file can contain
the entire source board, including other protection domains. The trusted
harness creates it exclusively, keeps a read-only handle and unlinks
the name once the QEMU monitor connects. Unlinking does not erase data
from the filesystem or protect it from other processes with host authority.

For a paired run in the same shell use

```sh
export AOS_FP_STAGE=parallel AOS_FP_VERIFY=parallel
unset AOS_RECEIVER_IPC AOS_RECEIVER_PERIOD
make qualification-checkpoint-fp-fenced AOS_FP_SOURCE_RAM=compare
make qualification-checkpoint-fp-fenced AOS_FP_SOURCE_RAM=damage
export AOS_RECEIVER_IPC=1 AOS_RECEIVER_PERIOD=seven
make qualification-checkpoint-fp-fenced AOS_FP_SOURCE_RAM=file
make qualification-checkpoint-fp-fenced
make qualification-checkpoint-fp-fenced AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy
unset AOS_RECEIVER_IPC AOS_RECEIVER_PERIOD
make qualification-checkpoint-fp-fenced AOS_FP_SOURCE_RAM=file
make qualification-checkpoint-fp-fenced
unset AOS_FP_STAGE AOS_FP_VERIFY
```

Run the damage case separately if using exit-on-error. It must fail
with source RAM copy mismatch before staging or committing. Compare
requires a full independent QMP digest on the same stopped source.
File mode hashes the input and independently rereads completed ranges
while the producer writes subsequent ranges. It requires sync, exact length
and matching hashes before returning.
Both modes retain the receiver QMP sweep and the usual device, disk,
quorum and application checks. Omitting AOS_FP_SOURCE_RAM keeps the
anonymous source and QMP path. Compare capture_us excludes its extra
QMP sweep. The application measurement includes it.

This mapping is specific to the single 2 GiB virt-10.2 RAM region
starting at 0x40000000. Only validated 2 MiB guest frames are copied,
in guest physical order. The source is stopped and its writer revoked
first. The experiment does not grant a guest or PD a host memory handle.

### Receiver VMM and guest period comparison

Use the fenced v7 setup above without extra RAM or staging flags.
The opt-in seven-vcpu profile is selected only for the AArch64 QEMU
execute-import image. It uses the seven short service contexts and
2500 µs of each 10000 µs for each of the VMM and guest. The ordinary
seven profile keeps 25000 µs of each 100000 µs for those two contexts.
The nominal share stays at one quarter each. Refill storage and
priorities are unchanged. The root and guest scheduling manager use
the same contract. This is a change to scheduling policy in a lab
image. It confers no additional capabilities or temporal proof.

```sh
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven-vcpu
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven-vcpu AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven-vcpu AOS_RECEIVER_IPC=1 AOS_FP_STORAGE=busy
make qualification-checkpoint-fp-fenced AOS_RECEIVER_PERIOD=seven-vcpu AOS_RECEIVER_IPC=1 AOS_FP_STORAGE=damaged
```

Expect the last command to fail at the attached disk check after
commit and before writer publication. Require seven service lines
in target.serial and exactly one primary scheduling marker only in
the shorter profile. Repeat seven in a tree previously used for
seven-vcpu. The guest configuration stamp must invalidate both root
and VM manager objects. Check the source build lacks the short flag.

### Fenced ARM v7 pre-copy

Use the same Linux and storage dependencies as the two-provider
timing trial. Leave staging, retention, backing-file and supervisor
options unset. Each invocation builds its own boards. Use an isolated
checkout and TMPDIR on private storage.

```sh
make qualification-checkpoint-fp-precopy
make qualification-checkpoint-fp-precopy AOS_FP_PRECOPY=reject
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=mismatch
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-ram-precopy
```

The third command must exit nonzero with staged-1 still owning the
instance. A cancelled busy run cannot count as a successful transfer.
Reject deliberately damages the uncommitted RAM seed. Require the
source shell and journal to advance and the replica to stop unsealed.

The root initializes source frame addresses before starting the VMM.
Read only the allocation fields from an unpublished v7 page while
the guest runs. Validate both boards' ABIs before the first copy.
Keep the receiver paused and its switch port isolated. The trusted
QMP controller reads the full guest on each pass in physical guest
order. It writes only changed 4 KiB pages after the seed. There is no
hardware dirty log. A changed then restored page need not be sent.
A separate process stages numbered 512-byte sector updates. Running
passes can be inconsistent. Only the stopped pass after storage
revocation supplies a usable source digest and a sealed disk.

The existing final checks cover FP, register, interrupt and device
state, the original frame maps, complete RAM readback from the new
board, both storage providers and exclusive quorum activation. The
guest starts the FP workload before the online RAM passes. This is a
local experiment with a final stop, without a durable restart image.
For optional offline inspection see [staged archival](#archive-a-staged-direct-v7-transfer).

### Bound the v7 refresh

On the fenced pre-copy path, AOS_FP_MAX_REFRESH_PAGES is a canonical
decimal page count from 1 through 131071. Without an explicit limit
the refresh must still change fewer pages than a complete seed.
The limit applies only to the second online pass, in 4096-byte pages.
It bounds guest RAM writes in that pass. It does not bound source
reads, the first seed, final stopped copy, disk traffic or downtime.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_MAX_REFRESH_PAGES=1
make qualification-checkpoint-fp-precopy AOS_FP_MAX_REFRESH_PAGES=16384
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy-cancel
```

Custom limits require copy mode and ordinary transfer storage. A
change over budget aborts before writing that page. In the first
scenario require refresh-limit, no final suspension attempt and no
switch connection. The larger budget is intended to permit a full
transfer for this guest. Check activated, released and the state
digests to establish a move. A safe cancellation can exit zero.
Busy-cancel must hold storage across twelve refusals, resume the
source and verify the original journal. Both cancellation paths
require replica-cancelled with sealed=false and source progress.
The lab terminates the surviving guest after collecting evidence.

### Validate the online FP workload

Use the pre-copy and refresh commands above. Require fp-armed before
ram-layout, then the online passes and ram-online-progress. An admitted
move requires a final frozen pass matching the exported and imported
RAM digest, followed by a matching fp-result on the destination.
Check fp-result on the original source after cancellation. The FP
workload is a guest user process. This test neither changes the guest
kernel nor establishes compatibility with arbitrary vCPU states.

To check invalid configuration run each separately and expect nonzero
exit, zero children and no build or board launch in events.jsonl.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_MAX_REFRESH_PAGES=0
make qualification-checkpoint-fp-precopy AOS_FP_PRECOPY=reject AOS_FP_MAX_REFRESH_PAGES=1
```

### File-backed v7 pre-copy

Use the fenced pre-copy setup above on Linux with private scratch space
for another 2 GiB per source. Start with a clean environment. Run each
line separately. The last three tests expect failure.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=compare
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_MAX_REFRESH_PAGES=1
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_PRECOPY=reject
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=mismatch
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=damage
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=compare AOS_FP_MAX_REFRESH_PAGES=1
```

Require three direct ram-pass events for a move, only the third frozen.
Each scans 512 MiB in 256 frames. pages_written counts destination
writes in 4 KiB units. Compare adds ram-delta-reference, whose QMP hash
must match round three, export and readback. The extra read contributes
to application_us. Check records.http_retry_seen and application_us
separately from execution.dispatch_ms. Use the cancellation criteria
above for cap and reject. Mismatch must retain staged-1. Damage flips
the last byte on the paused destination after patching and must produce
guest RAM digest mismatch before staged. It occurs after source fencing.
Do not infer source recovery from controller cleanup. The invalid
combination must fail before launch. Compare and damage require default
transfer storage, ordinary copy and no custom refresh budget.

#### Recheck a direct transfer series

Run the seven-service parallel command above three or more times. Keep
each printed evidence directory. On Linux pass the space-separated
directory paths without embedded whitespace in FP_RUNS. For example,
use the following command to replay the recorded timing miss.

```sh
make qualification-check-fp-series FP_RUNS="$(echo docs/qualification/dec21/directv7/checkpoint-fp-move-*)"
```

The checker reads result.json and events.jsonl from each directory
without starting QEMU. It requires distinct cuts and instances and
checks the order of the selected RAM, storage, activation and callback
events. A missing or inconsistent observation fails before a series
report. A functional series emits JSON even when a callback takes
5000000 µs or longer and the command then fails. The disk visibility
gap is a separate upper bound. The committed examples preserve the
consumed fields and events only. This is a consistency check on trusted
local observations. It cannot authenticate the producer or detect
omitted trials. Keep all runs, including functional failures.

### Archive a staged direct v7 transfer

Use the [file-backed pre-copy setup](#file-backed-v7-pre-copy) on a
trusted Linux test host. Keep the evidence directory on private storage.
Allow another 576 MiB plus metadata for the plaintext archive and at
least 1.3 GiB of additional scratch space for offline fault tests.
Omit AOS_KEEP_CHECKPOINT to leave the default transfer ephemeral.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file \
    AOS_FP_VERIFY=parallel AOS_RECEIVER_PERIOD=seven AOS_KEEP_CHECKPOINT=1
```

Use only ordinary transfer storage, default refresh budget and copy
mode. Require three completed RAM passes, source removal, storage-ack,
staged, fp-fence-verified and fp-retained before commit. Check that
the cut matches the manifest and eventual result. The archive timer
includes the final fence transaction and publication. Application
interruption includes the archive. Publication alone says nothing
about the eventual result of the move.

Use the printed evidence directory as export_run and follow
[the pinned offline load procedure](#retain-and-inspect-a-complete-v7-guest-cut)
with AOS_CHECKPOINT_FAULTS=1 in a separate checkout. Recheck all
seven file digests afterward. Keep a trusted copy of the manifest pin
separate from the package. Remove the sensitive copy once the test is
finished. A stopped load cannot authorize a new writer. Never run
a second copy based on this archive or the absence of a heartbeat.

For negative tests apply one patch per disposable checkout with
`git apply` and rerun the archive command. The
[RAM fault](dec21/retainv7-damage.patch) flips the last output byte
during assembly. The [receipt fault](dec21/retainv7-wrong.patch)
writes a different storage acknowledgement while keeping the transfer
profile. Both must exit nonzero with the source fenced and no published
directory, commit, dispatch or leaked children. Ordinary error cleanup
must leave no partial package. These faults do not test power loss.

### Retry after an in-flight block write

Use the Linux file-backed v7 setup above. Give each run its own build
and evidence directory. To compare the two policies, run each command
at least three times with fresh workload IDs. Start with AOS_FP_BACKOFF
unset. Log concurrent builds and other host load.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_BACKOFF=io
```

The source deliberately holds one write until the first refusal. Only
the known block-busy status and diagnostic pair can take the shorter
delay. The ordinary schedule waits 137, 274 and then 411 ms. The io
schedule waits 69, 138, 207, 276, 345 and then 411 ms on that refusal.
Both use the overall attempt number and stop after 12 attempts. There
is no delay after the last refusal. The guest must resume after each
refusal. No rejected page can authorize import. Other retryable
conditions retain the ordinary delay. The spare trial's separate short
schedule stays unchanged.

Use AOS_FP_STORAGE=busy-cancel in the second command to hold the write
through all 12 attempts. Require cancellation before transfer, guest
progress and release after storage revocation. With AOS_FP_STORAGE=transfer
the io option must fail before boot. A normal busy run that exhausts
attempts fails even if rollback is safe. Keep the failed run in the
report. Exclude it from callback distributions because it has no
destination callback.

Pass directories for a single policy to qualification-check-fp-series.
The checker matches refusals to resumes, checks the declared delays and
requires the next suspension request to respect the minimum wait. It
also checks that a successful cut follows the retries before revocation.
The retry window sums time from each suspend request until the source
acknowledges running. It includes control traffic. Scheduled waits occur
with the source running. Neither number measures the final stop.
Five seconds applies to the entire application callback interval.

Replay the retained field extracts from the repository root. Each
command emits a functional result and exits nonzero on a timing miss.

```sh
FP_RUNS="$(echo docs/qualification/dec21/busy-v7/legacy/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/busy-v7/io/checkpoint-*)" make qualification-check-fp-series
```

### Source storage scheduling

Run the direct ARM64 v7 busy-write trial with a shorter period on
the source. Omit AOS_FP_SOURCE_PERIOD for the matched control.
Use separate worktrees or run sequentially. Keep all other flags.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_PERIOD=block
```

Substitute AOS_FP_STORAGE=busy-cancel for a permanent hold. An
ordinary busy trial must refuse export, release the pending write,
resume the source and obtain a new valid cut. The cancellation test
keeps the write blocked for all 12 attempts and checks source progress.
The source profile refuses a non-busy transfer, alternate retry policy
or missing native IPC pressure before starting the experiment.

The root task logs each binding on the source serial stream. The
controller compares the sorted set with blk_virt, block_pd and
virtio_blk. The receiver still requires seven shortened services.
Each service has a separate scheduling context. Kernel time is in
microseconds. Host measurements also include TCG and host scheduling.

Replay the compact receipts with the commands below. Each series needs
at least three distinct successful cuts. A timing miss returns a
failure status even when the emitted JSON reports functional success.
Earlier receipts without source scheduling information form a separate
group. The checker assumes trusted local evidence.

```sh
FP_RUNS="$(echo docs/qualification/dec21/source-block/default/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/source-block/block/checkpoint-*)" make qualification-check-fp-series
```

The checker recomputes both final stop bounds from the suspension
and activation observations. State 10 precedes the final QMP cont.
The additional through_dispatch_max_us covers the interval from the
final suspension request through that command, using the last possible
microsecond of the reported dispatch millisecond. It cannot establish
when the destination next executed a guest instruction.

### Stage a disk while rereading a seeded receiver

The final RAM sweep has already patched all changed guest pages.
The source board must exit and storage ownership must be staged before
the receiver's private disk can be populated. With AOS_FP_STAGE set on
a direct pre-copy, the host verifies the entire three-pass seed against
the frozen source digest. The parallel variant runs that check in a
scoped worker while the controller populates, syncs and verifies the
disk. The controller joins the worker even on disk failure. Both paths
check the paused board, disconnected NIC and frame map before proceeding
to CPU and device import. QMP still independently reads back guest RAM.

Run on Linux in separate worktrees or serially, three times per mode.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_PERIOD=block AOS_FP_STAGE=serial
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_PERIOD=block AOS_FP_STAGE=parallel
```

Use parallel-damage for an expected failure. It flips one receiver
RAM byte after ownership staging. Require standby-populated followed by
seed-rejected with staged-1, no commit, dispatch or destination writer,
and guardian cleanup. An ambiguous ownership record still requires
operator recovery. The harness deliberately refuses retained archives,
supervised recovery, refresh caps and storage mismatch injections with
this option. Omitting AOS_FP_STAGE keeps the original pre-copy path.

Replay the retained matched samples with one command per mode.

```sh
FP_RUNS="$(echo docs/qualification/dec21/seed-stage/serial/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/seed-stage/parallel/checkpoint-*)" make qualification-check-fp-series
```

A nonzero result with functional true and all_callbacks_under_limit
false means the five-second deadline was missed. The replay checks
disk population, seed readback and frame-map confirmation in order,
then requires full verification before activation. Both inner clocks
run inside total_us. The conservative overlap is the sum of inner
durations less total_us and one microsecond for clock truncation,
clamped at zero. These are elapsed intervals. They include blocking
and preemption and cannot prove simultaneous CPU execution.

### Repeated RAM refresh under guest writes

Use the direct v7 Linux prerequisites above. The in-guest ARM64
[FP workload](../../tests/guest/arm_fp.S) allocates 16 MiB of private
anonymous memory in a normal process. Each sweep changes a 64-bit
generation on every 4 KiB page. It validates the previous tag, page
index and generation before overwriting them. The wake signal triggers
a final full check before the process returns its FP register image.
The guest kernel, disk and migration interface stay unchanged.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_DIRTY=16m AOS_FP_MAX_REFRESH_PAGES=2048
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_DIRTY=16m AOS_FP_MAX_REFRESH_PAGES=8192 AOS_FP_CONVERGE_PAGES=2048
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_DIRTY=16m AOS_FP_MAX_REFRESH_PAGES=8192 AOS_FP_CONVERGE_PAGES=6144
```

The first command limits writes per running refresh. It stops before
writing the first excess page. The host observes all tags in each
2 MiB frame it reads, including any uncopied suffix of the last frame.
The second and third commands keep that ceiling at 8192 pages and
set a separate convergence target. A completed refresh above target
gets another try, up to three total. If all three exceed the goal,
the controller discards the standby and verifies the live source.
If a refresh fits, the final frozen pass still scans the complete
512 MiB and has no target-based truncation. No page count predicts
elapsed time or establishes a bandwidth guarantee.

To replay, supply three evidence directories in the order above.
The retained set can be checked from the repository root.

```sh
d=docs/qualification/dec21/ram-pressure
RAM_RUNS="$d/cap $d/persistent $d/move" make qualification-check-ram-pressure
```

The replay expects the specified fixture, including a single admitted
refresh on the move path. It checks the release transactions after
both cancellations and invokes the full v7 transfer checker on the
move. A missed application deadline returns nonzero after emitting
functional results. These receipts rely on the local controller.

### Reproduce the replica replacement test

Use a separate disposable Linux build tree. Start the 6144-page
command above. During its source build, read the worker PID from
guardian.json in the new evidence directory. In a second shell set
`pid` to that worker and `bin` to the absolute path of this scratch
tree's _build/cargo/debug/xtask. Confirm no other builds share it.

```sh
test "$(readlink /proc/$pid/exe)" = "$bin" || exit 1
tmp=$(mktemp "$bin.copy.XXXXXX") || exit 1
cp -p "$bin" "$tmp" && cmp "$bin" "$tmp" && mv -T "$tmp" "$bin" || exit 1
test "$(readlink /proc/$pid/exe)" = "$bin (deleted)" || exit 1
stat -Lc '%D %i' "/proc/$pid/exe" "$bin"
```

Watch events.jsonl for the block-receiver launch. Before it exits,
find the worker child with argument qualification-replica in
/proc/$pid/task/$pid/children. Compare the device and inode of that
child's /proc entry for exe with the worker's. They must agree and
differ from the replacement. Require a complete release receipt.
The copy retains the original contents. Do not use this procedure
on shared builds, installed executables or active deployments.

### Stock application stream across a direct cut

Use the Linux direct pre-copy prerequisites with the existing AArch64
Buildroot guest. Run three times in separate builds or sequentially.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=stream
```

For the negative case replace transfer with busy-cancel. Keep the
private storage provider write pending throughout all twelve attempts.
Expect a running source, no destination dispatch or grant and a valid
digest from the original shell on the source after cancellation.

The guest shell starts a stock sha256sum on /dev/zero. Its PID and
Linux start time must survive, with increasing user CPU ticks. Another
sha256sum reads from a named pipe. The same shell keeps its writer on
descriptor 8. Before pre-copy the shell sends the 16 ASCII instance
bytes and 524288 zero bytes. The reader must be sleeping. After the
cut the controller verifies that reader's PID and start ticks, appends
the seven bytes of `finish-` and the instance, closes the descriptor,
waits for the reader and compares the returned digest with a host
calculation. Both applications run through the existing console. The
FP upload socket and port 82 forwarding are absent. The controller
does not inspect process identity or instruction addresses to decide
when a cut is eligible.

This checks guest application progress and pipe state on one Linux
configuration. It does not establish which task occupied the vCPU at
suspension. The transfer independently verifies the FP register bank
and guest RAM, the TCP workload and persistent writes. The five-second
application gate still uses the original TCP callback. The subsequent
console and FIFO checks run outside that interval.

Replay the three direct moves with the existing series gate.

```sh
FP_RUNS="$(echo docs/qualification/dec21/stock-stream/direct/checkpoint-*)" make qualification-check-fp-series
```

Expect nonzero on the retained timing misses. A functional result
requires the two process histories and digest, matching FP bank and
RAM readback, ownership checks, storage denials and final release.
The checker rejects a series mixing the stock and uploaded workloads.
The trusted host can forge events. These checks test continuity under
the lab assumptions and do not establish remote identity.

### Linux monotonic clock during direct transfer

Run this command three times in fresh qualification runs.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock
```

The optional AArch64 FP workload issues Linux clock_gettime syscalls
using CLOCK_MONOTONIC, interleaved with a fixed EL0 decrement loop.
It publishes a snapshot after 256 readings in its own control page.
The controller reads that snapshot before pre-copy. The process keeps
sampling until the destination signals it, takes another 256 samples,
publishes final statistics and returns the FP bank. Each snapshot
contains five 16-digit hexadecimal fields in order, first and latest
timestamps in ns, sample count, largest forward gap in ns and number
of backward steps. The controller waits for exit before the second
read. An unsuccessful syscall exits the workload with status 2.

The maximum gap covers the whole observation window, including normal
guest scheduling. A stopped virtual clock can hide host elapsed time.
The guest cannot locate the exact cut from these readings. The series
gate separately checks the host callback against five seconds.

```sh
FP_RUNS="$(echo docs/qualification/dec21/guest-clock/direct/checkpoint-*)" make qualification-check-fp-series
```

### Concurrent quorum staging and paused RAM verification

Run three times with the existing Linux file-backed v7 prerequisites.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=fence
```

After source reap and local fence sync, the controller starts a scoped
RAM reader while recording the cut and storage acknowledgement in the
quorum. It waits for both results even on error. The reader only hashes
the previously populated 512 MiB seed in frame order. It uses the trusted
controller's file descriptor and shares its process privileges. No new
sandbox or remote access is provided. The receiver stays stopped and
disconnected. Disk staging still follows acknowledgement. Import checks
the open file identity, ABI, frozen digest and complete frame map before
using this earlier readback. The receiver must independently re-export
matching RAM, vCPU, FP, device and interrupt state before commit.

Use `AOS_FP_STAGE=fence-damage` in place of `fence` to change one byte
before the reader starts. Require a nonzero exit, fence-read-rejected,
staged ownership and no activation. For a second fault, apply
[late.patch](dec21/fence-read/late.patch) in a disposable checkout with
`git apply docs/qualification/dec21/fence-read/late.patch` and repeat the
original command. This changes guest RAM after both checks and disk
staging. Require a RAM mismatch before commit. Discard the test checkout.

Replay with the original exclusive five-second limit.

```sh
FP_RUNS="$(echo docs/qualification/dec21/fence-read/direct/checkpoint-*)" make qualification-check-fp-series
```

The conservative overlap in microseconds is the sum of the quorum and
RAM intervals less their enclosing duration and one rounding unit,
clamped to zero. It measures concurrent elapsed time, including waits.
It cannot predict savings across different host loads.

### Bounded early FP-context retry

Run at least three fresh trials using the concurrent fence setup.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=fence AOS_FP_BACKOFF=context
```

Each attempt first suspends the vCPU. The VMM still requires aligned
EL0t execution, empty list registers, admissible virtual timer state
and quiescent devices. The controller still verifies the full cut.
Only the explicit FP-context refusal selects the early wait, after
a confirmed source resume. The wait by attempt number is 23, 46,
69, 137, 274 then 411 ms. Timer and block refusals keep 137, 274
then 411 ms. The twelfth refusal resumes the source and cancels
without another sleep. All attempts count toward callback latency.

Replay the compact evidence with

```sh
FP_RUNS="$(echo docs/qualification/dec21/context-retry/direct/checkpoint-*)" make qualification-check-fp-series
```

Demand at least one shortened wait across the series. A cohort of
first-attempt successes cannot establish retry behavior. The replay
checker independently reconstructs refusal, saved mode, pending
interrupts, resume and earliest next request. Its timing checks
assume an honest local controller and recorded monotonic timestamps.

For a cancellation test, use a disposable tree and apply
`git apply docs/qualification/dec21/context-retry/withhold.patch`.
Repeat the transfer command. This fault withholds even eligible cuts
at the controller. Expect a nonzero exit after 12 resumes, a source
challenge and the cancellation path. Require no storage handoff,
commit or dispatch. Keep these results outside performance series.

### Read the previous RAM pass during source stop

Repeat the following on the trusted Linux QEMU host with the v7 direct
pre-copy dependencies. Retain every result including timing misses.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
```

After the controller accepts a suspended cut, a scoped worker reads
the paused receiver's second pass in guest frame order and verifies
its complete SHA-256. The controller disconnects the console, stops
the source board, checks the write witness, revokes storage and tests
the denial. It joins the worker on both success and error. Only after
both succeed may the controller apply differences from the frozen
source. It requires the original memory descriptor identity and frame
map, a stopped receiver, an idle link and the expected disk image.
The ordinary final source and destination hashes and the later
concurrent quorum staging checks remain in effect.

For the corruption test apply
`git apply docs/qualification/dec21/stop-read/damage.patch` in a
disposable checkout and repeat the command. Expect a nonzero exit with
a guest RAM digest mismatch. Check for two running passes, the damage
event, source write denial, no frozen pass and no ownership transfer.
The source can already be fenced at failure. Never infer authority
to restart a writer from a missing destination acknowledgement.

Replay the measured cohort with the same application deadline and
context retry evidence requirements.

```sh
FP_RUNS="$(echo docs/qualification/dec21/stop-read/direct/checkpoint-*)" make qualification-check-fp-series
```

The stop and quorum timings describe separate operations. Each
overlap lower bound uses independently timed components inside one
outer interval. Both include scheduling waits. The stop-read option
does not change the start of the callback timer.

### Rebuild a damaged RAM image from the fenced source

Use the trusted direct AArch64 transfer setup. Run the following
unmodified first to exercise the healthy delta path.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-reseed AOS_FP_BACKOFF=context
```

This option permits one full overwrite only if the previous online
receiver image was completely readable but its digest changed. The
source must remain paused, its disk access revoked and its memory
available. The receiver stays paused and disconnected. Both frame
maps and the memory file binding must match. The frozen pass writes
all 256 frames, verifies an independent readback and checks the
frozen source again through QMP before source exit. The original
quorum stage, frozen seed check, device and CPU import, VMM re-export,
epoch grant, switch attachment and callback checks still apply.

For the damaged cohort, in a disposable tree apply
`git apply docs/qualification/dec21/stop-read/damage.patch`
and repeat the command three times. The patch corrupts byte 4095
of the first receiver frame after two successful online passes.
Require different expected and observed digests, a full third pass,
reseed-reference matching the export and receiver, and only one
writable owner. Repeating with AOS_FP_STAGE=stop-read must refuse
the same corruption. For a second failure, additionally apply
`git apply docs/qualification/dec21/reseed/second.patch` and use
stop-reseed. The second patch corrupts the last byte written by
the full overwrite before readback. Require nonzero exit without
another rebuild, source ownership handoff or destination dispatch.
Discard both patches after testing.

Replay the three damaged transfers with

```sh
FP_RUNS="$(echo docs/qualification/dec21/reseed/direct/checkpoint-*)" make qualification-check-fp-series
```

The opt-in recovery increases interruption and requires intact source
RAM. It cannot revive a crashed source or qualify suspect hardware.
No step grants a writer based on the previous online image.

To test source loss during the independent read, use a fresh disposable
tree with the damage patch and `git apply docs/qualification/dec21/reseed/lost.patch`
instead of second.patch. Run stop-reseed. The fault kills and waits
for the test's source QEMU after the first successful QMP span. Require
reseed-source-lost after the complete third pass, no completed
reseed-reference, no ownership commit, no new writer and a nonzero
exit. This injects loss of an emulator process on the same machine.
It does not simulate power loss or certify cross-host durability.

### Source emulator loss with retained host memory

This Linux QEMU qualification profile is limited to the RAM rebuild
path. It requires the original controller and its open descriptor for
the unlinked 2 GiB source memory file, private disk service, isolated
switch, receiver and local quorum. The guest has 512 MiB. The host
must permit access to the controller's descriptor via procfs and to
the verifier's memory map. Never relax host procfs policy to run it.

In a disposable qualification checkout, use the same damage and
source-loss faults as the previous test. Repeat the make command
with fresh workloads at least three times.

```sh
git apply docs/qualification/dec21/stop-read/damage.patch
git apply docs/qualification/dec21/reseed/lost.patch
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-witness AOS_FP_BACKOFF=context
```

The test kills and waits for the original source QEMU after one
successful 32 MiB QMP span. The controller requires the completed
source cut, revoked storage, full receiver replacement and verified
readback. On failure of the next span it must observe SIGKILL for
the owned source child. It starts a separate QEMU machine of type
none with no disk, network or guest image. The verifier remains in
prelaunch under -S. Its only source memory mapping must be private,
read-only, at offset zero and match the device, inode and length of
the unlinked file. The controller checks the mapping and run state
before and after reading. The virt board's 0x40000000 physical base
is subtracted when reading the same guest frames through this
zero-based machine. Require each original span hash and the entire
image hash to match. Quit and reap the verifier before staging.

For the strict control use stop-reseed instead of stop-witness.
For the changed-file control additionally apply
`git apply docs/qualification/dec21/witness/tamper.patch` to the
two-patch setup. For early loss use only damage.patch and
`git apply docs/qualification/dec21/witness/early.patch` in a fresh
checkout. Each control must exit nonzero without granting a writer
or dispatching the guest. Discard the fault patches after testing.

```sh
FP_RUNS="$(echo docs/qualification/dec21/witness/direct/checkpoint-*)" make qualification-check-fp-series
```

The controller remains trusted. No file descriptor or seL4 capability
crosses machines. A power failure destroys the assumptions behind this
test. No recovery is authorized merely by a closed monitor socket.

### Kernel seals for retained board memory

Use a Linux lab host with memfd file seals, procfs access between
the controller and its QEMU children, and headroom for a 2 GiB
source board plus the existing receiver and workload. Use the same
[host and workload](#source-emulator-loss-with-retained-host-memory)
in a disposable checkout. Each run must start fresh.

```sh
git apply docs/qualification/dec21/stop-read/damage.patch
git apply docs/qualification/dec21/reseed/lost.patch
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-sealed AOS_FP_BACKOFF=context
```

The controller requests a sealable anonymous file, sets its size,
locks growth and shrinkage, and keeps a read-only descriptor. Source
QEMU opens it through procfs with a shared writable mapping. After
confirmed source death the controller temporarily opens a writer to
set F_SEAL_WRITE and F_SEAL_SEAL and checks all four bits with
F_GET_SEALS. A surviving shared writable mapping must stop recovery.
The reader still rechecks the original prefix and full digest to
detect changes made before sealing. A healthy transfer that never
needs a verifier does not claim a post-exit seal.

For separate failure trials add one of these patches to the two
above before running Make. The [alias](dec21/sealed/alias.patch)
keeps a writable mapping across the seal attempt and requires EBUSY.
The [write](dec21/witness/tamper.patch) tries to flip a guest byte
after sealing. Require EPERM. Neither run may launch the verifier
or stage an owner. Run the checker from an unpatched checkout.

```sh
FP_RUNS="$(echo docs/qualification/dec21/sealed/direct/checkpoint-*)" make qualification-check-fp-series
```

### Direct sweep timing

On the Linux lab host with the [receiver prerequisites](#file-backed-v7-pre-copy),
run the first command three times with fresh evidence directories.
Set FP_RUNS to the three space-separated paths printed by the runs.
The second command below instead checks the archived combined runs.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
FP_RUNS="$(echo docs/qualification/dec21/hash-pipeline/bounded/checkpoint-*)" make qualification-check-fp-series
```

Inspect functional and all_callbacks_under_limit separately. A missed
deadline fails Make even if every transfer completed. frozen_sweep_us
measures the final scan including readback. final_stop brackets the
suspension interval. The application timer includes attempts before the
final stop and subsequent network activity. The disk observation gap
measures the interval across two observed workload writes.

Use separate runs for safety checks. Compare takes an independent
QMP snapshot. Damage changes one byte before receiver readback.
The one-page cap must cancel online replication while the original
source can still run. Omit both source and limit for the QMP-only path.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_RAM=compare
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_RAM=damage
make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_SOURCE_RAM=file AOS_FP_MAX_REFRESH_PAGES=1
```

### Paced FP-context export retries

The optional paced policy leaves the first three waits unchanged.
After a confirmed source resume following FP-context refusal, attempts
4 through 8 wait 69 ms each. Attempts 9, 10 and 11 wait 137, 274
and 411 ms. A twelfth refusal ends the attempt sequence with no
extra sleep. Busy block devices and asserted virtual timers still
use 137, 274 then 411 ms. No eligibility or ownership test changes.

Use the [direct timing setup](#direct-sweep-timing) and repeat each
of these commands in fresh directories. Keep all outcomes. Run
the checker on each complete group of at least three moves separately.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=paced
FP_RUNS="$(echo docs/qualification/dec21/context-pace/early/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/context-pace/paced/checkpoint-*)" make qualification-check-fp-series
```

The checker requires agreement between the policy in the trace
and the receipt. It reconstructs the minimum time from each resume
to the next suspend request. Earlier traces without either flag use
the original context policy. A paced cohort must exercise at least
one changed wait on attempts 4 through 10. The twelfth attempt can
only end a successful series if accepted. Never combine different
policies or discard slow transfers to satisfy the deadline.

Read retry_coverage and all_callbacks_under_limit alongside functional.
An incomplete retry sample fails the command even when all submitted
receipts are valid. Check the cancelled directory separately. A failed
move cannot serve as a completed transfer in a timing cohort.

The context_retry fields rejected_min_us and rejected_max_us bound
the sum of the earlier pauses, excluding the accepted cut. For each
refused attempt the lower bound starts after the suspend reply and
ends before the resume request. The upper bound spans both calls.
Each bound includes one microsecond of rounding allowance per interval.
wait_ms sums the requested delays after resume. Scheduling delays can
extend elapsed time. These measurements do not establish a bound on
future runs or absence of interruptions visible to guest applications.

### Quorum transaction exit waits

Use the [direct clock command](#direct-sweep-timing) at least three
times. Linux attempts pidfd_open on the controller's own etcdctl
transaction child. Where unavailable, the existing child polling loop
remains available. Lease operations and standalone reads are unchanged.
Run these checks on the saved groups with the same replay binary.

```sh
FP_RUNS="$(echo docs/qualification/dec21/exit-wait/poll/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/exit-wait/pidfd/checkpoint-*)" make qualification-check-fp-series
make qualification-cluster
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=mismatch AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel
```

The timing checks return failure on any missed application deadline.
Expect the storage mismatch to fail in staged ownership. Check for
absence of commit and dispatch. Each successful context move with
transaction telemetry must preserve the twelve ordered transitions
from storage revocation through dispatch intent. Include negative
authority probes and duplicate denials. The transaction sum covers
the durable launch event, process creation, client authentication,
server work, reply and exit collection. It excludes preparing the
input file, parsing the response, writing the transaction event,
separate leases and standalone reads. Never interpret the sum as
network latency or time purely inside etcd.

Legacy receipts without transaction telemetry remain readable and
have no measured transaction sum. A mixed wait implementation cannot
qualify a timing series. The local replay trusts the controller and
cannot detect removal of all telemetry from an otherwise valid trace.

### Guest shell counters on direct migration

Use the [direct timing setup](#direct-sweep-timing) and clock workload.
Repeat each command with fresh run directories. Use FP_RUNS with
paths to new receipts or replay the reduced samples below.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context AOS_FP_JOB=trace
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context AOS_FP_JOB=background
FP_RUNS="$(echo docs/qualification/dec21/clock-job/trace/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/clock-job/background/checkpoint-*)" make qualification-check-fp-series
```

Both modes sample the guest shell after the retained download, after
sha256sum and after the HTTP callback. Only the competing floating-point
witness changes priority, from nice 0 to nice +10. The command still
checks its process identity and priority after restore. The guest
kernel and migration protocol are unchanged. The shell can run without
instrumentation by omitting AOS_FP_JOB. The direct profile also supports
background-plain with context or split retries. Keep gateway recovery separate.

Read guest_job.digest and guest_job.callback in the series JSON.
Entries one through four are shell user and system ticks followed by
waited child user and system ticks. With schedstat, entries five to
seven are shell runtime and run queue delay in ns and timeslices.
Child run queue delay is unavailable. The host relay's fin_to_syn_us
spans the observed download close to the HTTP callback SYN. Null
means no observable interval. Never subtract guest clock readings
from host timestamps. These measurements include instrumentation
cost. Treat guest counters as diagnostic data only.

### Direct clock replay with and without shell sampling

Use the Linux [direct sweep setup](#direct-sweep-timing). Run each
profile three times in independent evidence directories. Concurrent
pairs require separate build trees and private storage. Shared build
trees would replace each other's source and receiver images. Use the
same machine model, storage transfer, v7 guest, scheduling period, IPC
pressure and context retries. Only the sampled case reads the shell
CPU counters. Both cases require the same nice +10 FP process to remain
runnable, with its PID and start ticks intact. Both check the clock,
retained download, callback, write history and migrated FP bank.

```sh
export TMPDIR=/var/tmp
export AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_WORKLOAD=clock
export AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_JOB=background-plain
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_JOB=background
```

Replay from the repository root. Each command returns nonzero on any
callback at or above five seconds. The JSON report precedes the error.
Use fresh receipt paths in FP_RUNS to score a new series.

```sh
FP_RUNS="$(echo docs/qualification/dec21/plain-clock/plain/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo docs/qualification/dec21/plain-clock/traced/checkpoint-*)" make qualification-check-fp-series
cargo test --offline -p xtask --lib event_
cargo test --offline -p xtask --lib dispatch_belongs_to_the_committed_writer
```

For direct clock transfers, ownership_replayed records whether the
checker reproduced the independent-v1 ownership identifier. It uses the
execution image, instance, disk, format, component digests and virtual
counter state. It checks timer translation modulo 2^64, cross-checks
writer PIDs against denial events and requires a unique dispatch intent
before dispatch. The caller must retain receiver_image when reducing
new receipts. Historical unlabelled clock receipts missing that image
can still be timed with ownership_replayed=false. Keep them in a separate
series. The verifier trusts the local record producer. An operator able
to replace the complete history could fabricate internally consistent
records. This test grants no tenant inspection authority.

### Direct clock retries by refusal reason

Use separate private Linux build trees as above. The optional split
policy changes waits only. A busy disk advances a storage counter and
waits 69, 138, 207, 276, 345 and then 411 ms. FP-context refusals count
independently and wait 23, 46, 69, 137, 274 and then 411 ms. Virtual timer
refusals keep the original overall attempt schedule. Every refusal
requires a successful source resume. Attempt twelve has no further wait.
Neither the capture predicate nor the five-second callback limit changes.

```sh
export TMPDIR=/var/tmp AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel
unset AOS_FP_JOB AOS_FP_WORKLOAD AOS_FP_STAGE
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy-cancel AOS_FP_BACKOFF=split
export AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=transfer AOS_FP_BACKOFF=context
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=transfer AOS_FP_BACKOFF=split
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy AOS_FP_BACKOFF=split
```

Use at least three fresh full transfers per group. For independent
replay use these commands from the repository root. Check exit status
and the JSON fields functional, retry_coverage and all_callbacks_under_limit
separately. The cancelled trial has no destination callback.

```sh
proof=docs/qualification/dec21/split-clock
make qualification-check-fp-cancel FP_CANCEL_RUN="$proof/cancel"
FP_RUNS="$(echo "$proof"/base/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/split/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/release/checkpoint-*)" make qualification-check-fp-series
```

The replay checker derives waits from observed causes, including mixed
sequences. same_sequence_context_ms applies the original schedule to
that fixed sequence. Different waits can change the sequence itself.
Do not treat that difference as measured downtime saved. The held trial
also checks that the source writer completed the blocked operation before
revocation. Run busy-cancel to test persistent pressure, rollback and
source progress. Neither case establishes remote hardware fencing.

### VMM block drain observations

The v7 source VMM publishes a diagnostic on the existing private export
page at word 510, outside guest_export_t. A busy probe arms generation
2k−1 for the kth refusal. The response pump publishes 2k after servicing
responses and observing an idle block device. Only the test build with
both export and EL0 enabled writes the word. The host controller reads
the aligned little-endian word from the private 2 GiB source backing.
A positive observation says nothing about a later queue or other devices.

The optional drain policy replaces only the split policy's busy sleeps.
The source runs during polling. Each unsuccessful read costs a 2 ms
sleep unless the budget expired. The budgets are 1500 ms first and
200 ms thereafter with a hard cap of 800 reads per wait. Host scheduling
and I/O can extend elapsed time. On completion or timeout request a
fresh suspended export with all usual checks. Never poll after refusal
twelve. On invalid input cancel the standby and verify source survival
before reporting failure. A missing signal can consume the full budget.
The policy is local to the single source handoff experiment.

Use the same local Linux build prerequisites as the split trials.
Repeat the last command at least three times in fresh runs.

```sh
export TMPDIR=/var/tmp AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_BACKOFF=drain
unset AOS_FP_JOB AOS_FP_WORKLOAD AOS_FP_STAGE
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy-cancel
export AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_STORAGE=busy
```

The series checker reports requested sleeps in wait_ms and measured
polling separately in polls.elapsed_us. A completed generation is required
for drain series coverage even when polling took longer than a fixed
sleep. The five-second application deadline is unchanged and a missed
deadline returns a failing exit status even after successful ownership
and state checks. See the [records](dec21/drain-clock/README.md).

### Final receiver backing scan

The controller still reads the post-import VMM page and distributor
through QMP. After validating the layout it checks the page, distributor
and each frame address against the receiver's original boot map. It reads
all 256 frames in guest order through the retained receiver descriptor
while QEMU is paused. The hash and instance-token check cover all 512 MiB.
A scan contributes no new field to the ownership cut. CPU, interrupt,
device, clock, volume and quorum checks remain in place.

Use a disposable local Linux tree with the direct clock prerequisites.
Run each positive command at least three times and keep groups separate.
The default uses QMP pmemsave. The compare mode reads both ways during
one pause. The file mode uses the receiver backing for frame contents.
Damage flips the final byte in the paused guest and must exit nonzero.

```sh
export TMPDIR=/var/tmp AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_STORAGE=transfer
export AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock
export AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
unset AOS_FP_TARGET_SCAN
timeout -k 15 530 make qualification-checkpoint-fp-precopy
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=compare
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=file
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=damage
```

For damage inspect receiver-scan for different digests and require
receiver-scan-rejected with a reaped receiver and staged owner, denied
early writes and no commitment or dispatch. The source is already gone.
Treat a post-fence failure as an availability loss. Do not infer that a
rollback or restart is safe from a staged owner alone. The private lab
guardian tears down its ephemeral volume and quorum. See the
[receipts](dec21/receiver-backing/README.md).

### Post-fence RAM repair

On the direct Linux v7 clock path the protected profile captures the
stopped source's 512 MiB guest frame set in guest order before source
exit. Reserve that additional private space per run. The controller
checks the source and file digests, instance token and byte count and
syncs the copy and directory. The temporary file lives only for this
experiment and contains tenant data.

Only a final RAM digest mismatch on an otherwise validated paused
receiver can start a repair. The controller requires an isolated port
and checks staged ownership, the source and disk fences and absence of
a prior target audit record against the original cut. It checks the
opened file before modifying the receiver, then checks all bytes again
during the rewrite. The same boot map and same QEMU process remain
in use. It repeats the VMM export, full backing and QMP reads, and
quorum check before normal CPU, interrupt, device, timer, volume and
ownership admission. There is no retry of a second mismatch.

Use the exports in [final receiver backing scan](#final-receiver-backing-scan)
and fresh private Linux build trees. Run each positive case at least
three times. Protected performs an ordinary transfer with a repair copy.
Repair flips the last receiver byte after import. The last two commands
also change the rescue copy or repeat receiver damage and must fail.

```sh
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=protected
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=repair
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=repair-bad
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=repair-repeat
```

Check [evidence](dec21/receiver-repair/README.md) separately for
application timing and functional results. An aborted repair after
source exit is an outage. Keep ownership fenced if any check fails.
Never start a second receiver or recreate the source from this file.
A host crash, controller loss, untrusted VMM or damaged control page
requires separate recovery machinery.

### Receiver loss after import

Use Linux, the [final receiver scan](#final-receiver-backing-scan)
environment exports and separate private build trees. Each launch needs
room for the protected RAM copy and two private disk images in addition
to the ordinary staging files. Repeat the first command at least three
times. The last two intentionally fail.

```sh
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-bad-ram
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-bad-disk
```

The harness verifies that the first receiver imported FP state while
paused and isolated, probes a denied write, kills and waits for its
QEMU process, then retires its NBD provider. No execution permission has
been issued. The controller checks the staged cut, validates the private
RAM copy and the frozen transfer volume and admits one new standby.
Its disk, QMP, private NIC, backing and provider are fresh. Frame
addresses come from this boot. The original RAM digest, register banks,
virtual devices, interrupts and counter state remain bound to the cut.
Both the file scan and QMP must match. The second fence check precedes
normal commit, writer grant and dispatch. The same controller retains
the workload's peer and continues the application exchange.

The corruption commands alter only the last byte of a disposable input
after the first provider exits. Require replacement-refused with staged
ownership and no replacement, commitment or activation. Preserve failures
even if an application callback succeeded. A successful run also needs
disk journal verification, writer revocation, receiver exit and final
capacity release. See [replay and records](dec21/receiver-loss/README.md).

## Reserved receiver after import

Use the [final backing scan](#final-receiver-backing-scan) environment
exports above on Linux. Run the first command three times with separate
evidence directories. Allow three simultaneous 2048 MiB QEMU boards,
a 512 MiB rescue copy and private staging space. The second command
must fail after both receiver exits.

```sh
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-ready
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-ready-lost
```

The counterfactual cold control uses `replace`. The spare boots with a
private blank disk before the source stops. Check both ABI probes and
the slot owner, then use only the original frozen inputs after primary
loss. The handoff timer starts just before killing the primary and
ends when the controller selects the checked spare. The later guest
import, clock adjustment, storage grant and dispatch all count toward
application interruption. Failing the spare leaves the cut staged for
the remainder of the disposable cluster's life. There is no automatic
restart. See [records](dec21/reserved-receiver/README.md).

### Parallel spare transfer

Use the [same Linux environment](#final-receiver-backing-scan) and
capacity as the [reserved trial](#reserved-receiver-after-import).
Collect three unique runs of the first command. The second injects a
fault and must fail. Keep the third as a separate serial control.

```sh
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-parallel
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-parallel-damage
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-ready
```

After retiring the imported primary, stage disk and RAM together on
the already admitted spare. The RAM worker hashes the rescue input in
guest order while the controller copies, syncs and verifies the disk.
Recheck the frame map before register import. After import, hold the
spare paused for two independent reads of the same 512 MiB. The
controller reads through QMP and a scoped thread reads the backing
file. Join before accepting either digest and compare both against
the source pin. A mismatch blocks activation. The damage control
flips the last guest byte before either final reader starts.

The two measured overlap lower bounds use the sum of the inner
durations less the enclosing wall interval and one microsecond of
rounding allowance, floored at zero. These bounds show concurrent
intervals. They cannot establish a corresponding reduction in pause
time. Keep the application deadline independent of both.

### Storage service loss

Use the private Linux lab with the same receiver images, host tools,
quorum and disk preparation as [parallel transfer](#parallel-spare-transfer).
The transfer Make target creates new instances and disposable storage.
No physical disk or network changes are required. Run each positive
profile three times in a dedicated checkout. Run sequentially when
sharing a build directory.

```sh
export TMPDIR=/var/tmp AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_STORAGE=transfer
export AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock
export AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
unset AOS_FP_TARGET_SCAN
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=compare
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-storage
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-storage-overlap
```

The comparison exercises a planned transfer. The next two cases inject
a storage outage on the imported primary before any dispatch permit.
Only the last one overlaps the stopped source sweep with copying,
hashing, syncing and rereading rescue RAM. Both reads use the same
validated frame extents in guest order. The spare remains disconnected
during staging. The live controller checks the paused QEMU process
after a real failed read through hd0, then separately kills and reaps
it before rechecking the staged owner. Keep the primary exit and
the spare's subsequent admission evidence together.

Both commands below must exit nonzero. A timeout is inconclusive.
For the first, pass the reported evidence directory to the loss
checker. Require both failed rollback attempts, two staged owner
checks and no dispatch. For the second require a source RAM copy
mismatch after the final sweep, no rescue-ready, source-reaped or
commit marker, and clean guardian teardown.

```sh
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-storage-lost
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=replace-storage-corrupt
```

Replay the [retained trials](dec21/provider-loss/README.md) separately.
The series command returns nonzero on a missed application deadline.
A successful rejection replay confirms the expected failure sequence.
It does not turn an interrupted transfer into a recovery success.

```sh
proof="$PWD/docs/qualification/dec21/provider-loss"
FP_LOSS="$(echo "$proof"/lost/checkpoint-*)" make qualification-check-fp-loss
FP_RUNS="$(echo "$proof"/serial/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/overlap/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/normal/checkpoint-*)" make qualification-check-fp-series
```

### Planned parallel validation

Prepare the same private Linux checkout, receiver images and tools as
[storage service loss](#storage-service-loss). Use a fresh shell for
the quorum and reload checks. The destructive record injections apply
only to a new disposable cluster created inside the test.

```sh
make qualification-cluster-readback
make qualification-cluster
make qualification-cluster-cooldown
make qualification-checkpoint-controller-restart
make qualification-checkpoint-controller-loss
make qualification-checkpoint-fp-exhaust AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_RELOAD=1
export TMPDIR=/var/tmp AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD=seven
export AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel AOS_FP_STORAGE=transfer
export AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock
export AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
for trial in 1 2 3; do
  timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=planned-parallel || break
done
# Negative control. Expect final receiver RAM mismatch and staged ownership.
timeout -k 15 530 make qualification-checkpoint-fp-precopy AOS_FP_TARGET_SCAN=planned-parallel-damage
```

Use the three emitted directories as the space-separated FP_RUNS argument.
To replay the first atomic cohort from versioned receipts run

```sh
FP_RUNS="$(echo docs/qualification/dec21/planned-check/atomic/checkpoint-*)" make qualification-check-fp-series
```

Both the QMP and backing reads must match the frozen guest before commit.
Inject corruption before either starts. Confirm the receiver exited,
the early write failed and no dispatch occurred. The controller checks
the refused reverse transaction and then uses one [etcd transaction](https://etcd.io/docs/v3.5/learning/api/#transaction)
to read owner, cooldown and audit. A newer snapshot can contain an older
common modification revision. Only cooldown may be leased. Check its
remaining TTL separately. The client retries an unsuccessful read process
up to twice. A decoded rejection or malformed successful response stops
the handoff. A missing readback leaves the target unapproved for dispatch.
Keep source storage fenced and inspect the durable decision and dispatch
record before recovery. See [results and limits](dec21/planned-check/README.md).

### Planned live transfer under load

Use [the measured profile and replay instructions](dec21/live-migration/README.md)
to qualify the direct path with the page writer and timer active.
The dedicated checker rejects a legacy or mixed series.
