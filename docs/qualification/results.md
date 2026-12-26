# Local qualification ledger · 2026-12-19 Pacific
[Arm FPU ownership](dec24/trace-gpr/README.md) replayed seven instrumented boots and recorded separate compiler, runtime and TCB policy trials. No variant passed every pilot. Keep #492 open.
The [paired cutoff and priority campaign](dec24/trace-cutoff/README.md) passed 27/30 functional checks and 7/30 complete cost checks. All three late pairs exceeded one second before signaling the collector.
The [image-bound paired campaign](dec24/trace-images/README.md) passed 28/30 functional checks and 11/30 complete cost checks. [Caller-funded status](dec24/trace-funded/README.md) passed zero of six complete cost checks. #492 remains open.
See [Arm serial page isolation](dec24/serial-pages/README.md) and [UART input and configuration grants](dec24/serial-authority/README.md).
See [PL011 receive work and overflow](dec24/serial-overflow/README.md) for the UART continuation and loss tests.
See [PL011 admission](dec24/serial-quota/README.md) for caller quotas and root and collector reservations.
See [cancellation after intent](dec24/intent-cancel/README.md) and [wire header checks](dec24/serial-header/README.md).
See [active ARM writer revocation](volume.md#revoke-an-active-guest-storage-grant) for the quorum, NBD and guest failure matrix.
See [grant retirement and crash recovery](dec24/grant-recovery/README.md) and [the updated paired series](dec24/trace-fanout/README.md).
See [child response ownership](dec24/child-handoff/README.md) for the Arm late writer and withdrawn capability tests.

See [storage-side revocation](volume.md#exercise-storage-side-revocation) for the ARM guest and stale NBD writer gate.
See [the single-command guardian recovery series](volume.md#run-the-guardian-recovery-series) for a disposable end-to-end ARM recovery test.
See [witnessed controller loss](volume.md#recover-a-witnessed-controller-loss) for the single-use restart after the controller stops before dispatch.
See [stopped voter recovery](volume.md#reopen-a-stopped-voter-set) for the ARM volume park, restart and release audit.
See [unused destination dispatch](volume.md#recovery-after-a-refused-first-launch) for conditional replacement after a voter relay interruption.
See [worker grant removal](volume.md#remove-voter-access-before-guest-launch) for the replacement startup protocol and relay fault tests.
See [private network trials](volume.md#private-volume-worker-network) for isolated worker loopback and the scoped voter relay.
See [Linux volume worker isolation](volume.md#linux-process-boundary-for-volume-recovery) for the host namespace tests and remaining shared authority.
See [volume worker authority](volume.md#volume-worker-authority) for the separate worker certificates and full voter restart.
See [persistent ARM writes](volume.md#preserve-synchronized-destination-writes) for the opt-in journal and its durability boundary.
See [active writer recovery](volume.md#recover-from-loss-during-guest-writes) for the scratch write loss boundary.
See [worker recovery against surviving quorum](volume.md#continue-under-the-original-quorum) for the subsequent ARM volume trials.
See [cold volume handoff](volume.md#trial-ledger--december-20-2026-pacific) for the authenticated storage transfer and admission failures.
See [collector fault and trace costs](trace-batch.md#collector-fault-and-console-contention) for the fault test and 30-boot series.
See [warm handoff with a running disk writer](writer.md) for additional storage and failure scenarios.
See the [Intel PCI ledger](pci.md#trial-ledger) for later Rocky and NixOS device results.
See [Intel CPU admission and Rocky boot](rocky.md) for the updated distribution boundary.
See the [standby trials](standby.md) for quorum handoff timing and failure injection.
See the [ARM media, checkpoint and initrd follow-up](arm-checkpoint.md) for later results.
See the [independent stopped receiver and recovery ledger](receiver.md) for the current import boundary.
See the [HP and Pi bundle, trace and fenced checkpoint results](followup.md) for subsequent runs.


Read alongside [acceptance](acceptance.md), [audit and privilege matrix](audit.md),
[platform decisions](decisions.md) and [reproduction](runbook.md). All runs
were local. No fleet changes, physical boot, release approval or formal
assurance follows from a green row. The thresholds in acceptance are targets.

## Inputs and reproducibility

Linux x86-64 7.0.0-48-generic on an Intel Core i9-14900KF, Ubuntu 26.04.1,
GNU Make 4.4.1, GCC 15.2, Rust 1.98 and Clang 23
`f6e4e71fcdbff98cb060f87695c75f00b43bf918`. QEMU 10.2.1,
GRUB 2.14-2ubuntu2.1, host OVMF 2025.11-3ubuntu7.4, etcd and etcdctl
3.5.16-10. Nested VMX tests used the separate pinned OVMF in the runbook.
Use an empty build directory. Retain the output path and exact options.

* M0 baseline `5f075df625a694821f4a8c4b5c04f180344bd787`.
  From a clean clone, run each target in order with
  `make BOARD=qemu_virt_aarch64 GUEST_OS=none QEMU_TEST_TIMEOUT=300 TARGET`.
  `sdk-check`, `test-host`, `gate-aarch64`, `test-child-spawn`,
  `test-cap-lending`, `test-native-rust` and `test-guest-login` all exited
  zero. The initial native image had 15 manifest entries and SHA-256
  `40e50eaf2b7c2cdd7b78f10b2ad167ec7f01c7c59c4ce1ad77631561df65a717`.
  See local `logs/status` and target logs. Two empty-output builds in a
  second path with the four-board SDK yielded
  `88bce7aa39689d6df43b2f2370350e352248e9575fa1dd12be03954165502225`
  each. Signed PDs include checkout-dependent DWARF. Never compare unrelated
  build variants or use these digests as production trust anchors.
* M0 reproducible for the native image with `AGENTOS_REMAP_PATHS=1`.
  Two fresh builds with different checkout and SDK paths produced
  `888a8a7d36599c6d8c6d2eedc95d73d440fe8c22ed7c28ed18e52421bada43d9`.
  The longer path exceeded QEMU's Unix socket limit. The first launch
  failed before any serial output. With the private short socket fallback
  both paths have a passing boot and the longer path also passed
  `test-native-rust` including NIC ARP responses. See `remap-small.log`,
  `agentos-qemu-BurtJf.qemu.stderr` and `long-*.log`. The opt-in compiler
  flag and long-path fix landed in `a92009171a`. No cross-toolchain, ISO,
  loader or guest reproducibility claim.
* [SDK digests](sdk.sha256) cover generated kernel configs and ELF files
  from the four-board archive in the runbook. Verify from the extracted SDK
  with `sha256sum -c /path/to/docs/qualification/sdk.sha256`.
  The initially cached release omitted RISC-V. Its other three release
  directories compared equal to the corresponding archive trees.
  SDK and vendored source checks passed. RISC-V image verification, trust
  and boot were skipped by the three-board gate. Separate
  `make test-image-verify test-trust-anchor test-riscv64` targets passed with
  the four-board SDK, including nine-PD boot. See `sdk4-*.log`, `riscv4.log`.
  The optional remoteOS SDL executable was absent.
* Source scopes matter. The media and full gate used `823dc555b6`.
  `d239ef765c` tightened quorum and console probes, with separate host,
  ring and log isolation runs. `d7e5e52e1b` changed the guest test workload.
  Additional development runs used scratch trees containing the relevant
  changes. This is cumulative evidence, not a single release-candidate run.
  The local bundle is `_build/evidence/qualified-823dc555b6`. Raw logs are
  private and excluded from Git. Paths in raw command transcripts refer to
  the original scratch directories. [Machine-readable summaries](evidence.json) accompany
  this document. Missing or filtered events cannot be inferred from them.

## What crossed a real boundary

|Stage and verdict|Evidence and limits|
|---|---|
|M1 emulator pass, hardware blocked|[media.rs](../../xtask/src/qualification/media.rs), bundle serial captures and events. Q35 UEFI optical 5147 ms, USB 5142 ms, installed GPT 5154 ms. Five generic domains launched. GRUB's video warning did not prevent serial boot. A modified nameserver ELF failed verification in 4144 ms before domain launch. QMP quit in all four cases. No physical console or cold reset.|
|M2 partial|[Parent](../../tests/child-spawn/parent_pd.c), [child](../../tests/child-spawn/child_pd.c), root and `child2.log`. 100 untyped pool exhaustion/revoke cycles with stale-cap and clean-page checks, each with real child notification and shared frame, followed by a root-attributed withheld-page fault. Separate lending and native tests. Network, operator, block and serial isolation targets passed (10, 7, 8, 8 probe modes respectively, see `*.candidate.log`). These are distinct scenarios. No proof of 100 full sandbox lifetimes with an independently timed peer, whole-system accounting or side-channel protection.|
|M3 partial|[Producer](../../platform/include/platform/log_ring.h), [drain](../../services/log-drain/log_drain.c), `refined-test-log-*.log`. Fragments, sanitized controls, producer identity, loss under an oversize append and three isolation faults passed. Host benchmark `fast-IAKtyL/log-cost.log` had 30 pairs. Median incremental cost 43.23 ns/op, largest pair mean 66.85 ns/op. Subtract counter time and divide by operations per pair. This is neither target p99 nor end-to-end overhead. Missing secure collection, scheduling traces and collector crash test.|
|M4 partial|Separate Ubuntu fixture and FreeBSD DVD CC logins and guest I/O passed twice. Secondary GPT, entropy and clock warnings remain. `extra-test-guest-*.log` also covers two RAM recycle cycles and block drain with pending work. VMX reset, VMX entry and pinned ring-3 Linux userspace tests passed, including lifecycle and I/O checks. Three NixOS media runs passed, including `nixos-9EfrmF` in 108602 ms and `nixos-DzQ2eE` in 92009 ms. Checked distribution identity, current system, uptime, 1 MiB from vda, 16 MiB of generated data and ping. No sustained hour or physical isolation result.|
|M5 partial lab|[quorum.rs](../../xtask/src/qualification/quorum.rs) uses three actual loopback etcd voters, temporary mutual TLS and a single controller. Rejected a peer identity on the client interface, killed leader, suspended another member, lost majority, restored reads and checked owner. Duplicate CAS operations refused. Same Linux host and trust domain. No durable node enrollment, independently fenced storage or controller crash reconciliation.|
|M6 lab only|[handoff.rs](../../xtask/src/qualification/handoff.rs) stops and moves the entire A57 board. Source reaped before target execution. Split one 16384-byte HTTP body across the move, checked SHA-256, shell PID, token, sequential RAM writes, two uptime samples and post-move ping. The one-host gateway survives separately. A pair of uptime samples cannot bound clock jumps. No isolated guest export, replicated disk, live copy, physical link or continuous-service guarantee.|
|M7 partial lab|[placement.rs](../../xtask/src/qualification/placement.rs) tests stale samples, capacity, ties and cooldown. Cluster runs sampled QMP RAM three times, moved a 2 GiB board between 2 and 4 GiB logical slots, lowering peak reservation from 100% to 50%, and declined reversal. Separate cold recovery lost volatile data as expected. No physical load measurement, durable restart or fleet balancing.|
|M8 incomplete|Host tests, fault runs, media refusal and trace saturation are short checks. No 24 h soak, upgrade loop, rollback or leak certification. The aggregate integration and soak commands are provided for repeat campaigns. Individual constituent runs have separate evidence.|

## Failures and corrections

* VMX reset exhausted the 65536-exit budget without a configuration report.
  [Firmware](../../platform/guest-vmm/x86_firmware.c) now reports the
  no-payload case after the completed fw_cfg read and PCI prerequisites.
  See `gate-x86_64-firmware-reset.last.log` and both `*.retry.log` files.
  Missing kernel and OVMF inputs failed userspace setup. The pinned run
  succeeded separately in `userspace.log`.
* Rocky Linux 9.9 failed first at build, then at explicit admission.
  The stock initrd is 228806140 bytes against a 67108864-byte limit. See
  `rocky-dIQ41M/guest.log`. No modified initrd or RHEL claim. The physical
  suite correctly failed without an asset and transcript.
* An implicit QEMU floppy interfered with the lab. Explicit devices and
  multiple readiness pings fixed initial configuration and first-packet
  failures. Leader turnover also exposed a transaction timeout and warnings
  mixed with protocol bytes. Wait for a linearizable read after election,
  separate stderr, never blindly repeat writes. Client errors can surface
  as broken pipes. Confirm certificate refusal at the server during the probe.
* In `cluster-TJTCYM` the console announced completion but the shell wait
  did not produce the digest. This remains a failed run. A fresh guest now
  records successful download and writer completion in RAM. The controller
  still requires the independent digest and sequence checks.

## Dependency and handoff ledger

GitHub Issues and Projects track outstanding work. The acceptance table defines each gate.

|Order|Required output and dependency|
|---|---|
|M1/M4|Dedicated PC99 model, approved removable media procedure, serial, reset and DMA evidence before device enablement.|
|M2/M3|Supervised lifetime and peer deadline tests, protected events and collector failure before tenant access.|
|M4|Verified stock image fitting transport and sustained mixed guest workload after isolation gates.|
|M5|Dedicated nodes, quorum, durable identity and external storage/network fences after hardware qualification.|
|M6|Versioned per-VM state, atomic volume cut and connection probes after M5.|
|M7/M8|Multi-host pressure, loss, recovery, upgrade and soak after M6.|

## Handoff measurements

Three consecutive `make qualification-cluster` runs after the guest completion
fix. No silent retry. All times below are milliseconds. QEMU transfer time
is QMP's total-time. Host pause spans stop request through confirmed running.
Request to verified payload includes starting the destination, moving the
board, reconnecting management and obtaining guest digest output. It does
not measure exact application blackout. RAM bytes are QMP transferred bytes.
The HTTP connection uses a single split response, with no reconnection logic.

|Run directory|RAM bytes|QEMU transfer|Host pause|Request to verified payload|Ordered volatile writes|Guest uptime before → after (s)|
|---|---:|---:|---:|---:|---:|---|
|cluster-xb3aI9|216128565|1604|1934|4814|6|19.45 → 30.69|
|cluster-dtmt7f|216149058|1602|1911|4545|7|18.87 → 31.92|
|cluster-wH2U88|216157194|1548|1844|4198|6|20.89 → 31.00|

Each ran on one host with a pre-established private Unix network, one
TCG CPU, fixed virtual devices and no shared writable disk. The whole
emulator was stopped before copying. This does not exercise dirty tracking,
a long-lived production stream, a 10 Gbit/s link or independent power loss.
No guest software handled a migration notification. Guest timing and network
delay can reveal the pause. This does not qualify M6.

### Failure boundaries and subsequent validation

The independent `handoff-TB7EJx` run recorded 1787 ms host pause. All four
`make qualification-failures` probes passed with the revised workload.

|Receipt|Observed consequence|
|---|---|
|interrupted-Gbt5W2|Killed receiver after partial transfer. Source resumed after 125 ms and completed the digest and write checks.|
|partition-pcMcZb|Removed gateway. Guest ping failed while the CC path and source remained operational. No handoff attempted.|
|recovery-zDWFk1|Killed destination after commit and workload verification. Cold boot completed checks after 21335 ms. Volatile files were gone. No TCP preservation across a crash.|
|storage-ymZ0AH|Forced ENOSPC writing the local fence receipt to /dev/full after source exit. Destination stayed stopped and was reaped. This was not a volume replication test.|

The three-board `make gate QEMU_TEST_TIMEOUT=300` at `823dc555b6` exited
zero with 35 board pass lines including reboot, routing, anti-spoofing,
detach and recreation. See `final-gate.log` and `vnet-two-guest-nMEs9z`.
Host tests and `cargo test -p xtask` at `a92009171a` passed (171 unit
tests plus two integration tests in `long-xtask.log`).

The PL011 changes at `be44aff566` use the same endpoint grants.
`serial-test-host.log` covers denial on all five slot operations, closed
slot reuse across different badges, malformed lengths and empty reply tails.
The child-spawn test in `peer3.log` checked the live PL011 endpoint,
including foreign status denial, malformed length, an empty seL4 message
and 100 successful own-slot status responses while the dedicated pool was
exhausted. The test checks a distinct service's progress during the pool
test. It does not establish peer latency under an arbitrary CPU hog.
Two preliminary timed variants expired. A diagnostic marker in the second
run narrowed the stall to the counter-read interval. The final probe
does not read the counter or claim a measured per-request deadline.

### Final code and media

Revision `be44aff5668cb16cacc6f4d9a2869850128dc487` added the PL011 checks,
changing the signed PD bytes. The two new clean checkouts with path mapping
again booted byte-identical native images (default AArch64, no guest).
SHA-256 is `50077fa6187c5cde333d8586003cfe68b9ad75e92c745f704f581eb05a0d8e6e`.
The final bundle is `_build/evidence/qualified-be44aff566`. It includes
`SHA256SUMS`, media, serial, events and additional logs. Earlier results and
failed trials are retained in the original bundle.

|File|SHA-256|QEMU boot through QMP exit|
|---|---|---|
|agentos-pc99.iso|5bbd8c56953a56e7fc48bc78b6a89db2a80542b20ae9f1101ca9b0640a5a28a4|4737 ms optical, 4738 ms USB|
|agentos-pc99.raw|321b1568fa76672c01fdee74a7ae5ab873fd1dc906f4595fa3e21380a4138ac4|4740 ms installed GPT|

Negative media again refused nameserver (3737 ms). No attempt was made to
make ISO or GPT packaging deterministic. The local serial regression also
passed log rings, log isolation, Ubuntu and FreeBSD console challenges,
and all four failure scenarios. Recovery took 20827 ms and interrupted
transfer rolled back in 130 ms. The additional cluster run `cluster-bWNVjl`
paused for 1848 ms. Check the individual events and console transcripts.

The intermediate four-board gate at `a92009171a` stopped after 44 board pass
lines because a concurrent guest login already held TCP 12223. This is a
failed gate. The host port belongs to the FreeBSD profile even when the
Make-level test SSH port is changed. Serialize guest and VNET scenarios.

The network and serial isolation suites passed again after PL011 hardening.
The separate mixed workload on the earlier `a92009171a` code timed out at
420 s with a udev warning. Retrying with 900 s retained the warning,
reached authenticated login at 675277 ms and passed terminal, identity,
files and processes, networking and package checks followed by three
interleaved native NIC exchanges and live guest pings. See `mixed.log`
in the first bundle and `mixed-retry.log` in the final one. This modified
Casper fixture requests emergency.target. It does not qualify a normal
stock Ubuntu boot. The soak wrapper now uses the tested 900 s deadline
(`ed43a9915a`). The fast suite and 171 + 2 xtask tests passed on this
final code. No full soak took place.

The final target gate passed. `make gate QEMU_TEST_TIMEOUT=300` with the
four-board SDK exited zero with 45 board pass lines (25 AArch64, ten
RISC-V and ten generic x86-64). The optional remoteOS SDL test skipped.
This used a scratch tree with all changed code files compared against
`be44aff566`. The subsequent soak-only timeout edit did not affect these
targets. See `secured-gate.log`, `secured.status`, `vnet-two-guest-WGoOmA`
and `serial-regression.status` in the final bundle. Both local bundles
include an `EVIDENCE_SHA256` index. Check with `sha256sum -c EVIDENCE_SHA256`
and separately `sha256sum -c SHA256SUMS`. The indexes establish local file
consistency only.

## Implementation evidence, December 20

The following implementations already exist in the ancestry of
origin/main 5f075df625. Local gates exercised the qualification branch.
See the private `_build/evidence/dec20-pci/pci-gate.log`
and reproduce with the individual Make targets below.

|Area|Source and local evidence|
|---|---|
|Authority|cf26468dc0, `make test-authority`. Boot descriptor counts, repeated reads, CC and agentctl agreement, valid page read then root-observed write fault. No live capability enumeration.|
|Capability lending|0f748fdf3b, [library](../../kernel/agentos-root-task/include/cap_lend.h), `make test-cap-lending`. Verified borrowed pattern, live subdelegation, descendant revocation and fault on later access. Previously copied data survives.|
|Fault handling|876c24c140, [root fault installer](../../kernel/agentos-root-task/src/main.c), `make test-child-spawn`. The parent submits a TCB via a separate endpoint. Root installs the badged handler directly and observed the withheld read fault. The parent still chooses the TCB. T5 already used direct root installation.|
|Fault ring|fff9ab125b, [ring initialization](../../services/fault-handler/fault_handler.c), `make test-fault-handler test-authority`. AArch64 IPC loop, ring boundary round trips and one private ring frame verified.|
|RISC-V|41e6305a5c and [CI gate](../../.github/workflows/ci.yml). Local `make test-riscv64` verified the signed manifest, 9 of 9 PD starts, boot completion and zero reported faults. No hosted Actions result inferred.|

## December 20 campaign

The newer runs below supplement the dated baseline above. See the
[runbook](runbook.md), [source manifest](dec20/campaign-source.sha256),
[PCI ledger](pci.md), [writer and failure results](writer.md) and
[serial cost and collector tests](trace-batch.md). The [paired build](dec20/pair-5zGT6S.json)
produced a PC99 UEFI ISO, PC99 GPT image and Pi 5B diagnostic SD image.
The generic PC99 and ARM virt tests ran in QEMU. FAT readback verified
packaging for the Pi. There is no physical boot or cluster installation
evidence. The PC99 and Pi outputs cannot yet form the proposed cluster.

### Ownership and persistence

These runs transfer the **whole emulated board** on one host. The
controller, QMP endpoints and storage remain trusted. The three etcd
members use mTLS on loopback. The timing column measures stop to running,
excluding later guest challenges.

|Run|Pause|Observed behavior|
|---|---:|---|
|[Control](dec20/cluster-FsesCK.json) · [events](dec20/cluster-FsesCK.jsonl)|1.897 s|The same shell and HTTP payload survived after admission, leader loss and temporary quorum loss.|
|[Cooldown](dec20/cluster-cooldown-miPntX.json) · [events](dec20/cluster-cooldown-miPntX.jsonl)|1.872 s|Reverse transaction refused immediately and again after 300 s. Expiry observed 321.388 s after the post-challenge observation began. Owner and audit kept revision 6. Shell 136 still reached the gateway. A new epoch succeeded only in the post-exit test. No second launch.|
|[Restart](dec20/cluster-restart-MCfn6A.json) · [events](dec20/cluster-restart-MCfn6A.jsonl)|1.911 s|All store processes exited. A linearizable read timed out. Shell 135 reached the gateway during the outage. Restart from existing stores elected term 4 with matching IDs. All seven records, including their revisions and cooldown lease association, matched before and after the stale requests. Shell 135 responded again.|

The restart measurement of 7.779 s includes the failed read, guest
challenge, restart, election, verification and rejected transactions.
It is neither guest downtime nor a maximum recovery time. The controller
survived. No multi-host consensus deployment, controller failover,
power-loss durability or independently enforced storage lease was tested.

### Earlier diagnostic pair

[Pair dT5Tui](dec20/pair-dT5Tui.json) supersedes the earlier two-domain
diagnostic. The [observed lines](dec20/pair-dT5Tui.txt) include the
two QEMU-only excessive grant cases. Both produced the expected failure.
The positive diagnostic exercised a protected call after both kernel
faults. The three [published hashes](dec20/pair-dT5Tui.sha256) matched
when the local bundle was copied back to
`_build/evidence/pair-dT5Tui/diagnostics`. These files are local build
outputs. To regenerate them use `make qualification-pair`. Use the new
bundle's own checksum file since build paths and packaging can differ.

See the [PCI reruns](pci.md#failed-state-and-rerun).

### Load and recovery receipts

The [fast suite](dec20/fast-XtVjqw.json) passed after fixing Rust
formatting. The first fast and integration invocations stopped on the
same formatting error. Host testing includes a [serial acknowledgement
test](../../tests/platform/test_log_serial.c) with intentionally truncated
replies. The optional external remoteos-sdl check was skipped.

The [updated large initrd probe](dec20/large-initrd-l8nHr2.json) passed
with the candidate sources. The 228,806,140-byte archive includes
padding before a small fixture. Ring-3 execution, block and network I/O,
teardown and zeroed pool reuse were required. The [warm writer repeat](writer.md#source-matched-repeat)
used independent boards and a per-guest cut. Neither result qualifies a
production migration or unattended host recovery.

The 24-hour run began on madmax in a private Linux checkout using
[these earlier inputs](dec20/soak-source.sha256). The first native and
Ubuntu live fixture passed after 834.252 s, including SSH and three
interleaved guest network responses. Its board handoff passed after
60.403 s with 1.665 s from stop to running. See the [cycle events](dec20/soak-first.jsonl).
The run uses a disposable user service with a 26-hour limit, 14 GiB
memory cap and five CPUs of quota. One completed cycle gives no
24-hour stability or leak result. This fixture uses a Casper overlay.

### OS image replacement

The [previous clean build](dec20/vnet-prior.json) at 61dedae5a0 passed
the dual-guest routing test. A first attempt in a copied checkout had
an extra untracked PCI profile, which the old parser correctly refused.
The successful baseline used the previous tree without that profile.
The [development candidate](dec20/rollback-source.sha256) then passed
[ten cycles](dec20/rollback.json). Each of the [20 boots](dec20/rollback.jsonl)
used a distinct QEMU process. Reconciliation, fresh guest creation, DHCP
assignment and renewal, DNS answers, routed traffic and spoof checks
took 63.518 to 71.314 seconds per switch. Durable generation remained
14. The two subsequent intended detach and reattach edits account for
generation 16 in the final receipt. Numeric guest handles 1 and 2 recur
across boots and confer no persistent identity. The active controller
format remained unchanged. This is a cold image replacement test with
volatile guests. No in-place rollback of running guests was attempted.

The candidate [VNET gate](dec20/vnet-gate.json) also passed with the
[3d28d4bc40 implementation](dec20/final-source.sha256). Source paths in these
receipts identify private Linux scratch trees. Where source_tree_clean
is false, use the recorded implementation hashes and the base checkout
together. The scratch HEAD alone does not identify the tested changes.

### Integration replay

The [integration suite](dec20/integration-qwqIHh.json) passed all
[17 steps](dec20/integration-qwqIHh.jsonl) in 1,865.398 s.
The [14 nested qualification results](dec20/integration-children.json)
include interruption, partition, local storage exhaustion, recovery,
quorum and loss. The guest login checks exercised Ubuntu and FreeBSD
console prompts through CC. The [cold recovery trial](dec20/checkpoint-recovery-mqwT8L.json)
took 22.861 s from loss to service. It recovered the post-handoff disk
under epoch 3 with a new network and lost volatile state. These runs
used the [gate inputs](dec20/gate8-source.sha256) before the later
failed-state guard, Rocky workload parser and Pi changes. They are
separate from the final image and profile regressions.

### Reproducibility investigation

A clean checkout of 3d28d4bc40 passed 191 xtask unit and two additional
tests, `make gate QEMU_TEST_TIMEOUT=300`, and five further log probes.
The combined log had 50 QEMU PASS lines, including the [clean VNET receipt](dec20/vnet-clean.json).
The initial clean [media comparison](dec20/pair-gAeiuv.json)
matched the Pi SD image, ARM native image and virt diagnostic. The ARM
virt loader embedded build paths. The two PC99 root modules also
differed despite identical seL4 kernels. A first change remapped paths
and pinned time, GPT and FAT metadata. This matched the EFI executable
and raw disk, but the two rescue ISOs still differed at ten bytes.
That included a volume serial in the EFI filesystem. The replacement
uses a separately formatted ESP and xorriso with explicit dates. It
retains both optical and USB boot and the rejected-module control.

Use the [base source hashes](dec20/final-source.sha256) together with the
[two packaging changes](dec20/media-rebuild.sha256). The loader flag
stamp prevents reuse of objects from the other path-mapping mode.
[Build A](dec20/pair-tAggch.json) and [build B](dec20/pair-rwgzac.json)
ran from separate paths. The isolated experimental pair9 build used an
earlier guest tree and is excluded from the source comparison. Only the
three files under diagnostics are positive media. Standalone EFI files
and the overgrant and tamper variants outside that directory are test
artifacts.

### Rebuilt media handoff

The [clean rerun at 4715fff51e](dec20/pair-xl6X2t.json) produced identical
[media hashes](dec20/pair-xl6X2t.sha256) and [ARM artifact hashes](dec20/pair-xl6X2t-arm.sha256)
to builds A and B. The copied files passed all three checksum manifests.
The [launch events](dec20/pair-xl6X2t.jsonl) show QMP shutdown for
each case. PC99 optical and USB each took 4.662 s, GPT took 4.693 s and
the emulated AMD port sink took 4.663 s. The altered nameserver failed
verification in 3.661 s. Both excessive ARM grants failed the diagnostic
as expected. Use the current local bundle
`_build/evidence/pair-xl6X2t/diagnostics` in place of older diagnostic
builds. The tested rebuilds used one Linux host and the same tools and
SDK. There is no cross-toolchain reproducibility or physical boot claim.

### Renewal failure

A later replacement campaign completed [18 of 20 switches](dec20/rollback-incomplete.jsonl).
The nineteenth boot logged a second DHCP grant, but the response ended
at `VNET_RENEW_0_311_O` before the shell prompt. The missing final
character failed the test. The evidence cannot localize the loss to a
specific producer or transport. In 12baea40f3 the guest now counts lease
grants for the correct address and server, checks that the count rose
after SIGUSR1 and verifies its configured address. It emits a short count
summary in place of both complete DHCP transcripts. The host still
requires exact markers and a service counter increase. Raw console
transport under burst load remains a separate reliability risk.

### Clean implementation gate

At [12baea40f3](dec20/vnet-final.json) the Linux checkout was clean
before and after testing. On the evidence branch, verify the [changed implementation files](dec20/campaign-source.sha256)
relative to 61dedae5a0. Use the pinned SDK and prerequisites from the
[runbook](runbook.md), then run the following sequentially.

```sh
sha256sum -c docs/qualification/dec20/campaign-source.sha256
cargo test -p xtask
make gate QEMU_TEST_TIMEOUT=300
```

191 unit tests and two additional Rust tests passed. The gate ran
test-host and produced 45 QEMU PASS lines. The optional external
remoteos-sdl test was skipped. The combined private log is
`_build/evidence/dec20-series/pci-gate14.log` with SHA-256
`cca80876435815238a48dba80cb60f66c8d005f3f73680aa8994336e36d0a03e`.
The VNET test recorded four complete grant counter transitions, with
two guests before and after reboot. This gate does not include the
separate multi-boot cost gate or the 24-hour campaign. Source receipts
for the latter identify their earlier variants.

### Renewal rerun and soak checkpoint

After the grant check change, `make qualification-vnet-rollback` passed
[20 alternating switches](dec20/rollback-final.jsonl) in ten cycles.
All 20 QEMU PIDs were distinct. Both images replayed generation 14.
Switches took 67.396–74.888 s each (1,424.533 s summed). The guest log
recorded 44 lines starting with `grants=1,2`. The [final receipt](dec20/rollback-final.json)
also covers port detach and reattach and guest recreation with handles
changing from 1,2 to 1,3. This rerun used a dirty development checkout
with the pre-rustfmt version of the renewal probe. The clean gate above
exercised the formatted probe separately. Local logs are under
`_build/evidence/dec20-series/vnet-two-guest-raWGAX/`.

At 14:48 PST on December 20 the [soak events](dec20/soak-progress.jsonl)
showed five completed mixed workload and handoff cycles and a sixth
mixed run in progress. The 24-hour requirement remains open.

### Media after the ring producer change

The revised PD binaries change the image hashes. Keep earlier receipts
with their own images. For this revision use
`_build/evidence/pair-27aLgP/diagnostics/`. The [first success](dec20/pair-vpKcsA.json)
and [repeat](dec20/pair-27aLgP.json) have identical [first](dec20/pair-vpKcsA.sha256)
and [second](dec20/pair-27aLgP.sha256) manifests. All three files passed
readback after copying. QEMU exercised PC99, native ARM virt and the
separate Microkit diagnostic with both overgrant controls. The Pi 5B
image still has only offline FAT verification.

Two earlier attempts failed during U-Boot configuration because the
relocated [Bison data](dec20/pair-hTcx82.json) and then the
[m4 executable](dec20/pair-ZGXQSS.json) were outside the configured
system paths. For a private tool prefix set BISON_PKGDATADIR to its
share/bison directory and M4 to the absolute m4 executable. Use the
matching host include and library paths. See the [runbook](runbook.md)
for the rest of the build requirements.

### Trace recovery and writer timing regression

The [trace investigation](trace-batch.md#two-span-producer-and-recovery-after-truncation)
keeps M3 open. The [writer timing trials](writer.md#observed-write-gap-on-december-20)
retain the staging failure and distinguish backing-file visibility from
dispatch. The [soak snapshot](dec20/soak-six.jsonl) contains six complete
mixed and handoff cycles and the seventh launch on the earlier soak
sources. At 15:06 PST the service was active. This is partial evidence.

Separate private Linux checkouts at 2196f5a2dd held uncommitted changes
during the tests. The implementation content maps to the commits below.
The gate includes test-host. Both gates skipped the optional external
remoteos-sdl check. Logs remain under `_build/evidence/trace-gap/`.

|Implementation|Command|Observed result|Local log SHA-256|
|---|---|---|---|
|9681d84901|`make gate QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12775`|45 QEMU PASS lines including [VNET](dec20/vnet-span.json)|`f29678e3b4f99a3c2f8c0d2aecde918889eef79e9b544bcf195f1bd1cf034dd5`|
|6b3e6a0e56|`make gate QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12776`|45 QEMU PASS lines including [VNET](dec20/vnet-recovery.json)|`82ff2afa78e949fad77ab33e23fd2f3e32131021569fae6316b19d5bff996949`|
|b7d1e09e2c|`cargo test -p xtask`|192 unit and two other tests passed. Separate writer fault matrix exercised the added host observer.|`2f8def4f129f0fe7d7d1fdbd7e0fa43eb3c8a01fe3d69c41c96592ee46412b84`|

### Cold restart after independent activation

The host-only qualification changes relative to abeae10a7f are identified
by [source hashes](dec20/active-writer-source.sha256). Two private checkouts
on madmax ran the [reproduction commands](runbook.md#recover-a-transferred-guest-after-a-writer-crash).
`cargo test -p xtask` passed 194 unit and two additional tests.
`make test-host` passed with the optional remoteos-sdl binary unavailable.
The four QEMU scenarios passed. The [active writer trial and two controls](writer.md#december-20-active-writer-evidence)
cover independent guest import. The distinct [whole-board regression](dec20/checkpoint-recovery-7rW25G.json)
recovered service in 27.580 s. Local host logs and serial captures are
under `_build/evidence/active-writer/`. The previous general OS gate
predates this harness change. No kernel, PD, guest or media bytes were
changed by this increment. Physical fencing and crash survival of the
control plane remain open.

### Controller process loss at the ownership boundary

The [controller lab](controller.md) records the failed development
trials, two successful replacements with competing claimants, loss of
a claimed permission and the ordinary writer control. The [source
manifest](dec20/controller-source.sha256) covers the host changes
relative to 438738859d. On madmax `cargo test -p xtask` passed 196
unit tests and two additional tests. `make test-host` passed with the
optional remoteos-sdl check skipped. Oversized and non-loopback worker
requests returned status 1 and empty stdout. Logs are in
`_build/evidence/controller/`. The earlier general gate predates these
host-only changes. No physical isolation, independent supervisor failover
or general timing guarantee follows from these tests.

The [long soak](dec20/soak-seven.jsonl) on its earlier inputs recorded
seven complete cycles and the start of an eighth. Its 24-hour gate
remains open.

## PC99 display trial

The first attempt set gfxpayload before Multiboot2. All services started
but BootInfo had 0x50c extra bytes and the QMP dump was black at the
sampled origin. Moving the mode request after the module and choosing
1024×768×32 gave 0x532 bytes, including the 38-byte framebuffer record.
The [root path](../../kernel/agentos-root-task/src/main.c) now calls
pc99_mark at fault wait only after signature verification and all five
successful TCB starts. Its [parser tests](../../tests/platform/test_pc99_marker.c)
exercise truncation, duplicate descriptors, overflow and wrong geometry.
The [runbook](runbook.md#pc99-display-check) describes physical limitations.

Two [initial](dec20/pair-soCsUZ.json) [runs](dec20/pair-VAwpHf.json)
with [these sources](dec20/hp-before-normalization.sha256) passed the
boot cases. The display-only USB observations were [1856 ms](dec20/pair-soCsUZ.jsonl)
and [1821 ms](dec20/pair-VAwpHf.jsonl). The [first](dec20/pair-soCsUZ.sha256)
and [second](dec20/pair-VAwpHf.sha256) raw image hashes agreed. ISO bytes
39311 and 39318 differed (one-based cmp positions). Both encoded the
Rock Ridge mode for EFI.IMG, 0600 versus 0644. The packer now fixes
UID, GID and modes. During retest [one run](dec20/pair-LaMExR.json)
saw EPIPE after the optical pattern check during QMP shutdown. The monitor
now writes the newline and JSON in one buffer. A separate newline after
QEMU parses quit could race shutdown. The exact failing syscall was
not traced. The harness still requires the quit reply and process exit.

The final `make qualification-pair` trials under [umask 077](dec20/pair-hB03sG.json)
and [umask 022](dec20/pair-3bZZcV.json) used [these changes](dec20/hp-source.sha256)
relative to 9488902976. The [first manifest](dec20/pair-hB03sG.sha256)
matches the [second](dec20/pair-3bZZcV.sha256) for all three images.
Both [QMP event](dec20/pair-hB03sG.jsonl) [sets](dec20/pair-3bZZcV.jsonl)
show a complete 512×16 pattern on optical, USB, GPT and the AMD port
probe. The EPYC-Rome-v2 USB GPT boots without UART or debugcon first
showed it at 1834 and 1832 ms from launch. Both retained the pattern
at the two-second follow-up. Both no-VGA runs reached fault wait on
serial and both negative media refused the altered nameserver without
the pattern. QMP shutdown passed throughout. ARM virt boot and read/write
overgrant detection passed. The Pi 5B gate covers FAT readback only.

Local handoff is `_build/evidence/pair-hB03sG/diagnostics/`. The three
copied files passed `sha256sum -c SHA256SUMS`. These are diagnostics.
The HP panel, Pi boot and a deployable cluster installer remain open.

See the [concurrent copy trials](writer.md#concurrent-copy-evidence)
for eight checkpoint scenarios and the [changed worker](dec20/frozen-source.sha256).
The service gap remains unresolved. The running 24-hour soak uses the earlier
[soak sources](dec20/soak-source.sha256) and cannot qualify these changes.

The combined host tree passed `cargo test -p xtask` (197 unit and two
integration tests) and `make test-host`, with the optional remoteos-sdl
binary unavailable. Evidence beside the local media includes hp-host2.unit
and hp-host2.log, PC99 PPM captures and serial logs for both architectures.

`make gate QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12775` exited zero
with [45 QEMU PASS lines](dec20/hp-gate.log.txt), including two-guest
VNET routing and reconciliation. This checkout matched the final target
and C test sources. Its host harness preceded the AMD USB-only case,
ISO normalization, QMP framing and concurrent disk staging. Those paths
were exercised separately above. [Log hashes](dec20/hp-tests.sha256)
apply to the local evidence directory. The remoteos-sdl skip applies
to the gate too.

## Receiver replacement with an admitted spare

See the [three-slot decision](decisions.md#reserving-replacement-capacity-before-a-planned-cut),
[12 QEMU replacement trials](standby.md#replacement-timing-evidence)
and [stopped import and corruption probes](receiver.md#december-20-streamed-receiver-checks).
The application response target remains open. These are host qualification
changes only. The final host tree passed `cargo test -p xtask` (199 unit
and two integration tests) and `make test-host` with the optional
remoteos-sdl binary missing. The prior OS gate and ongoing long soak
use earlier source variants. Neither is a regression result for this
host harness. No physical or cross-host qualification follows.

## Supervisor failure and reservation cleanup

All ten [local crash trials](supervisor.md) passed. Each of five
barriers ran once with two slots and once with three. Across 85 decisions
there were ten successful releases. All replay attempts failed. The
subreaper verified 22 emulator deaths in 10–144 ms per trial. Verified
release took 5,358–5,513 ms including the intentional quorum timeout.
Both active targets acknowledged 17 records after a four-record source
cut. Disk readback found 18 with two slots and 17 with three. The extra
record was outside the acknowledged prefix. These are single-host
Buildroot observations with zero remaining writers and no restart.
See the [receipts](dec20/supervisor-trials.jsonl) and [pilot failures
and control](supervisor.md#december-20-evidence-and-limitations).

## Cold reboot from a fenced writer after supervisor death

The [local restart procedure](supervisor.md#cold-restart-after-supervisor-loss)
uses AArch64 Buildroot on QEMU 10.2.1 and three private etcd 3.5.16
members. The [receipts](dec20/restart-trials.jsonl) include the initial
two- and three-slot boots in 34,934 and 35,557 ms and the earlier
supervisor-alive recovery control in 28,231 ms. The final two cases
checked the fence audit before boot and again after shutdown.

| Slots | Fence reply | Reap ms | Guest response ms | Verified release ms | Acknowledged / on disk |
|---|---|---:|---:|---:|---:|
| 2 | Received | 91 | 32,814 | 33,067 | 15 / 15 |
| 3 | Reconciler killed | 111 | 33,496 | 33,752 | 17 / 17 |

Each started with four source records. Both denied stale-digest
admission, repeated admission and old-owner release. A fresh instance
read the saved payload and last record, made a new durable write and
reached the private gateway. Both were shut down and released after
validation. These timings include the deliberate loss of quorum and
measure cold boot with lost connections. They give no availability
bound for a fleet or a general guest. The outer process and its disks
remained available. Loss of that process remains a separate risk.

The final host suite passed with the optional remoteos-sdl binary
absent. The xtask run passed 201 library and two additional tests.
The three-slot writing regression also retired capacity without restart on both source variants.

## Local custodian replacement

All six [subreaper loss cases](custody.md) and the two-slot control
passed. Each [final trace](dec20/custody-trials.jsonl) contains one
successful epoch-3 admission, one cold readback and one successful
release. Every replacement rejected truncated inventory, a byte-identical
source inode substitution, damaged target or boot bytes, retained lock,
live custodian, minority timeout, stale owner and duplicate takeover.
The spare cases also rejected a stale slot revision. Both finished cases
rejected a changed final disk.

| Slots | Stop | Supervisor kill to guest ms | Custodian kill to receipt ms | Acknowledged / disk |
|---|---|---:|---:|---:|
| 2 | before | 33,284 | 32,793 | 15 / 15 |
| 2 | admitted | 32,313 | 31,828 | 18 / 19 |
| 2 | finished | 27,592 | 6,254 | 19 / 19 |
| 3 | before | 34,289 | 33,930 | 16 / 17 |
| 3 | admitted | 32,635 | 31,901 | 16 / 17 |
| 3 | finished | 28,306 | 6,827 | 15 / 16 |

The control took 30,971 ms to respond. In finished the replacement
verifies release only. Tests ran concurrently on one Linux host with
QEMU 10.2.1, Buildroot AArch64 and etcd 3.5.16. Each cell is a single
observation. The new guest loses the original RAM and TCP connections.
The [final hashes](dec20/custody-final.sha256) identify changes over
6f71b8d4f6. The host suite passed with optional remoteos-sdl skipped.
Cargo passed 201 library and two additional tests.

[Earlier receipts](dec20/custody-pilots.jsonl) preserve the
[first variant](dec20/custody-source.sha256) and
[inode checks](dec20/takeover-source.sha256). EkNNMa and xvKH3r exceeded
the /tmp user quota, also seen during a host build. The supervisor now
respects TMPDIR. The final runs used /var/tmp on ext4. In 0Ae0As,
NlBymZ, YRx2Xs and V4T3tG the parser read console diagnostics before
the JSON response. The final worker creates a separate replacement.json.
Raw private logs remain under _build/evidence/custody-1220.

## Workload identity and revocation

Three final [etcd role trials](dec20/roles-trials.jsonl) each recorded
65 denied commands plus the separate transaction refusals. An otherwise
permitted transaction could not compare a different tenant's value.
All three members restarted from their old data, retained the original
decision, denied revoked callers and allowed the unaffected workload.
The [role runbook](roles.md) distinguishes the separate store and QEMU
experiments.

**Existing watch revocation failed as an isolation guarantee.** All three
final trials, the initial experiment and the first rotation trial delivered
the retired-key canary to the open watch after reader role removal.
Fresh requests were denied. In the rotation trials the old publisher
could no longer write, the new reader saw the new value, and that
value did not appear in the retired watch log. The positive result
covers these checks only. The final receipts set watch_revocation_proven
to false. The earlier pilot lacked that field.

The [initial hashes](dec20/roles-pilot.sha256), [rotation hashes](dec20/roles-rotation.sha256)
and [final hashes](dec20/roles-final.sha256) identify the code changes over
7f9e6884f3. The final xtask tests passed 201 library and two integration
tests. The host suite passed with optional remoteos-sdl absent.

All six [restricted QEMU custody cases](dec20/scoped-trials.jsonl)
passed with ten server-side permission refusals per case. Each trace
shows the original principal losing write permission, one successful
takeover, denial of a duplicate with ownership unchanged, one epoch-3
admission and cold readback, one final release and fresh access denied
after revocation. Every acknowledged record survived. The two-slot
finished case also retained one additional unacknowledged record.

| Slots | Stop | Supervisor kill to guest ms | Custodian kill to receipt ms |
|---|---|---:|---:|
| 2 | before | 33,315 | 32,443 |
| 2 | admitted | 32,878 | 31,638 |
| 2 | finished | 27,725 | 6,501 |
| 3 | before | 33,111 | 32,351 |
| 3 | admitted | 32,429 | 31,422 |
| 3 | finished | 27,855 | 6,651 |

The unscoped two-slot regression responded in 33,432 ms. The finished
cases completed guest I/O before the custodian was killed. Both clocks
include fault probes. Each dedicated owner store had a single workload.
The physical fence and general multi-tenant scheduler remain unqualified.
Local logs are under _build/evidence/scoped-1220.

## Notification generation changes and observer loss

All six [broker trials](dec20/notify-cluster-notifications.jsonl) passed
using the [Linux procedure](notifications.md). Each request order ran
three times. The old reader could drain generation 1 event 5 after
revocation, then saw EOF. Only the replacement received generation 2
event 1. Overflow produced a gap at sequence 3. Killing the broker
after the next commit produced a gap at sequence 4. Each run verified
nine distinct ordered audit entries, closed streams on quorum loss and
rejected raw reader access at the store. The [direct watch control](dec20/notify-cluster-roles.jsonl)
still delivered the retired-key canary.

All four [Buildroot QEMU runs](dec20/notify-checkpoint-supervisor.jsonl)
verified the final disk, fenced restart and ownership release. The two
outage runs recorded loss of both the rotation and release notices. The
two live runs verified the same instance at both subscribers. These are
individual host measurements with deliberate faults and concurrent
workloads. They cannot establish a latency bound or causal overhead.

| Slots | Broker | Cut to new subscription ms | Release notice ms | Cold guest response ms | Acknowledged / disk |
|---|---|---:|---:|---:|---:|
| 2 | Live | 127 | 61 | 33,349 | 15 / 15 |
| 3 | Live | 104 | 83 | 35,469 | 21 / 22 |
| 2 | Killed | — | — | 36,369 | 17 / 18 |
| 3 | Killed | — | — | 33,710 | 14 / 15 |

Cut timing starts at the observer queue submission after role rotation.
Release timing includes the independent notification audit readback.
The Linux xtask suite passed 202 library and two integration tests.
The host gate passed with optional remoteos-sdl skipped. No kernel or
target code changed. The existing raw store watch remains unsuitable
for downstream notification delivery.

### Two local notification brokers · December 20

Three [replacement runs and a single-broker regression](dec20/broker-failover.jsonl)
passed on the [same source delta](dec20/broker-failover.sha256) in private
Linux checkouts based on 58cfa1fbcb. See the [procedure and limits](notifications.md#replacing-a-broker-on-one-linux-host).
Each run lost the rotation response at revision 5, withheld standby
service during a failed quorum read and required process death. Each
denied all eight negative controls, reported the missing 2-1 event and
delivered 2-2. The 18.929–19.512 s range covers the entire disposable
lab including key generation and faults. It measures no guest pause.
A pilot under the original suite name is excluded. During extraction
of the dedicated target a missing Rust error propagation operator
blocked compilation. Fixed before all four runs. Private logs under
`_build/evidence/notifications-1220/failover/` include these failures.
Physical fencing and controller recovery remain open.

Host regression passed with the optional remoteos-sdl binary unavailable.
The xtask suite passed 202 library and two integration tests.

### Open file description lock regression · December 20

One concurrent host run failed to acquire a separate lock immediately
after closing its first descriptor. The transient holder was not traced.
[Linux open file description locks](https://man7.org/linux/man-pages/man2/fcntl_locking.2.html)
survive duplication and fork until the final reference closes. The
[regression](../../xtask/src/qualification/quorum/supervisor/linux.rs)
now deliberately keeps a duplicate alive, checks exclusion both before
and after closing the original, allows at most one second for acquisition
after dropping the duplicate, then checks exclusion with a third open.
The operational fence still rejects a busy disk immediately. Five
consecutive xtask runs passed (202 library and two integration tests per
run). See local `_build/evidence/arm-cpu/spin-host{2,3}.log` for failure
and reruns.

### ARM budget and removable-media trials · December 20

Run `make qualification-arm` or `make qualification-pair` with the
[firmware prerequisites](arm-checkpoint.md#loading-the-diagnostic-from-a-disk).
The [receipts](dec20/arm-media.jsonl) use the [final source delta and
local Cargo.lock](dec20/arm-media-source.sha256) over 58cfa1fbcb in
private Linux checkouts. QMP quit is included in each elapsed_ms. Raw
logs, serial and configurations are under `_build/evidence/arm-cpu/`.
The two CPUs are emulated in separate runs on one host.

The diagnostic uses a Cortex-A57 on virt with one core, 2 GiB and
Microkit 2.3.1 debug. Each positive boot observed two directed VM
faults, three increasing samples from the busy child, 128 completed
worker calls, two denials and one truncated ring write. The full-budget
control still emitted heartbeats while denying the worker a turn.
Neither that control nor the two mapping overgrants go on the card.

The firmware read 2,796,948 bytes for the virt image. The bit flip
kept the length but failed SHA-256. Appending 512 bytes resulted in
a bounded read of 2,796,949 bytes and length refusal. The missing file
failed fatload. All three returned to the prompt before loader entry.
Capture pi5-capture-kYw5vE rejected the real successful virt transcript
because the Pi jump address was absent. Reading back the separate Pi
FAT files confirmed the exact compiled boot command in u-boot.bin,
the digest of the recovered agentos.img and a read limit one byte
larger than that file. This verifies packaging only. No SD card, real
firmware, physical console, deployment or cluster enrollment was tested.

Earlier failures are preserved by run ID. CV1HvG and IOm9Te lacked
relocated Bison data. yS10Ck and ChhogG linked an incomplete private
static crypto stack. System development libraries and explicit Bison
and M4 paths resolved the builds. GQpU1E, cbOsR9 and sQtpfk caught an
incorrect uniqueness check for CurrentEL, which is reported twice.
Later b3VwH4, lz2Gkd, KHScKU, tKrGnH, WR4G3n and WAD7uW caught a
prompt match inside the hash comparison. The parser now checks both
EL2 reports between the two jumps and anchors the prompt at line start.

The three firmware runs completed in 265–278 ms each including quit.
Direct diagnostic loads took 165–184 ms. Full-budget controls observed
82–132 ticks across 2002–2003 ms without worker entry. The [PC99
checks](dec20/arm-media-pc99.jsonl) include optical, USB, headless, GPT,
EPYC-Rome-v2 port and display-only boots and rejection of a modified
nameserver in both sets. The first display-only observations were 1881
and 1840 ms. These wall times describe QEMU on this build host only.

The [same three hashes](dec20/arm-media.sha256) were verified for both
umasks 077 and 022 in different checkouts. The local handoff at that revision was
`_build/evidence/pair-nxP9of/diagnostics/`. See below for
the updated diagnostic revision. Older sets including pair-VdOWZE predate
the U-Boot digest check. The new images provide no installer, persistent
store, local cluster service, or AMD guest support. Physical follow-up
remains open. The soak started before these
changes. Its results cannot qualify this revision.

`make gate` exited successfully on the [earlier probe tree](dec20/spinner-source.sha256).
Its [board pass lines](dec20/spinner-gate.log) cover 25 AArch64, ten
generic x86-64 and ten RISC-V checks. Local paths were elided. See
`spin-gate.log` for the full output. The gate does not build Pi media.
The later firmware recipe, ARM harness and test-only lock regression
were covered separately on the final tree by the three media runs,
`make test-host` and `cargo test -p xtask` (202 library and two
integration passes). Optional remoteos-sdl testing was unavailable.

### Stopped guest transfer · December 20

See the [RAM transfer comparison](standby.md#december-20-timing-comparison)
and [loss inside export](standby.md#interrupting-the-copy). The local
pipeline reduced observed dispatch times. Repeated application and
write-visibility targets remain open. No live transfer, shared writable
disk or cross-host fence was tested. Private artifacts are under
`_build/evidence/ram-pipeline/`. Each manifest of checkout changes
includes the ignored Cargo.lock used for those runs. The final Linux
host tools passed `make test-host policy-check test-guest-ring-cut-host`
and `cargo test -p xtask` (203 library and two integration passes).
The optional remoteos-sdl binary was absent. No seL4 image source was
changed by this increment. The ongoing soak predates the host changes.

### Private relay timing · December 20

The [comparison and interpretation](standby.md#relay-comparison-on-december-20)
and [machine receipts](dec20/http-relay.jsonl) cover local AArch64
Buildroot transfers under QEMU. The four ordinary and spare runs on the
[reply-checking revision](dec20/relay-observed.sha256) verified both
HTTP digests and all 72 acknowledged writes. Three receipts took under
five seconds. The fourth took 7419 ms. Its extra inbound data made
automatic attribution ambiguous. No service guarantee follows.

`make test-host policy-check test-guest-ring-cut-host` passed with the
optional remoteos-sdl binary absent. `cargo test -p xtask` passed 207
library and two integration tests. The four new relay tests cover split
and coalesced frames, malformed or unrelated traffic, byte preservation
under saturation, guest clock ordering and incomplete timing evidence.
No kernel, target PD or physical driver changed. The older mixed soak
does not exercise these new host observations.

The separate two-slot retry rebooted its replacement after staged
receiver loss. It took 9873 ms to dispatch and 11695 ms to receive
the digest. All 18 acknowledged records survived. Across 19 distinct
instances including controls, pilots and the final five transfers,
all 328 acknowledged records were present and source and receiver RAM
hashes matched. No trial reported an original HTTP request retry.
Repeated TCP SYNs on the callback were observed separately.

## Receiver regression and diagnostic media

On December 20, `make qualification-pair` produced identical [SHA-256
digests](dec20/pair-7xguVB.sha256) in [one checkout with umask 077](dec20/pair-7xguVB.json)
and [another with 022](dec20/pair-QImj4s.json). Both builds used
[these source inputs](dec20/receiver-rx.sha256). The first attempt
(pair-eo0Na5) stopped in ARM preparation because the relocated cross
binutils could not load libbfd. The reruns used a private library path
for the matching arm64 binutils libraries. The [runbook](runbook.md)
describes the normal toolchain.

Use `_build/evidence/pair-7xguVB/diagnostics/` for this revision. All
three files matched the manifest after copying. The Pi raw image also
matched the earlier Pi build. The x86 images changed. Keep each bundle
together and avoid the deliberately damaged media in the test directory.

* [Q35 observations](dec20/receiver-media.jsonl) cover optical, USB,
  headless and GPT boot plus EPYC-Rome-v2 without UART. Both display-only
  USB trials produced the root marker with debugcon disabled. Modified
  nameserver trials produced no success marker and recorded rejection.
* ARM virt exercised the native loader, diagnostic and U-Boot FAT paths.
  Missing, changed and extended inputs were rejected. The Pi 5B image
  has FAT readback evidence only. Neither image installs a cluster node.
  No HP or Pi disk was written.
* [Intel VMX load](pci.md#driver-notification-regression-on-december-20)
  covers NixOS and Rocky PCI on the Intel test system. It gives no AMD
  SVM, Windows, or cross-ISA migration result.
* [Receiver observations](standby.md#receiver-network-irq-timing) cover
  the disposable ARM lab. The physical fencing and recovery requirements
  remain open. The long soak began on earlier source.

The [full gate](dec20/receiver-gate.log) exited 0 with 25 AArch64,
ten generic x86 and ten RISC-V board checks. The last [two-guest
receipt](dec20/vnet-two-guest-DDykDl.json) reached generation 16
and recreated handle 2 as 3. Its dirty flag records the overlay on a
fresh 58cfa1fbcb checkout. Match it to receiver-rx.sha256. The first
host builds had a missing GIC address definition, then an unresolved
vgic_irq_is_inflight. The host fixtures now supply the interface. Real
ARM runs exercise the target VGIC. Full logs including both failures
are under `_build/evidence/receiver-rx/` (spin-rxgate.log,
spin-rxgate2.log and spin-rxclean.log).

The [later host-only change](dec20/receiver-ordered.sha256) orders
standby observations before QMP stop. The board code is identical.
The host suite, policy check, 211 xtask unit and two integration tests
passed on the updated harness. The optional external remoteos-sdl
check was skipped. The full gate ran before that host adjustment.
See [standby](standby.md#stop-ordering-and-failure-controls) for reruns.

The Linux build used QEMU 10.2.1, etcdctl 3.5.16, Rust and Cargo 1.98.0,
Clang 23.0.0git f6e4e71fcdbf and SDK 2.3.1-agentos-e60776ac-cr2.
The build checkouts initialized seL4 e60776acc3 and Microkit ec86afdcd6.
Set SEL4_SDK to that extracted SDK. Use the
[receiver commands](standby.md#reproducing-the-receiver-trials) in
a private checkout with those submodules initialized. The source
manifests include Cargo.lock. Use the [lab copy](dec20/receiver-cargo.lock) in a fresh checkout before comparing
hashes. No new kernel proof or physical device assurance follows.

## Offline boot disk installation

The [runbook](runbook.md#install-the-two-boot-environments-offline)
uses new regular files. The control extended a copy of the 66 MiB
PC99 disk to 128 MiB. `sgdisk -v` reported a secondary header at the
wrong location. The installer builds a new GPT and copies only the
verified ESP. It checks verifier output and the last usable LBA. Pi
retains its bootable MBR and partition. Both FAT readbacks matched the
pinned sources and passed fsck.fat. The host and local input pins
remain trusted. No secure boot, independent remote attestation or
physical provisioning is implied.

[Trial records](dec20/provision.jsonl) include the following cases.

|Run|Observed result|
|---|---|
|X1Mz5d|Initial size and FAT proof before the firmware reader was added.|
|HnJTSQ and DANVvn|The U-Boot hash command printed usage and both probes rejected the result. The pinned build requires a destination argument in cmd/hash.c when HASH_VERIFY is enabled.|
|kycohA|Providing an environment destination produced both a hash line and a readback. The final parser checks both.|
|cFJ2Qy and yT2zB2|64 MiB and 135000001-byte PC99 requests rejected.|
|i7RVLs and HRHgVr|Symlink and altered Pi raw image with rewritten local manifest rejected. No pair published.|
|W5VHU6|8,000,000,000 and 16,000,000,000 bytes. Both compressed files round-tripped through streaming decompression and matched their full raw hashes.|
|9cpoZb|134218240 and 268435456 bytes from independent pair-QImj4s. The first is one sector beyond 128 MiB.|
|CYa8WK|512 MiB and 1 GiB on the final formatted source.|

The successful firmware trials booted x86 on Q35 using OVMF and both
an installed disk and a USB disk on EPYC-Rome-v2 without UART or
debugcon. Both scanouts showed the root marker. ARM virt booted its own
U-Boot 2024.07. Its automatic command refused the Pi image length.
Serial commands then loaded the actual 2,813,332-byte Pi payload from
the installed read-only disk and returned its SHA-256 over addresses
0x70000000 through 0x702aed93. The expected digest was never sent to
the firmware. No jump was made to the Pi payload. This exercises the
FAT read path under virtio, leaving Pi EEPROM, SD, firmware and seL4
entry on BCM2712 untested.

On f5d63303c6 the [earlier overlay](dec20/provision-preformat.sha256)
and [final overlay](dec20/provision.sha256) differ by Rust module order.
The first host policy check required that formatting fix. The rerun
passed policy, make test-host and 215 xtask unit plus two integration
tests. Optional remoteos-sdl was absent. This increment changed host
tools only. The earlier OS gate still applies to the same target code.
Local logs including unsuccessful pilots are in
`_build/evidence/provision-runs/`. Earlier pilots precede the manifests.

A [fresh paired build](dec20/pair-D5wLde.json) on the final host code
reproduced all three original diagnostic hashes. Trial bnO7gT installed
these new inputs at the same capacities as 9cpoZb, booted both x86 paths
and verified the Pi digest. NDU3qR truncated the reader firmware to
1 MiB. The installer rejected it and published no disk pair.
The W5VHU6 archive was also unpacked to fresh sparse files. Both raw
hashes, sgdisk verification and sfdisk verification passed. Physical
readback remains unverified.

## Voter transport regression

The [transport ledger](dec20/voter-transport.jsonl) records the actual
listener public-key fingerprints, role and IP refusals and scenario
results. See [authority and rotation](roles.md#voter-transport-separation)
for details. The [source overlay](dec20/voter-transport.sha256) applies
to f8291612f6. The first lab checkout used f5d63303c6 plus the identical
[installer sources](dec20/provision.sha256). Independent checkout trials
started at f8291612f6. Tool versions were etcd and etcdctl 3.5.16,
OpenSSL 3.5.5, QEMU 10.2.1 and Rust 1.98.0 on Linux. The code changes
affect host experiments. There are no new target image or proof claims.

Use the [lab dependencies](runbook.md) and run these sequentially.
The commands spawn temporary stores on loopback and require no existing
etcd deployment. Allow time for a fresh Buildroot download.

```sh
export TMPDIR=/var/tmp
cargo test -p xtask
make test-host policy-check
make qualification-cluster-roles
make qualification-cluster-notifications
make qualification-notification-failover
make qualification-cluster-restart
make qualification-cluster
make qualification-checkpoint-controller-restart
make qualification-custody-notifications
```

* Roles uALpAA observed twelve distinct public keys across a full
  stop and replacement of six listener credentials. All three retired
  peer probes were denied. The broker decision and both workload
  boundaries survived. Fresh revoked reads failed, while the existing
  watch retained visibility on its retired prefix.
* Notification l5mqLT and broker replacement LrY5cs passed. The former
  closed the old stream and detected overflow. A queued message was
  still readable after cut. The latter refused promotion before fencing
  and rejected the prior principal and stale session.
* Store restart qqbvyv observed six distinct public keys at twelve
  connections across both generations. The same endpoints retained
  their keys and store identities. The 216796032-byte QEMU stream
  took 1888 ms from stop to running. The restoration probe took
  8253 ms. This is whole-board QEMU transfer and a surviving controller.
* The first cluster pilot gFaK3p exceeded a 120 s outer limit after
  a cold fetch, build and guest startup. No result was returned.
  The test processes were gone. Private keys and sockets left behind
  by termination were removed from the two identified temporary
  directories. Use a larger outer deadline. At this revision automatic cleanup after
  abrupt termination was incomplete. See the Linux guardian results below.
* Host policy, make test-host, 217 xtask unit and two integration
  cases passed. The optional remoteos-sdl binary was unavailable.
  Local receipts are under `_build/evidence/voter-transport/`.
* The 420 s bounded repeat E37DK7 completed in 51.198 s with cached
  assets. The 216730512-byte QEMU transfer took 1917 ms from stop to
  running. Verify cleanup
  after an external timeout.
* Independent checkpoint eQdZWr denied the wrong cut and duplicate
  claim. The replacement obtained a permit at revision 8. Guest records
  increased from four to 15, dispatch took 3228 ms and the shell
  responded at 7395 ms. No callback measurement was taken here.
* Custodian loss egTrb1 retained 17 records after 16 acknowledgements.
  The recovery principal restored fresh service at epoch 3 in 38245 ms.
  The old notification stream closed, both expected events were
  observed and the final writer count was zero. One additional write
  reached disk before acknowledgement. All seven runs used one host.

### Linux guardian results, December 20

Reproduce with the [cleanup runbook](runbook.md#linux-lab-cleanup).
These are local host experiments on the 2795584fea implementation
plus the [guardian changes](dec20/guardian.sha256). The scratch trees
started at f829161 or f5d6330. The changed implementation files were
checked against the provision, voter transport and guardian manifests
in order, with later files taking precedence. QEMU 10.2.1 TCG,
AArch64 virt and Buildroot ran on one Linux host with local etcd.
[Selected receipts](dec20/guardian.jsonl) retain failed inner results.
Local diagnostics are in `_build/evidence/guardian/`.

Pilot O5tUB9 passed in 58.265 s with individual launcher death.
The final exercise o4umw5 took 51.933 s. Each interrupted scenario
failed closed. A separate sleep process and sibling file survived.

|Injection|Observed before cut|Time to observe cleanup|
|---|---|---|
|KtpSqP launcher killed|Controller certificate issued, no voter started|40 ms|
|zYmEou worker killed via pidfd|Three voters|40 ms|
|VNMLem launcher group killed|Leader reaped, two voters, switch, guest and successful console probe|60 ms|

VNMLem preserved 14526 bytes of source serial. Each case recorded
zero remaining children and removal of scratch. A separate unit test
rejected a replaced directory and symlink and preserved the unrelated
link target. Invalid notification mode j6nTfh returned Make status 2
and retained the configuration error after cleanup. Roles WKF31c and
notifications l3BByp passed. Store restart RMyT7A transferred
216742833 bytes in a QEMU handoff with a 1902 ms stop-to-running gap.
The normal transfer s937Zl took 1947 ms from stop to running for
216751023 bytes. These intervals exclude subsequent guest probes.
Custody notification recovery Je45HB recorded 34282 ms from custodian
loss to receipt. All five successful guarded controls exited without
adopted children. Host policy, make test-host, 218 xtask unit tests
and two integration tests passed. The optional remoteos-sdl binary
was unavailable. No hardware or remote fencing claim follows.
Whole-host or independent guardian loss remains open.

### Receiver period and IPC experiments

See the [procedure and timing table](standby.md#receiver-scheduling-and-native-ipc),
[implementation hashes](dec20/receiver-period.sha256), [Cargo lock](dec20/receiver-cargo.lock)
and [selected receipts](dec20/receiver-period.jsonl). These are Linux-host
QEMU 10.2.1 TCG experiments with the 2.3.1-agentos-e60776ac-cr2 SDK,
three loopback mTLS etcd members and Buildroot AArch64. The receipt field
`passed` describes scenario correctness. Evaluate the separate callback
verdict where a digest was requested. All 30 guarded results, including
the five failures, recorded zero children left and scratch removed.

* BZSR9i and quTwjC used early UART reporting. XUY0mH, Oai9ay
  and 8GnZRE correctly failed the binding check. After serial_pd
  took the UART, root's direct debug path could no longer report
  the remaining SCs. Reporting through the serial driver before
  VMM startup fixed this without reacquiring a device capability.
* OVaHF2, F7FPZO, EGPvqy, C9zcfL and j8LH2m checked block,
  network, serial, seven services and log drain respectively.
  Callbacks took 3422–4584 ms, with shell probes at 6618–7794 ms.
  These diagnostic variants predate the IPC-only server. Later
  unloaded controls 8UM14e, wXUgfm and PRRuKL measured 3683.900,
  4075.473 and 3572.706 ms at default, seven and eight services.
* zUXhJG and eTdQyb exposed the test Rust server attaching client 2
  on a disconnected receiver. The driver signalled after that open,
  before VMM client 0 attached. Both failed the required post-attach
  wake check before stopping the source. The IPC-only variant omits
  the native network path and relay. L8qgdl and Kw6h2r passed with
  four rejection checks per batch round. The latter missed the
  callback target at 7113.486 ms. Subsequent pressure cases added a
  fifth, valid network call requiring an explicit refusal.
* P4mpjI and VP7IYb used default and eight-service scheduling with
  native load. Each met the callback target. The seven-service
  candidate missed it once in the six concurrent measurements.
  Timing remains unqualified. No default reservation was changed.
* MNA5wP retained a running source and ten records after abort.
  rL8yFa interrupted RAM transfer after 33554432 bytes, rejected
  false commit and held reserved-1 with zero running writers.
  8O4eZD retained target-2 after commit with zero writers and no
  activation. W9dInG restored service in 26370 ms after active
  writer loss with 13 records after 13 acknowledgements. This used
  epoch 3 and a fresh network connection. No physical fence was
  exercised.

### Receiver period media

The [022 build](dec20/pair-109xgP.json) and [077 build](dec20/pair-9YVB1V.json)
in separate Linux checkouts produced [identical files](dec20/pair-109xgP.sha256)
and matching virt U-Boot binaries. Both started with failed attempts
UF1YEk and 7s19sy. Relocated ARM binutils could not load libbfd and
libopcodes. Both retries used an LD_LIBRARY_PATH directory containing
only ARM binutils shared libraries and reused their local build caches.
The Q35 tests rejected a changed nameserver. ARM virt exercised loader,
Microkit and U-Boot FAT paths with negative controls. The Pi image
still has FAT readback only. No Pi payload ran on a physical board.

The PC99 bytes changed and the Pi disk hash stayed the same.
The [old pin](dec20/provision-d9yKUA.json) rejected the new pair.
After comparing both builds the installer was pinned to 109xgP.
[TMrdzU](dec20/provision-TMrdzU.json) checked that the refreshed installer rejected the previous pair without publishing any disks.
The old 7xguVB pin remains in history. Use the [updated procedure](runbook.md#install-the-two-boot-environments-offline)
with `_build/evidence/pair-109xgP/diagnostics/` and keep
`arm/virtboot.bin` in its sibling directory. Only positive media and
selected logs were copied into the shared workspace.

* [YjS9Um](dec20/provision-YjS9Um.json) used pair 9YVB1V at
  134218240 and 268435456 bytes. [Y1kXvC](dec20/provision-Y1kXvC.json)
  used pair 109xgP at 8000000000 and 16000000000 bytes. Both exercised
  installed PC99 boot and read back the Pi file using virt U-Boot.
* The latter's [compressed files](dec20/provision-Y1kXvC-compressed.sha256)
  in `_build/evidence/provision-Y1kXvC/compressed/` were decoded to new
  sparse files. Both [raw hashes](dec20/provision-Y1kXvC.sha256) and
  exact byte lengths matched. sgdisk and sfdisk reported clean GPT
  and MBR respectively. Capacities are examples. No physical device
  was targeted and no cluster bootstrap is included.

### Host regression and console evidence

All local paths in this section refer to `_build/evidence/receiver-period/`.
The [source manifest](dec20/receiver-period.sha256) lists the implementation
delta from ab7f6fa457 including the new installer input. Separate builds
of the receiver code and the host changes overlapped.

* The pilot OS gate hTM1f9 stopped after 44 passes. Guest 2 acquired
  its address and renewed, reporting grants=1,2, but the console returned
  only `VNET_RENEW_1_26_O` before the prompt. See gate.log. The prior
  renewal check passed in two other trees, including the [target gate](dec20/period-gate.log)
  with 25 AArch64, ten RISC-V and ten generic x86 results. These were
  before the host renewal and installer updates. The initial pilot used
  a fresh Cargo resolution. The later builds used the recorded lock.
* The renewal test now waits for udhcpc to exit after SIGKILL and
  checks BusyBox ash status 137 before printing the count and marker.
  The guest address, increasing grants, service-hit counter and full
  marker remain mandatory. [Run 0K3PXm](dec20/vnet-two-guest-0K3PXm.json)
  and [run 4ZOsxE](dec20/vnet-two-guest-4ZOsxE.json) passed
  `make test-vnet-two-guest QEMU_TEST_TIMEOUT=360`. Each transcript
  contained four grants=1,2 lines. The original suffix loss is unresolved.
* [Probe results](dec20/period-probes.log) include three guest GIC failure
  boots, the regular native Rust client, all ten native network isolation
  boots and exact recovery of 262144 bytes under console backpressure.
  Run `make test-guest-gic-failure test-native-rust test-native-network-isolation test-console-backpressure`.
  The fault probes use the ordinary network-capable server. They do not
  test MMIO access from the IPC-only server.
* The receiver series pilot zVdaBs lost its executable path after one
  transfer when Cargo replaced xtask. The Linux series now copies its
  running image via /proc/self/exe into a private directory for nested
  invocations. In the repeat, touching the scratch copy of the source
  and running cargo build replaced the original inode during trial 0.
  The private executable kept its inode and hash. See relink.log.
* The refreshed installer tree passed `cargo test -p xtask` (221 unit and
  two integration tests) and `make test-host policy-check`. The optional
  remoteos-sdl binary was absent. No physical test ran.

The [sequential series bz4ME4](dec20/receiver-series-bz4ME4.json)
completed in 693.054 seconds. All three ordinary and three spare
callbacks met the strict deadline at 3536290–4452583 µs. The six runs
had at least 6896 complete native IPC rounds, 27584 malformed-call
denials and 6896 network refusals. All preserved the exported RAM
digest on readback, kept every acknowledged record, released the
workload and cleaned up. One maximum disk gap reached 5146134726 ns
and shell probes took 6223–7159 ms. The six transfers ran sequentially
while other host work continued. This result does not cancel the
concurrent miss in 55GHuH or qualify the scheduling change for release.

The [combined gate](dec20/period-combined.log) subsequently exited
zero with 25 AArch64, ten x86 and ten RISC-V checks including the
[updated dual-guest test](dec20/vnet-two-guest-D7QtvU.json).
`make gate QEMU_TEST_TIMEOUT=360` used the receiver target code,
series and updated renewal probe on ab7f6fa457. The installer pin was
refreshed separately after the gate started. Both media trees matched
the full source manifest after that change. The gate does not exercise
the diagnostic scheduling profiles, Pi hardware or physical isolation.

### Returned boot media

Linux x86-64 7.0.0-48, Rust 1.98.0 and zstd 1.5.7. The local test
clone used 2ff621c799 with [these changes](dec20/readback-source.sha256).
`cargo test -p xtask` passed 222 unit and two integration tests.
`make test-host policy-check` passed. This is a host tooling change.
The full board gate was not repeated for this change.

[Provisioning](dec20/provision-u7p3if.json) from pair-109xgP took
49.707 s including the PC99 UEFI and emulated AMD USB checks, ARM virt
firmware FAT read without Pi execution, compression and whole-disk
decode checks. Both checksum lists passed against the local files.
Only archives, checksum lists and selected logs were copied to the shared
workspace. [Rechecking](runbook.md#check-transported-media-and-returned-captures)
the shared copies took 7.436 s for 8 GB PC99 and 14.574 s for 16 GB Pi.
These are emulated capacities. Physical writes and boots remain open.

The [controls](dec20/readback.jsonl) include two successful raw captures
from provision-YjS9Um. On separate copies overwrite one byte with 0x51
at PC99 length minus 512 (backup header), 1048576 (FAT), or Pi offset
446 (boot indicator). For these three parser probes deliberately supply
the altered digest to reach structural checks. Each failed as expected.
Keep the original trusted digest for a write at PC99 length minus 65536,
a mismatched board, a symlink, a Zstandard archive truncated one byte
and a second frame containing one extra byte. All five failed. The
original raw pair passed checksum verification afterward. A private PATH
with zstd pointing to /usr/bin/false caused [compression failure](dec20/provision-x1zjUl.json)
and left no published boot-disks directory.

### Receiver host counters and import integrity

[Observer measurements](standby.md#cpu-affinity-trials-on-december-20)
and [import tests](receiver.md#december-20-import-tests) used the same
Linux host, local QEMU machines and four-board SDK as the earlier
receiver runs. No physical machine joined the experiment. The results
do not qualify live migration, distributed fencing or a service SLA.

The host observer change (6cdbc2d481) passed 224 xtask unit tests and
two integration tests, plus `make test-host policy-check`. Its raw
samples reproduce all 20 reported interval counter differences and
sampling margins. The separate buffer change passed 225 unit tests
and two integration tests, plus `make test-host policy-check`. Both
final activation receipts match the ten corresponding interval
calculations from their raw samples.

The archived receipts exclude actual RAM and disk contents. After
positive and negative load trials, all five original files matched
the manifest and the manifest matched the export event. The disposable
checkpoint was removed. Repeat the private export to reproduce the
load. The ordinary and spare activations verified 14 and 13 acknowledged
records respectively. A corrupt staged cut still requires recovery
from a separately verified copy.
Queue saturation and attribution inside the board
remain open.

### Replica and board regression coverage

[Selected regression output](dec20/receiver-regression.log) and
[full log hashes](dec20/receiver-regression.sha256) identify three
successive test builds. Full logs are local to the shared checkout in
`_build/evidence/receiver-cpu-1220/`. Run each command from the repository
root using the Linux SDK and guest setup in the runbook.

|Source tested|Command|Observation|
|---|---|---|
|6cdbc2d481 code| `make gate QEMU_TEST_TIMEOUT=360` |25 AArch64, ten generic x86 and ten RISC-V board passes. Dual-guest steps reached 71 after the second creation attempt for handle 3.|
|e72051cd63 code| `make test-native-rust test-native-network-isolation QEMU_TEST_TIMEOUT=360` |Native heap, IPC and all ten network fault probes passed with a separate host Cargo directory.|
|[Replica source](dec20/replica-source.sha256)| `cargo test -p xtask` and `make test-host policy-check` |225 unit and two integration tests passed. Host targets returned zero. The optional remoteos-sdl binary was absent.|

The board gate covered the target build path change. Later edits were
confined to host migration experiments and documentation. The board gate
does not exercise checkpoint restore. Use the [receiver scenarios](receiver.md)
for those results. The earlier 24-hour soak runs a different revision.

### Staged volume integrity

[Six receipts](dec20/staged-volume.jsonl) and [source hashes](dec20/staged-volume.sha256)
cover the [disk trials](receiver.md#disk-fault-trials). The first two
launches preceded the final host test additions. Their executable source
matched. The runs overlapped on the shared Linux host using QEMU 10.2.1
TCG, the one-vCPU ARM64 Buildroot profile, three local mTLS voters,
private 64 MiB disks and the seven-service native IPC profile. CPU
sampling was enabled for the successful activations. [Full log hashes](dec20/staged-volume-logs.sha256)
refer to `_build/evidence/standby-storage-1220/` in the shared checkout.

|Run|Injected condition|Observed result|
|---|---|---|
|JhaWO4|Primary disk final byte changed|Spare dispatched in 3038 ms. Callback 4158.988 ms, write gap upper bound 4804 ms, shell 6828 ms. 13 acknowledged records and at least 1200 IPC rounds.|
|isiXwz|Committed disk changed before dispatch|Rejected while paused, NIC disconnected. Four frozen records, zero running writers, stale rollback denied, target-2 still owns the cut.|
|nFNrdd|Primary and fallback damaged|Primary digest rejection followed by staged disk mismatch. No spare selection, commit or dispatch.|
|0LNZTc|Identical bytes under a different inode|Identity failure before commit. No dispatch.|
|tDFmfz|Ordinary spare control|Callback 4263.335 ms, 14 acknowledged records, 976 IPC rounds minimum.|
|FKOVtn|RAM corruption control|Callback 5023.266 ms, 15 acknowledged records, 1200 IPC rounds minimum. Missed the five-second goal.|

Each successful activation used the admitted spare PID, verified
the same cut through commit, confirmed disk integrity before switch
attachment, matched RAM, CPU, interrupt and device digests, retained
the TCP exchange and released slot 3. All guardians reported zero
remaining children and removed scratch. This does not prove a latency
bound or independent host recovery.

The two external fault trials used a trusted test operator in the
same UID. In the spare disk test nFNrdd, immediately after the first
`standby-populated` event, the operator changed byte 67108863 of the
private target.raw from zero to one. In the ordinary warm writes
trial 0LNZTc, the operator copied standby.raw after population, used
cmp to confirm equality, and renamed the copy over the original.
The two 67108864-byte files had different inodes (36314487 and
36315354). Require the specific refusal for each case. A missed race
or unrelated process failure is inconclusive. Never target a device.

`cargo test -p xtask` passed 226 unit and two integration tests.
`make test-host policy-check` returned zero with the optional
remoteos-sdl binary absent. Only host qualification code changed.
The board gate was not rerun for this increment. Cold recovery from
the committed but unused volume remains open.

### Recovery from an unused committed disk

On Linux 7.0.0-48-generic x86-64 with QEMU 10.2.1, etcd 3.5.16,
Rust 1.98.0 and the four-board SDK, run the
[receiver commands](receiver.md#cold-restart-before-first-dispatch)
with 313b2af8cc and the [changed inputs](dec20/frozen.sha256).
The [receipts](dec20/frozen.jsonl) cover disposable local ARM virt
seL4 boards with Buildroot. Additional serial, console, event and
transaction files are under `_build/evidence/frozen-1220` locally.

* ow3pjb recovered four records. Disk fault to successful cold guest
  write and ping took 31.252 s including the failed quorum read.
  The new epoch was 3. Incorrect cut, replay and stale rollback failed.
* nFOsxP retained target-2 and zero writers. The decision process
  recorded a claim at revision 8 after commit at revision 7 and died
  before returning a permit. The frozen admission transaction failed.
* Ypygta is an expected nonzero result. After standby-populated,
  change byte 67108863 from zero to one in the one private regular
  64 MiB target.raw under the test scratch directory. Require
  `frozen disk changed after commit` before recovery-stage, no
  dispatch and no cold launch. This second fault is independent
  of the injected attached volume failure. Do not use a device.
* 1iX271 retained the original rejection-only behavior.
* txLG9p recovered the later volume with 13 records in 25.375 s
  after active writer loss. Its durable digest differed from the cut.

All five guardians reported zero children remaining. The host gate
`make test-host policy-check` passed with optional remoteos-sdl absent.
`cargo test -p xtask` passed 226 unit and two integration tests. These
changes affect host qualification. The board gate was not repeated.
No physical ownership, network continuity or remote restart claim follows.

### Bounded private disk pre-copy

[Commands and scope](receiver.md#bounded-disk-pre-copy) and
[selected receipts](dec20/delta.jsonl) on Linux 7.0.0-48-generic,
Rust 1.98.0, QEMU 10.2.1, etcd 3.5.16, four-board SDK release,
ARM virt Buildroot. Base 2e0c155fa5 plus [input hashes](dec20/delta.sha256).
OKtce4, 7moQhO and Pv58Xa preceded the additional sector unit test.
Selected serial and console logs are in `_build/evidence/delta-1220`.

|Run|Standby bytes written at seed / refresh / final|Dispatch s|Digest callback s|Write gap upper bound s|Console awake s|Records at cut / final|
|---|---|---:|---:|---:|---:|---|
|OKtce4|512 / 1536 / 1024|2.825|3.958697|4.097|6.646|5 / 15|
|uUr30N with CPU observer|512 / 2048 / 512|2.848|5.121845|4.618|8.061|5 / 16|
|Pv58Xa full copy|0 / 0 / 67108864|2.609|3.641646|3.858|6.352|4 / 14|

All three retained the TCP exchange and acknowledged write sequence,
observed at least 1104 complete native IPC rounds and released ownership.
OKtce4 took 106 and 113 ms for the two online passes and 46 ms for final
comparison, patch and sync. The extra checks and full scans cost time.
These overlapping trials show no latency win. The CPU-observed callback
missed 5 s and all three console times exceeded 5 s. Functional success
does not satisfy the full timing target.

7moQhO exhausted the one-sector refresh budget. The source progressed
from four to five records before cancellation and finished with ten.
uuMgvk is an intentional nonzero result. After disk-refresh, change the
last byte of the private regular 64 MiB standby.raw from zero to one.
Require a standby disk digest mismatch at staged ownership, no commit
and no dispatch. The original source had already exited. All five
guardians reported zero remaining children.

The host gate passed with the optional remoteos-sdl binary absent.
Rust passed 227 unit and two integration tests. Board code was unchanged
and the board gate was not repeated. Replicated storage and throughput
limits remain open.

### Block receiver and durable seal

[Procedure and protocol](receiver.md#private-block-receiver-process)
on Linux x86-64 7.0.0-48-generic, Rust 1.98.0, QEMU 10.2.1, etcd
3.5.16, four-board SDK release with the ARM virt Buildroot profile.
Base 89dbdf99c1 plus [input hashes](dec20/replica.sha256). The first
four runs preceded the two additional Rust unit tests. The production
code in those local builds matched. [Selected events](dec20/replica.jsonl)
are accompanied by private serial, console, receiver and event logs in
`_build/evidence/replica-1220`.

|Run|Final update through readback ms|Dispatch s|Digest callback s|Write gap upper bound s|Console awake s|Minimum IPC rounds|
|---|---:|---:|---:|---:|---:|---:|
|t71Gdb ordinary|176.472|2.859|3.713111|3.956|6.410|1280|
|vJo5F4 missing final reply|206.245|2.819|4.036494|3.878|6.740|976|

Both sent one sector at seed, four during the running refresh and
one at the frozen barrier. Each continued the original TCP exchange
and shell, verified guest memory and advanced from five to fifteen
acknowledged records. Both exceeded 5 s to the console. These samples
do not establish a timing guarantee. The update interval excludes
subsequent origin comparison, guest export completion and activation.

B2YU8G closed the socket halfway through a sector. The receiver
reported incomplete sector and the source finished with nine records.
2cuBOK produced 1536 new bytes against 512 delivered in each of three
rounds lasting 3.130216, 3.127874 and 3.175360 s. It cancelled and
finished with 17 records. Neither trial suspended the source or
published a sealed volume. Both rejected promotion after cancellation.

ScIxce is a deliberate failure. During the lost-reply trial, after
the second replica-update event, flip the last byte from zero to one
in the isolated run's private regular 64 MiB replica/disk. Require
receiver stderr `replica digest mismatch`, child exit 1, failure of the
outer scenario and no staged ownership, commit or dispatch. The test
operator shares the service UID. The corruption was detected after
source suspension. This is a refusal test with no automatic restart.

The full-copy active-writer control o3w9cK recovered 13 records including
all 12 acknowledged writes in 25.866 s. All six runs left zero children.
`cargo test -p xtask` passed 229 unit and two integration tests, including
invalid frames, replay, foreign identity and altered seal or volume.
`make test-host policy-check` passed with optional remoteos-sdl absent.
The board gate was not repeated for these host-only changes. Physical
fencing, host loss and replication across separate storage systems
remain outside this result.

### Direct guest RAM pre-copy

Linux 7.0.0-48-generic x86-64, QEMU 10.2.1, etcd 3.5.16, Rust
1.98.0 and the four-board SDK release, ARM virt Buildroot. Base
1af1c7ab11 and [final inputs](dec20/ram-final.sha256).
[Procedure](receiver.md#direct-ram-pre-copy-on-arm-virt) and
[selected receipts](dec20/ram-direct.jsonl). Additional local serial,
console and event files are in `_build/evidence/ram-direct-1220`.

Development results remain in the ledger. The first three runs
(5h3Lwn, tT8rOe and b0E4nk) preceded the additional tests and allowed
the writer to catch up for up to 12 seconds after the online passes.
[The second version](dec20/ram-online.sha256) checked progression
immediately after the passes in eyugLd and yDHcOd.
[The late fault version](dec20/ram-direct.sha256) added gruVK0.
The final version waits up to 12 seconds for a new sector between
seeding and refresh, reporting the intervening time separately.
The early rejection receipts tT8rOe and yDHcOd describe cancellation
as preceding suspension. Both had a brief layout suspension and
cancelled before the final suspension. The current label reflects this.

5h3Lwn spent 24.078 ms obtaining the map, refreshed 177 pages and
patched 233 pages when frozen. Its first final suspend and check took
1386 ms and encountered an occupied interrupt list register. After
retry, dispatch took 4.413 s from the start of that sequence. The
digest callback took 5.446199 s and write visibility gap reached
6.189 s (upper bound). Both missed 5 s despite a correct transfer.
The CPU-observed run eyugLd used 22.451 ms for the map, refreshed
137 pages and patched 202 while frozen. Its first final cut was clean,
dispatch took 3.021 s, callback 4.067728 s and the write gap upper
bound was 4.510 s. Full-copy b0E4nk had a 3.426269 s callback.
The overlapping runs cannot establish a speedup or a CPU observer effect.

On final inputs, 4knYXz spent 22.817 ms in the layout suspension.
The first running copy wrote 512 MiB in 747.600 ms. It waited another
402.311 ms for a new sector, refreshed 249 pages and reconciled 246
pages (1,007,616 bytes) at the frozen cut in 1.102681 s. All three
passes scanned the entire guest. The final cut had no occupied list
registers. Dispatch took 2.899 s, the digest callback 4.127225 s and
console response 6.840 s. The measured write gap was 5.0899 to
5.1002 s. Thus even this successful handoff **missed the 5 s write
target**. The shell, memory digest and existing TCP transfer survived,
six source records grew to sixteen acknowledged records without an
observed HTTP retry and native IPC advanced by at least 1264 rounds.

PQcNng detected the corrupted seed, cancelled before final suspension
and finished with 12 source records. PK945A detected the post-fence
fault before import and kept staged-1 ownership with zero writers.
Neither activated the receiver. These results apply to private
same-host emulation only. Full hardware FP/SIMD state remains open.

The final full-copy control kqCTK9 reported a 3.591524 s callback,
write gap below 3.844 s and 14 records. FfFRrk killed the source
after the first 32 MiB dump and rejected publication. All eleven runs
reported zero remaining children and scratch removal. The source,
direct receiver memory and independently exported receiver RAM hashes
matched in 4knYXz. Rust passed 231 unit and two integration tests.
`make test-host policy-check` passed with optional remoteos-sdl absent.
Only the host qualification harness changed. The board gate was not
repeated.

### ARM live FP negative baseline

[Run records](dec20/fp-baseline.jsonl) and [source hashes](dec20/fp-baseline.sha256)
for the [live register experiment](receiver.md#live-fp-state).
Whole-board m0e2LC matched, DwP6S0 detected deliberate damage.
Both independent v5 transfers pIuG02 and YIgyNo failed. Despite a
working shell and application receipts, the digest in each case was
SHA-256 of 528 zero bytes. Cleanup passed in all four runs.

### ARM FP save and restore experiment

The [negative control](#arm-live-fp-negative-baseline) is reproducible
at dcfe9dbfeb. On [727b5f065a inputs](dec20/fp-source.sha256), use the
[receiver procedure](receiver.md#live-fp-state). This uses one Linux
host, QEMU 10.2.1 TCG virt-10.2, one Cortex-A57 vCPU, 512 MiB Buildroot
RAM and a private 64 MiB raw disk. A separate QEMU process provides
the private network. The three quorum members share this host. The VMM
and controller are experimental and privileged. No change to seL4,
the guest kernel, initrd, release image or physical media.

[Development records](dec20/fp-development.jsonl) retain the failures.
The initial Rust caller failed visibility checks before launch. A
file-reader fault test replaced that call. djjy4Z and oZzBGU failed
before suspension acknowledgement. The temporary board diagnostics
8UsVd4 and OSwu4W found the PC at the routine entry without a completion
marker even with explicit resume. xZ0t0D passed with the virtual timer
disabled for the routine. In 3VKfAZ the new target bank matched and HTTP
replied, then the shell reported wake-failed-read. Its cause remains
unresolved. The next run 9HGTXo passed. rYLSge and VdQJzm collected the
process result before checking the same shell, waiting for the probe
to exit. Both passed, with write gaps of 5.761–5.772 and 4.440–4.452 s.

[Qualification events](dec20/fp-trials.jsonl) preserve image digests,
witness PCs, file corruption rejection, refusal of the instruction
beyond the loop, register hashes, commit ordering and cleanup.
Run the two default trials by setting AOS_RECEIVER_PERIOD=default and
AOS_RECEIVER_IPC=0. Other rows use seven and 1. Dispatch and HTTP time
start with the suspension sequence including rehearsal. The
[write interval](writer.md#host-observation-of-write-progress) includes
normal writer sleep. None is a direct measurement of guest CPU downtime.

|Run|Receiver|Dispatch ms|HTTP ms|Write gap s, rounded out|Records before / after|
|---|---|---:|---:|---:|---:|
|ZXI0CB|seven with native IPC|3205|5410|5.352–5.363|7 / 18|
|RvDm7i|seven with native IPC|3279|4760|5.066–5.077|7 / 18|
|sAYRVq|default|3108|5009|4.873–4.885|7 / 22|
|WEgBgW|default|2996|5261|5.599–5.610|7 / 20|

All four passed independent register and guest integrity checks.
Three missed the five-second write goal. FSxBRT detected a staged Q31
change after the receiver loaded the altered bytes and freshly exported
its registers. No writer survived and ownership stayed staged. ffVaid
and cKgKt7 passed the whole-board positive and deliberate corruption
tests. f5tJL8 passed the original v5 block replication control. The
failure on arbitrary FP state in v5 remains a release blocker.

In the same source series, restrict the whole lab to four available
CPU IDs with `taskset -c 6,8,10,12 make qualification-checkpoint-fp-guest`.
Run once with AOS_RECEIVER_CPU=1 and once unset. Retain the seven-service
and IPC exports. In [K5gmsp and UiCw1B](dec20/fp-trials.jsonl) both
workloads passed. K5gmsp recorded 361 host thread samples, 8.103 ms
maximum sample separation and 7.81 ms of sampler CPU. The interval
covering submission to callback had 308.6 ms of vCPU thread CPU and
5.47 ms of run-queue delay over roughly 1.75 s. Callback and write gap
were 5083 ms and 5.411–5.422 s with sampling, 4379 ms and 4.864–4.875 s
without. These shared-host observations cannot isolate sampler overhead.

### FP retry exhaustion

The [host revision](dec20/fp-abort.sha256) fixes the stopped source
left by retry exhaustion in the harness. The target code is unchanged.
[Runs](dec20/fp-abort.jsonl) 3aBE0s and 5N6uF5 each observed 12 denied
cuts of the relocated probe, resumed the source, denied stale ownership
and verified the original register digest and 18 records on the original
private disk. Both checked at least two more synchronized writes after
cancellation. doJaSj passed positive independent transfer with native
IPC, 3405 ms dispatch, 4873 ms HTTP response and 5.264–5.276 s write
gap. See [reproduction and limits](receiver.md#no-eligible-cut).

M4poC2 refused damaged readback with zero active writers. nxLv9t
passed the block replica regression. mc97qN passed the existing
warm-writes-abort path. These and the three retry trials used the
updated host harness. `cargo test -p xtask` passed 232 unit and two
integration tests. `make test-host policy-check` passed.

Across the ten records in fp-trials.jsonl and six in fp-abort.jsonl,
all 16 reported successful scenario checks, no remaining children
and scratch removal. Seven were positive independent FP transfers.
For each of those seven the three fp-bank hashes, process output,
export and readback matched, and the bad PC was refused. Five of
seven write intervals had a lower bound above five seconds. The trials
overlapped unrelated local tests. This sample sets no service bound.

Local logs under `_build/evidence/fp-1220/` include original serial,
console and cleanup logs by run name. These contain sensitive diagnostic
state. The checked-in JSONL selects events and result fields from those
runs. Run one scenario at a time per build tree. The lab used separate
local build caches with byte comparisons against the source manifests.
An independent recheck of both compressed and decoded boot disks under
`_build/evidence/provision-u7p3if/boot-disks/` passed. Those disks still
contain only the prior diagnostics. No disk was written to a device.

Two `make gate` runs passed, each with 25 AArch64, 10 generic x86-64
and 10 RISC-V QEMU passes including the two-guest VNET scenario.
The first used intermediate development inputs. The second matched
fp-source.sha256 from 727b5f065a. The later host-only retry change
68696cef53 was tested with the focused scenarios above, host tests
and policy checks. The optional remoteos-sdl check skipped because
the binary was absent. [Local log digests](dec20/fp-logs.sha256)
cover both board gates and both host checks. The general board gate
does not exercise v6. Only the dedicated trials establish its results.

## Address-independent EL0 handoff and guest reuse

The [scenario commands and ABI](receiver.md#address-independent-el0-handoff)
and [acceptance criteria](acceptance.md#address-independent-el0-register-handoff)
apply to one trusted Buildroot guest on independent AArch64 QEMU virt
boards under TCG on a single Linux builder. Keep the seven-service and
IPC settings for the v6 guest, abort, board and damage controls and
`make qualification-checkpoint-replica` for the v5 regression.

In [the first regression series](dec20/el0-trials.jsonl), stock BusyBox
user ticks increased from 77 to 236 for PID 173 and from 84 to 259 for
PID 176. Both bank digests matched their independent receiver saves.
The guest needed no probe binary for these two runs. The PC could belong
to another process. The v7/v6 mismatch cancelled before suspension.
One-bit damage failed receiver verification with ownership still staged
and activation false. The v6 negative control made twelve unsuccessful
attempts and cancelled with the original source alive.

In [two competing-process trials](dec20/el0-pair.jsonl) each Linux
process accumulated additional user ticks and returned its exact
528-byte output. Process zero was active at both cuts. The second
process relied on Linux saving its context in guest RAM. These paths
exercise register restoration across context switches in this guest.
They cannot establish general lazy state handling or EL1 continuity.

The [managed reuse trace](dec20/el0-reuse.txt) shows two fresh zero
banks, two dirty readbacks, two execution pool revocations and stale
handle rejection. In a disposable copy of the final tree, run
`git apply docs/qualification/dec20/el0-dirty.txt` and then
`make qualification-fp-reuse`. This deliberately loads the generation
pattern during the second fresh check. Expect a nonzero exit, one
guest start and repeated refusal until CREATE times out at 240 seconds.
Discard the mutated copy. This tests the refusal path and provides no
assurance about untested processor or device state.

Earlier [development trials](dec20/el0-development.jsonl) preceded
the final host checks. ZkQrac failed. The application responded after
transfer but the console returned no primary digest. QtH4Jf passed
on repeat. Separating wake and digest commands exposed a second failure
on whole-board control Cor1aL. The shell's signal-zero test failed.
Neither record establishes a cause. The final harness checks the
original PID and runnable executable via /proc, requires exit zero,
then requests the digest. The whole-board positive control qvVlAp
matched, and znXkpV returned the expected Q31 damage. An earlier
partial build copy omitted a fixture referenced at compile time.
Supplying the tracked pair-109xgP.sha256 resolved that build error.

[Console excerpts](dec20/el0-console.txt) retain the two failures
with carriage returns and subsequent job notifications removed.
[Intermediate tests](dec20/el0-wake.jsonl) include 6ExCsN and 2eMPK3.
The second process was active at both cuts. Thus both orders were
observed across the series.
The intermittent symptom remains unresolved. Qualification remains
open for arbitrary kernel cuts, pending faults and lazy ownership.
The test operator and single guest remain trusted. No change to the
kernel, formal proof scope or hardware support follows from these runs.

### Final host and guest trials

[Filtered event and result records](dec20/el0-final.jsonl) from
[these inputs](dec20/el0-final.sha256) retain run identifiers and
cleanup status. Times are milliseconds from the handoff clock to
dispatch and to the application callback. The write gap bounds in
seconds include writer sleep, polling and scheduling. They cannot
measure an exact vCPU pause or predict real network downtime.

|Guest workload|Trial|Dispatch|Callback|Write gap, rounded out|Minimum complete native IPC rounds|
|---|---|---:|---:|---:|---:|
|Stock Linux hash|mqyV6p|3274|4745|5.484–5.495|1248|
|Relocated probe|rflur2|3114|4528|5.227–5.238|1232|
|Two processes|CwNapg|3219|4851|5.843–5.854|2016|
|Two processes|9CzRb0|2962|4826|5.575–5.586|1840|
|Fixed v6 control|OcKdJ1|3232|4182|5.214–5.225|1440|

Stock guest uptime advanced from 48.79 to 63.52 s across shell
samples. This checks progress over that interval only. All of these
experiments used a single builder and disposable private networks.
The board controls transfer the entire emulated board. Only the
independent receiver scenarios test per-guest state.

All eleven final scenarios passed including mismatch, v7 fault, v6
abort and v6 rejection. Each reported no remaining children and
scratch removal. Full local logs are under _build/evidence/el0-1220
with [log hashes](dec20/el0-logs.sha256). Both `make gate` runs
gave 25 AArch64, 10 x86-64 and 10 RISC-V passes. The first used
[intermediate sources](dec20/el0-gate.sha256). The second used
[the final VMM and earlier host harness](dec20/el0-source.sha256)
also used in the first regression series and managed reuse checks.
The general gate does not run these opt-in transfer tests.
[Pair](dec20/el0-pair.sha256) and [wake](dec20/el0-wake.sha256)
iterations changed the host scenarios. The final host ran
`cargo test -p xtask` (236 plus 2 passed) and
`make test-host policy-check` (passed, optional remoteos-sdl
binary absent). Checksums describe the selected build inputs,
not all tools or dependencies.

### Differential FP console observations

See the [run commands and fault definitions](receiver.md#diagnosing-ambiguous-probe-exits).
The [initial controls](dec20/observe-controls.jsonl) used
[these inputs](dec20/observe-first.sha256). The intact board and
three independent transfers delivered all twelve records each.
All hashes matched and signal-zero reported success throughout.
The negative board runs returned the expected errors for a reaped
child (5SB5cL) and an omitted record (oamk4f).

The [second series](dec20/observe-trials.jsonl) used
[these inputs](dec20/observe-source.sha256) with a separate guest
record count. The independent receiver rejected eleven delivered
samples against twelve produced (sikTdy). The other negative
trial (wM22lm) confirmed a missing PID and wait status 137.
These are deliberately failing qualification results. The integrity
checks caught the injected faults after activation. This exercise
cannot establish how the original two ambiguous failures arose.

Each of the six final diagnostic transfers (board and independent
guest with race, held and done) passed. [Delivered records](dec20/observe-rows.txt)
include both series. Across the six positive final runs, 72 of 72
observations matched Linux identity and state, with no signal-zero
misses. All unsynchronized race observations already had the fetched
file. The held trials kept the job open throughout sampling. No
observation captured the instant of exit. These correlated samples
do not bound a failure probability. The original failure remains
open. The 24-hour soak uses an earlier checkout.

The host-only diagnostic changed no guest image, platform code or
kernel. `cargo test -p xtask` passed 237 plus 2 tests and
`make test-host policy-check` passed with the optional remoteos-sdl
check skipped. The focused QEMU scenarios exercised the harness.
The general board gate reported above predates this diagnostic.

With observation disabled, YY2mpt and P0sAtd both passed. The latter
dispatched in 3439 ms and saw the application callback in 6375 ms.
Across both series all sixteen results reported scratch cleanup and
zero remaining children. Private artifacts in _build/evidence/observe-1220
have [these hashes](dec20/observe-logs.sha256).

### Staged v7 spare trials

Use the [procedure and limits](receiver.md#staged-v7-register-recovery)
with the [acceptance criteria](acceptance.md#staged-fp-readback-replacement).
The [development runs](dec20/fp-retry-development.jsonl) used
[earlier code](dec20/fp-retry-development.sha256). LYANmz and nubMMH
started three boards while allocating only two slots. Exclude them
from admission and recovery claims. The corrected harness reserves
slot 3, checks contention and requires the reservation at preboot
and in a transaction that also checks the source fence after failure.

In the [corrected series](dec20/fp-retry.jsonl) on the
[listed inputs](dec20/fp-retry-source.sha256), qT47ZO rejected
the corrupted primary, verified the staged state and selected the
already paused spare at 2366 ms. It dispatched at 4343 ms and saw
the application callback at 5899 ms from the start of the handoff.
The relocated Linux probe returned its exact register digest.
The disk writer continued from 7 to 19 synchronized records with
a 6.279–6.290 s observed write gap including sleep and polling.
Native IPC advanced by at least 1392 complete rounds. The guest
writer uptime sequence remained increasing. These are local QEMU
observations on a shared builder. They establish no physical failover
deadline or uninterrupted service.

In mslCTP both loaded registers failed independent readback. Two
separate QEMU processes were reaped. Each read-only transaction
observed the same staged cut and reservation with no target audit
entry. No activation or third import occurred. This is a refusal
test. The harness removes its private cluster and data on exit.

The [read transactions](dec20/fp-retry-fences.txt) also include
re0InX with [one deliberately changed digit](dec20/fp-retry-mutant.txt)
in the comparison. The stored cut begins with a different digit as
recorded in the staged event. Transaction 10 returned FAILURE with
the owner still staged. The command exited nonzero before replacement.
This negative result is included in the corrected series. The earlier
two-slot observations are excluded. Host testing ran
`cargo test -p xtask` (237 plus 2 passed) and
`make test-host policy-check` (passed with optional remoteos-sdl
absent). The changes affect the Linux qualification controller and
its scenarios. No new seL4 image or board support is claimed.

In 63exu5 the same recovery again passed integrity and ownership
checks with 7 to 19 disk records and at least 1216 native IPC rounds.
It **missed the five-second dispatch target** at 5232 ms. Callback
took 8023 ms and the observed write gap was 8.231–8.242 s. Neither
run establishes bounded recovery. The v6 and v7 single-receiver
rejection controls and the disk-spare regression passed. All seven
corrected-series runs including the mutated refusal reported zero
remaining children and scratch removal. Local evidence under
_build/evidence/fp-retry-1220 has [these hashes](dec20/fp-retry-logs.sha256).

### Concurrent paused import · December 20

The two earlier spare runs differed in more than copy speed. 63exu5
needed a third suspension attempt and spent about 1.02 s across the
two intervals from EL1 refusal to register readback, versus 0.47 s
in qT47ZO. These intervals include deliberate malformed inputs. Both
receivers also performed sequential disk and memory staging. The
[concurrent implementation](receiver.md#overlapping-disk-and-ram-staging)
keeps every refusal and verification step.

Four private build trees each ran a serial and parallel trial under
the seven-service profile and native IPC pressure. Trees 1 and 3
started serially and trees 2 and 4 started in parallel mode. Other
trials and an older soak ran on the same builder. The sample has
shared load and no hard timing guarantee. [Filtered receipts](dec20/parallel-trials.jsonl)
include the input hashes and protocol observations for each run.
[Source hashes](dec20/parallel-source.sha256) cover the selected
inputs before a test-only change from an unbounded barrier to timed
channels. [Updated test inputs](dec20/parallel-tests.sha256) were
used by the RAM pre-copy regression and final host checks.

[Phase times](dec20/parallel-phases.tsv) are rounded milliseconds.
Ready, disk, RAM, joint staging, malformed inputs and load are sums
across primary and spare. Disk and RAM overlap in parallel mode.
The staging milestone runs from handoff start through publication of
the original fence. The rejection interval includes reaping and
quorum checks through spare selection. Readback starts with the
second register verdict and includes independent export, timer and
disk checks. Commit includes readiness and ownership checks. Callback
lag starts at dispatch. Event intervals include log synchronization
and these columns are not all additive.

|Pair in run order|Serial run|Parallel run|Joint serial / parallel (ms)|Dispatch serial / parallel (ms)|Callback serial / parallel (ms)|
|---|---|---|---:|---:|---:|
|1 serial first|ZwTgpB|2UUuxI|764 / 605|4539 / 4184|6125 / 6126|
|2 parallel first|xHan1W|MHlIK9|723 / 694|4350 / 4755|6707 / 6324|
|3 serial first|vCKL9r|YOmZTd|811 / 606|4790 / 4466|6530 / 6006|
|4 parallel first|Y7U2T6|ni02oT|729 / 705|4464 / 4535|6494 / 6214|

The median joint staging interval across both attempts fell from
746.5 to 650 ms using the rounded samples. It fell in every pair.
Keep parallel staging as the spare experiment default. Dispatch
medians were 4501.5 and 4500.5 ms. The second trial in each pair
dispatched sooner regardless of strategy. There is no evidence of
a consistent end-to-end improvement. Malformed submissions alone
ranged from 336 to 580 ms, and callback lag ranged from 1540 to
2357 ms. All eight trials required exactly two suspension attempts.
The five-second target held for these dispatches. The earlier
three-attempt miss remains unresolved.

All eight register outputs matched, writes continued with matching
acknowledged counts and at least 1312 complete native IPC rounds per
trial. The double corruption case kLhIZI rejected both imports.
TgRsx7 deliberately changed the expected fence using the previous
mutation patch and failed at transaction 10 before spare import.
The RAM pre-copy and corrupted-primary RAM fallback controls passed.
All twelve results including the expected failed command reported no
remaining children and scratch removal. Both host test passes ran
238 plus 2 xtask tests and passed make test-host policy-check with
the optional remoteos-sdl check skipped. [Local log hashes](dec20/parallel-logs.sha256)
refer to _build/evidence/parallel-1220.

### ARM retry and publication failures

The [initial trials](dec20/cuts-initial.jsonl) used
[these inputs](dec20/cuts-source.sha256) before the receiver fix.
The first three-attempt legacy trial atvmO5 stopped after the owner
commit and disk verification with IMPORT_FAILED before state 10.
It has no dispatch measurement. Do not silently replace this failure
with a later positive run. Zg6r3e and Xh093V dispatched in 5262 and
5574 ms. The short trial AfdGGH needed a fifth suspension, including
one genuine refusal and the longer fourth backoff, and took 5135 ms.
All three missed the target. The original traces lack an instruction
trace at the mailbox store so causal attribution of atvmO5 is limited.

In [forced order tests](dec20/cuts-ordering.jsonl) and the initial
OC61s7 control, the [publication procedure](receiver.md#receiver-publication-order)
isolated the stale shared-value checks. On old code OC61s7 failed
before state 10 after a commit and P9DW3U failed before state 7.
On the [corrected code](dec20/cuts-fixed.sha256) f2lLfy with both
forced waits dispatched at 3478 ms and received the callback at
4768 ms. The independent guest completed its register, memory,
disk, IPC and network checks. OjJ2jm forced failure before rebase
publication and still failed before state 7. Each forced run uses
its own specified patch on top of the corresponding inputs.

Initial cancellation M5XuFE reaped both receivers, kept the source
alive and confirmed slot 3 release at revision 9. The deliberate
[slot reassignment](dec20/cuts-slot-mutant.txt) in YCgae1 forced
transaction 10 to fail with owner cancelled-1. A new read confirmed
the competing value other remained intact.

The [fixed VMM trials](dec20/cuts-trials.jsonl) used the initial
short retry schedule of 23, 46, 69 and then 411 ms. See
[the host clock definitions](receiver.md#delayed-arm-cuts-and-source-resumption).
KL2fsi had two genuine refusals and two deliberately withheld valid
cuts. It dispatched after 5028 ms on the fifth suspension. The final
interruption to VMM activation was bounded by 3929–4118 ms. The
legacy four-attempt cases C18bZE and 8i5PE9 also exceeded the
five-second target at 5184 and 5281 ms. A successful integrity
result does not override a timing miss.

[Five-attempt controls](dec20/cuts-cap.jsonl) on
[the capped inputs](dec20/cuts-cap.sha256) compared 137/274/411/411
with 23/46/69/69 ms. These overlapping QEMU runs shared the build
host with other tests. The second pair reversed the order within
each build tree. See [timings](dec20/cuts-timing.tsv) in rounded
milliseconds. Retry interruption bounds are sums, sleep is requested
time and callback lag starts at dispatch.

|Run|Wait policy|Withheld / refused|Dispatch ms|Callback ms|
|---|---|---:|---:|---:|
|yhcg0t|Legacy|4 / 0|5973|7277|
|9Vosx7|Short|1 / 3|4587|6257|
|CS6qxt|Short|4 / 0|5923|8097|
|Op2UqV|Legacy|4 / 0|5992|7469|

All four passed functional checks. Only 9Vosx7 met five seconds.
CS6qxt spent at least 4891 ms in the final interruption alone.
Keep the original retry timing by default. No scheduling guarantee
or guest-visible downtime bound follows from these trials.

On the same inputs WmTphW correctly refused release of a reassigned
slot. Unmodified cancellation kkY3kT with short waits failed.
Seven retries completed. On suspension eight the source reported
a failed FP completion check and quarantined itself. The controller
timed out reading the suspend reply. This failed before the intended
cancellation and cannot count as a successful rollback. The original
diagnostic cannot distinguish the missing marker from a bad PC.
There is no
established causal link to the shorter waits.

The same capped build passed stopped v5 import sppPRS, stock
WqMr6c, single destination a7hrJU and spare tGwj9j. The latter
dispatched in 4004 ms with a callback at 5868 ms.
[Restoring the default](dec20/cuts-policy.sha256) changed only
the host selection when the environment variable is absent.
[Repeats](dec20/cuts-policy.jsonl) v0kAig (default) and usEfLJ
(explicit short) reached all twelve attempts, reaped both receivers,
verified the resumed source with 18 and 16 source records respectively
and released slot 3 at revision 9. JqMAoK rejected two damaged
readbacks with zero running writers. The default spare y4r9g9
dispatched at 4299 ms and received its callback at 6152 ms.

The [diagnostic inputs](dec20/cuts-diag.sha256) add fixed failure
categories and track guest_fp.h in both VMM object rules.
[Serial excerpts](dec20/cuts-quarantine.txt) show that wVMWoL
with the omitted store detected a missing marker away from entry.
V4ycNl with the deliberately wrong expected PC reported an
unexpected stop position. Both quarantined the guest. Like kkY3kT
their last successful ownership transaction was reservation, with
no recorded fence, commit or dispatch. These deliberate failures
test detection and do not identify the cause of kkY3kT.

The full make gate on cuts-fixed passed 25 AArch64, 10 x86-64
and 10 RISC-V QEMU cases including two-guest VNET. It precedes
the final host policy and diagnostic edits. The host policy build
passed 239 plus 2 xtask tests. The diagnostic build passed
make test-host policy-check with optional remoteos-sdl skipped.
[Local hashes](dec20/cuts-logs.sha256) refer to retained files under
_build/evidence/cuts-1220. These private QEMU guests and local
quorum members supply no physical host, independent power fencing
or cross-ISA migration evidence.

[Final diagnostic trials](dec20/cuts-diag.jsonl) include both
deliberate failures above. Cancellation 8RsD0S with short waits and
rw6bQE with legacy waits completed twelve attempts with 17 and 18
source records. The default spare gmPlX7 dispatched after 4584 ms.
The final scheduling interruption was bounded by 4097–4308 ms.
The application callback arrived at 6368 ms. The host observed a
6499.792–6509.950 ms write visibility gap (rounded) and at least
1392 complete native IPC rounds. All 47 distinct receipts across the
six trial groups report zero remaining children and scratch removal,
including the failed commands.

### Refusing an asserted v7 source timer

[Inputs](dec20/due-source.sha256), [events and cleanup](dec20/due-runs.jsonl)
and [injection procedure](receiver.md#asserted-virtual-timer-on-a-v7-source)
cover the same private ARM lab with period seven and native IPC.
Across the earlier 47 receipts, suspended source serial logs showed
six saves at timer control 5 and one unforced completion failure
at 5. The new rule excludes this observed condition. It neither
identifies the cause of kkY3kT nor rules out a later timer race.

|Run|Source and result|
|---|---|
|ajV1Hw|Unmodified short-wait cancellation. Attempt 4 had aligned EL0, zero occupied LRs and an asserted timer. The VMM returned 11 and resumed. Attempt 8 also had an occupied LR. Twelve attempts, eight saves, 16 verified source records and release.|
|khO1KG|[One injected assertion](dec20/due-once.txt) on the first eligible save at attempt 3. Attempt 4 transferred, dispatch 4817 ms, callback 6667 ms and at least 1488 native IPC rounds.|
|4BrVa3|[Persistent injection](dec20/due-always.txt) on eleven eligible cuts plus one real kernel cut. Twelve resumes, no FP save, 19 source records and release.|
|WoI8KI|[Bad publication](dec20/due-bypass.txt) rejected by the controller before the source fence. Expected failed command.|
|YtyuPk|Ordinary spare dispatch 4175 ms and callback 6425 ms.|
|KpZhxM|Two damaged readbacks rejected, zero running writers.|

### Offline FP register and disk readback

See the [commands](receiver.md#retain-and-inspect-a-complete-v7-guest-cut),
[trial records](dec20/offline7-runs.jsonl) and
[mode, length and checksum checks](dec20/offline7-files.txt).
The [export code](dec20/offline7-source.sha256) includes a new
manifest unit test added after nKegRl was started. The later
[loader build](dec20/offline7-faults.sha256) adds the opt-in
fault sweep. Each load ran in another build tree with no source VM.
The controller, scratch storage and local build keys share one host.
The durations below include receiver builds and lab setup.

|Export|Stopped load|Result|
|---|---|---|
|v5 c7OgDA|8KGVUH, 30.117 s|Earlier six-file format passed.|
|v7 nKegRl|d3K3aW, 29.169 s and I7xgW4, 30.341 s|Original cut matched after a successful move with dispatch at 3274 ms and callback at 5102 ms.|
|v7 qx4eNN|KCeFaD, 28.989 s|Both bad receivers had exited. The fresh stopped receiver read back the original staged cut.|

I7xgW4 and KCeFaD each rejected ten malformed cases before receiver
build, staged a repaired copy and independently verified the original.
Register transfer ran on the guest TCB. There was no workload activation,
TCP reconnection or time-continuity claim on offline load. Stopped
readback confers no ownership. The saved package intentionally omits
controller authority and has no automatic freshness or rollback check.

The concurrent verification build also retained seKBuf after double
rejection. Fresh receiver lRJ211 accepted the matching cut after its
ten negative checks. These experiments retain plaintext checkpoints
only in the private build trees. The ledger contains hashes and
selected events. Never put checkpoint files in the repository.

### Diagnostic boot disks checked again

Both compressed archives from [Y1kXvC](dec20/provision-Y1kXvC.json)
matched the [reviewed pins](dec20/provision-Y1kXvC-compressed.sha256).
Streaming decompression also reproduced both raw digests. Separate
[PC99](dec20/readback-D9DteS.json) and [Pi 5B](dec20/readback-ZCFtwB.json)
readback runs verified 8,000,000,000 and 16,000,000,000 bytes
respectively, including layout and FAT content. Use the
[readback commands](runbook.md#check-transported-media-and-returned-captures).
These files still contain diagnostic compositions. Neither physical
device was written, booted or enrolled in a cluster.

### Parallel verification and process continuity

[Trial records](dec20/due-verify.jsonl) cover the
[original comparison](dec20/due-verify.sha256),
[updated process identity check](dec20/due-identity.sha256) and
[default change](dec20/due-final.sha256). The pairs ran in separate
build trees with overlapping activity, including the regression gate.
All used service period seven and native IPC. The two intervals in
the following comparison cover hashing after reaping a rejected board
and after rebasing the accepted one. They exclude descriptor checks
and commit. Dispatch and callback start at the first suspend request.

|Pair in run order|Serial / parallel run|Combined verification ms|Dispatch ms|Callback ms|
|---|---|---:|---:|---:|
|1 serial first|shVv3I / JndjAa|159.0 / 69.1|4638 / 4558|6655 / 6775|
|2 parallel first|kSCdmX / ssJhqK|154.4 / 62.3|4212 / 3954|6307 / 6233|
|3 serial first, repeated|cExLSk / VSxByY|253.1 / 65.3|4399 / 3984|5913 / 5671|
|4 parallel first|csSNuB / hkmReY|171.9 / 66.7|4517 / 4540|5997 / 6380|

In the first attempt at pair 3, 8G8otj reported exit-gone after
dispatch at 4502 ms and callback at 5815 ms. The failed proc read
printed PID 187 and state R, so process death is unconfirmed. The
original command failed, and both members of this pair were run
again with the start-tick check. [Console excerpts](dec20/due-wake.txt)
show recovery on the second read in S1Ufck. QPEABA exhausted three
reads, r9YfMi saw a different start tick and QifvFA confirmed SIGKILL
with wait status 137. Those three negative commands failed as intended.

QB813c never reached disk injection because every attempt had an
occupied LR. It exited with a checked source cancellation. In 0a0XY1
the [changed frozen volume](dec20/due-disk.txt) was rejected after
the primary exited. In 59cuoI the stale fence failed transaction 10
while the owner remained staged. Neither proceeded to spare selection.

Across the four successful pairs the median total time for these
file checks fell from 165.4 to 66.0 ms. The parallel time was lower
in every pair. Median dispatch went from 4458 to 4262 ms. Median
callback went from 6152 to 6306.5 ms. hkmReY took three attempts,
the other seven took two. The four pairs do not establish a general
latency improvement or bound. Keep parallel verification as the
default in the two spare trials only. The final default double
rejection 807dyg checked both sets in 32.1 and 31.9 ms, left the
owner staged and reported zero running writers.

Fresh checkouts with the final changed files applied to ebb7516d69
passed the following scenarios. Both ran verified Linux guest writes,
a network exchange across handoff and native IPC on the receiver.
Times in milliseconds are separate host observations.

|Scenario|Dispatch|Callback|Write visibility gap|Minimum complete IPC rounds|
|---|---:|---:|---:|---:|
|zCDBYr direct, retained|3032|4231|4988–4999|1680|
|lZUrI2 rejected primary then spare|4507|6323|5547–5557|1568|

The spare trial bounded the final control interruption at 3703–3914 ms.
These are local same-ISA experiments. Application callback and write
visibility include guest scheduling and service latency. Neither is an
instruction-level pause measurement. The timing target remains open.

The full make gate on due-source passed 25 AArch64, 10 x86-64 and 10
RISC-V QEMU checks. The subsequent edits affected host qualification
and documentation. The final checkout passed 243 plus 2 xtask tests
and make test-host policy-check. The optional remoteos-sdl test was
skipped. [Local log hashes](dec20/due-logs.sha256) are relative to
_build/evidence. Development signing keys remain in use.

Final stopped load BiLtCA verified zCDBYr's same cut after ten
negative checks in 29.865 s including build. It recorded no source
boot or workload activation. All 35 distinct checkpoint trials in
the three ledgers above reported zero children remaining and scratch
removal. Eight commands failed, including six intended refusals, the
unresolved original proc read and the disk trial that could not
reach injection. No failed command is counted as a successful move.

### Bounded reload from a private ARM guest cut

[Host inputs](dec20/reload-source.sha256), [procedure and fault patches](receiver.md#reload-after-two-rejected-register-banks)
and [trial events](dec20/reload-runs.jsonl) cover v7 ARM Buildroot
on separate local virt-10.2 TCG processes with the original period
seven and native IPC configuration. The three-member etcd store
already had one leader reaped and a replacement elected. The same
trusted controller remained alive. No physical cluster was used.

|Run|Case|Dispatch ms|HTTP callback ms|Write visibility gap ms|Source / final acknowledged writes|Minimum IPC rounds|
|---|---|---:|---:|---:|---:|---:|
|o0jvZB|Sealed copy|14483|16068|16954–16964|7 / 20|1552|
|Ybgv1h|Seven loose inputs withdrawn|12383|13612|14100–14111|7 / 20|1680|
|F5twCm|Retained after handoff|12791|14200|15184–15194|7 / 19|1344|

Times run from the first suspend request except for write visibility,
which brackets the inter-record gap observed on the host. Every reload
missed five seconds. In o0jvZB sealing completed at 1912 ms and
reload admission at 5307 ms. Booting a fresh board to standby took
7227 ms. These measurements include local contention. The guest's
register digest, working memory, process and writer identity, disk
contents and original split HTTP transfer passed. The network test
covers one established lab flow. It does not measure general outage
or transparent behavior on a shared network.

In o0jvZB transactions 13–16 rejected a wrong cut, admitted one
reload, refused replay and refused the old staged commit. Transactions
17–20 rejected a wrong digest, committed the verified cut, refused
a duplicate and denied reversal. Transaction 21 released ownership
and the extra slot after guest exit. The [retained file checks](dec20/reload-files.txt)
for F5twCm matched the manifest pin from before either failed import.

|Fault or regression|Observed outcome|
|---|---|
|9q0WiS|Truncated FP bank rejected before admission.|
|uFkpKJ|Reassigned slot denied at transaction 14. Owner remained staged-1.|
|FJvXSe|Changed fence after readback denied at transaction 18. Owner remained reloading-1.|
|52SioH|Reaping the isolated new receiver before staging produced a broken pipe. No fourth receiver.|
|6gXgBX|Default double rejection left no writer.|
|zV3WMq|Ordinary spare dispatch 4310 ms and HTTP callback 6060 ms.|
|jIaQqi|The earlier zCDBYr package passed offline load and the negative sweep without activation.|
|3l4DQT|A second etcd voter exited after fresh readback. Lease 16 failed with context deadline exceeded.|
|n45upz|Offline load matched F5twCm's manifest and cut. Ten invalid variants were rejected. Source boot and activation were both false.|

All five injected failures returned nonzero. None recorded a successful
target commit, switch link, dispatch or application receipt. All twelve
runs reported zero remaining children and removed scratch directories.
The [log checksums](dec20/reload-logs.sha256) are relative to the local
`_build/evidence/reload-1220/` archive. Guest memory and disk contents
are excluded from the repository. `cargo test -p xtask` passed 243 unit
and two integration tests. `make test-host policy-check` succeeded with
the optional remoteos-sdl check skipped. This controller change did
not rerun the full OS gate or the 24-hour soak.

### Transported pair rehearsal

The [rehearsal](runbook.md#rehearse-a-transported-pair) ran on Linux
x86_64 with QEMU 10.2.1 TCG. See the [selected events and results](dec20/rehearsal.jsonl),
[source hashes](dec20/rehearsal-source.sha256) and [local log hashes](dec20/rehearsal-logs.sha256)
relative to `_build/evidence/rehearsal-1220/`. The 695a3e1acf checkout
included the recorded changes. The receipt unit test was added after
the initial launch. The small pair used the final source.

|Run|Pair or fault|Outcome|
|---|---|---|
|63tsFR|8 GB PC99 and 16 GB Pi from Y1kXvC|31.789 s total, first AMD display marker 1826 ms after launch|
|WbohYD|134218240 and 268435456 bytes from fresh provision 1PoLIC|9.309 s total, marker 1578 ms|
|AHayc1|Set passed to false on a copy of Y1kXvC|Refused receipt|
|2GJ52d|Remove final byte of copied Pi Zstandard archive|Incomplete frame|
|llsIr3|Replace byte at offset 4 of copied virtboot.bin with ASCII X|Firmware digest mismatch|
|TCPhg7|Write ASCII X to offset 200000000 in a copy of the smaller Pi disk and recompress|Whole disk mismatch|

All faults ran on disposable copies and recorded zero QEMU launches.
All six guardian reports showed no surviving children and successful
scratch removal. Both successes observed the display-only marker,
separate serial startup to fault wait and ARM virt U-Boot refusal
followed by a matching 2813332-byte read. Both single-board static
checks passed on Y1kXvC (iALaGq and kuI89G). These are diagnostic
media. Physical boot, Pi firmware execution and cluster installation
remain open. No block device was written.

`cargo test -p xtask` passed 244 unit tests and two integration tests.
`make test-host policy-check` passed with the optional remoteos-sdl
binary absent. The OS gate was not rerun for these host-only changes.

### PC99 service media

[Reproduction and recovery](runbook.md#pc99-service-diagnostic) ·
[Source hashes](dec20/pc99-service-source.sha256) ·
[Selected results](dec20/pc99-service.jsonl) ·
[Serial excerpts](dec20/pc99-service-serial.txt)

The [paired images](dec20/pair-RQ8QH6.sha256) are in
`_build/evidence/pair-RQ8QH6/diagnostics/`. The compressed example
disks are in `_build/evidence/provision-ZkqGSY/compressed/`. Compare the
[archive hashes](dec20/provision-ZkqGSY-compressed.sha256) and use the
[independent receipt](dec20/provision-ZkqGSY.json) for raw verification.
The receipt omits the build host's absolute output path. The examples
are 8000000000 and 16000000000 bytes decoded. Neither size is a measured
capacity for an authorized target.

|Run|Observation|
|---|---|
|L1l9sC, HjTFnb|Six domains started on PC99. The new client checked 128 RPCs. Root accepted the report after suspending the client and deleting its two endpoint slots.|
|2tZjTG, 88zhQk|Changing the count by one or returning range instead of unavailable produced a rejected report and no marker. Both suites exited nonzero. Restoring the real service reproduced the ISO and raw disk.|
|Ebgdov, MAleGS|Default five-domain images passed after switching back. Both builds produced identical bytes with a new digest compared with 109xgP.|
|aUY7cE, sQj1SX, wCeeVw|Both earlier and rebuilt foundation inputs passed provisioning. The latter passed rehearsal.|
|J1Hma2, 2FBDvq, 6JjTym|Requesting the service profile with foundation media failed at installation, readback and rehearsal respectively.|
|EGtBZl|Changing only the trusted FAT field to the other allowed profile failed before emulator launch.|
|ZihRp1, UScbAV|The first pair builds failed on missing Bison data then missing libbfd and libopcodes. Setting BISON_PKGDATADIR, M4 and the private binutils runtime library path fixed the relocatable toolchain.|
|RQ8QH6|Both architectures passed. The opt-in image matched L1l9sC. A corrupted nameserver ELF stopped startup before any PD. ARM virt executed its own 128-call payload with fault attribution and one lost trace write.|
|ZkqGSY, KU7Gjw|Provisioning and local rehearsal passed in 48.430 s and 30.637 s.|
|6acbDL, MQKJHg, F1eE7b|Both transported archives passed individual readback. Rehearsal from the workspace copies took 30.105 s with zero surviving children and scratch removed.|

The PC99 USB first-marker samples for RQ8QH6, ZkqGSY, KU7Gjw and
F1eE7b were 1828, 1581, 1833 and 1827 ms from host launch. QEMU 10.2.1
TCG q35 used EPYC-Rome-v2 with unsupported feature warnings. The
separate port trace observes writes at 0x3f8. The USB test disables
both UART and debug port. The marker attests only to the trusted
diagnostic code reaching that point. No continuous health check,
device entropy, Ryzen virtualization or physical display is established.
The Pi raw disk was read by ARM virt firmware, which refused execution
and matched the payload hash. A Pi 5B cold boot remains outstanding.

The trial set includes intermediary builds on 247ca44b33. The final
source hashes apply to L1l9sC, HjTFnb, MAleGS, RQ8QH6, ZkqGSY,
KU7Gjw and the workspace transport trials. The earlier service trials
used the same target code with less strict host transcript checks.
The two malformed cases deliberately changed one line in a private
checkout. The host suite passed 246 xtask unit tests and two integration
tests. `make test-host policy-check` passed with the optional remoteos-sdl
binary absent.

#### PC99 endpoint rights

The [three disposable variants](runbook.md#pc99-service-diagnostic)
attached the calling endpoint to each request. With Write and GrantReply
only, UQnAeZ saw no extra badge and completed. Adding Grant in B1RaC5
caused the zero-badge check to fail and the display stayed unmarked.
With Grant and a requirement that the extra badge equal the nonzero
caller badge, v2aOLJ completed. This exercises actual kernel unwrapping
on the same endpoint. No authority was added to the published client.

After restoring the client, server and root, kpWWCw reproduced both
published PC99 digests. The [gate](dec20/pc99-gate.txt) exited zero
with 45 board passes including two-guest durable network reconciliation.
The secondary guest was ready on the second create attempt.
[Gate source hashes](dec20/pc99-gate-source.sha256) match the final
target changes. The gate ran concurrently with the later host changes
to media.rs, mod.rs and provision.rs. Their final versions were tested
by the host suite and the separate media runs above. The [local log
checksums](dec20/pc99-service-logs.sha256) are relative to
`_build/evidence/pc99-service/`. The ongoing soak uses an older build.

### Retention during reload

[Procedure and faults](receiver.md#retention-during-reload) ·
[Source hashes](dec20/salvage-source.sha256) ·
[Selected receipts](dec20/salvage.jsonl)

Linux x86_64, QEMU TCG ARM virt and the private three-voter etcd lab
used the seven-service receiver profile with native IPC. The baseline
at 76ed20b776 used the withdrawal fixture. All revised runs included
the publication change. A host-only unit test was added while the first
live trials ran. Each stopped loader ran in a separate checkout from its
exporter. No lab used physical hardware.

|Live run|Result|Independent stopped import|
|---|---|---|
|KGOKlT baseline|After withdrawal the application replied and ownership was released. Publication then failed with ENOENT. No retained cut.|Unavailable|
|MK3NCZ withdrawal|Published before both rejections, activated the recovered guest, released ownership. No loose inputs needed.|6H1l9p|
|24Dnm1 damaged working FP bank|Rejected the truncated scratch component before admission.|YL7vci|
|YroxSD lost quorum|The second voter exited and the lease request timed out. No commit.|nUG16r|
|51OyYj controller killed|After fp-retained the worker died by SIGKILL. The guardian rejected the run, reaped five processes and removed scratch.|8YPID6|

All four stopped imports reproduced the original cut and manifest pin
with source_boot and activated both false. YL7vci and 8YPID6 also
rejected ten altered inputs apiece. Each retained directory had mode
0700 and seven files of mode 0600. After checking file digests and
completing the offline loads, we removed the four test packages.
Unlinking does not establish physical erasure.

Across the four publications the interval between fp-sealed and
fp-retained was 528–571 ms. MK3NCZ dispatched at 13508 ms, received
the application reply at 14934 ms and observed a write visibility gap
of 15414–15425 ms. The five-second target remains unmet. These timings
include concurrent lab activity. A retained package after a live move
is an earlier disk and RAM generation. Successful stopped import does
not establish the authority or data freshness needed for restart.

DSMi1S rejected an occupied publication path, preserving the previous
sentinel as the sole file. No partial directory remained. None of the
four revised negative runs recorded successful target ownership,
switch attachment, dispatch or application receipt. The scratch-only
control 7qjWU4 activated and released the target with no sensitive
event or retained directory. All eleven runs reported zero remaining
children and scratch removal. [Local log checksums](dec20/salvage-logs.sha256)
are relative to `_build/evidence/salvage-1220/`.

`cargo test -p xtask` passed 247 unit and two integration tests.
`make test-host policy-check` passed with optional remoteos-sdl
unavailable. The controller-only change did not rerun the OS gate.

### Sealed supervisor loss on Linux, December 20

[Procedure and boundary](supervisor.md#reimport-after-the-supervisor-dies-with-a-sealed-guest)
· [Selected events](dec20/sealed-supervisor.jsonl)
· [Source and local evidence checksums](dec20/sealed-supervisor.sha256)

Base ff15c0be81 with the indicated Rust changes, QEMU 10.2.1 TCG
virt-10.2 AArch64, Buildroot, three local mTLS etcd voters, Linux
subreaper. M6 and M7 remain partial.

|Run suffix|Observed result|
|---|---|
|RpGTEE|Three slots. SIGKILL to reap 40 ms, to verified retirement 19,581 ms including minority timeout, ten package refusals and a receiver rebuild. Stopped ABI 7 readback matched the sealed cut. Stale retirement and replay failed around one success.|
|Pj3y0z|Changed bytes 0–3 of the sealed FP bank to 9a b1 52 00 after reap. The inspection reservation was acquired. Import failed on fp.bin before the replacement launch or retirement.|
|1POvSM|Two slots rejected before supervisor launch.|
|HhsD4D|Two-slot staged control on the initial patch retired without inspection in 5,407 ms.|
|yW8yDc|Initial sealed run before the additional retirement epoch and replay checks. Reap 51 ms, verified release 18,304 ms.|

All five guardians reported scratch removal and no remaining children.
The negative runs retain failed scenario verdicts. Local logs are under
`_build/evidence/checkpoint-supervisor-<suffix>`. No connection or
application resumed after the kill. Recovery with a new writer epoch
remains open.

Final source passed `cargo test --offline -p xtask` (247 unit and two
integration tests) and `make test-host policy-check` with the optional
remoteos-sdl binary absent. This host controller patch did not rerun
the full OS gate.

### ARM guest service recovery after supervisor loss, December 20

[Procedure](supervisor.md#recover-a-running-guest-after-losing-the-supervisor)
· [Selected events and results](dec20/restore-supervisor.jsonl)
· [Rust sources and private log checksums](dec20/restore-supervisor.sha256)

Base 5b0371e929 with the indicated controller changes. Linux, QEMU
10.2.1 TCG virt-10.2 AArch64, Buildroot ABI 7 EL0 FP probe, default
period, three board slots, one private switch at a time and three
local mTLS etcd voters. Each run used its own checkout. Concurrent
runs shared a host. These observations give no worst-case bound.

|Run|Reap ms|Dispatch ms|New HTTP verified ms|Release ms|Synced records|
|---|---:|---:|---:|---:|---:|
|S6Qll1 initial|61|14709|28242|34501|8 → 21|
|WzIQlX final|60|14457|30570|37072|7 → 21|

All intervals start at the supervisor kill after the guest was already
suspended. The original stream was lost. The HTTP measurement includes
a fresh request, transfer and guest digest confirmation after other
checks. Both runs rejected replay after the lost fence reply and
verified identical FP output, the live shell, 256 KiB memory payload,
guest record ordering and reconstructed 64 MiB disk. WzIQlX also
refused the stale slot revision added after S6Qll1. Guest shell uptime
advanced from 37.05 to 55.47 s. The gap between guest records 6 and
7 was 5.24 s. Host and guest clocks measure different intervals.

|Run|Verdict|
|---|---|
|B79Jo9|Expected failure. SIGKILL after target commit before switch attachment.|
|Nh9GZz|Expected failure. SIGKILL after dispatch. Neither crash recorded release. The guardian reaped four processes in each run.|
|DJYjcy|Expected failure. Replaced execution image rejected before replacement launch.|
|k2ifNn|Stopped inspection with fault sweep passed without activation.|
|97FxGX|Planned handoff control with both FP receivers rejected and reload enabled. The original HTTP application replied in 14,456 ms. Dispatch took 12,605 ms.|

All seven guardians removed scratch with zero children remaining.
The two crash injections ran before a comment relocation. The planned
control used `make qualification-checkpoint-fp-exhaust AOS_FP_RELOAD=1`.
All executing cases missed the five-second dispatch target. M6 and M7
remain partial. Loss of the outer custodian still destroys the lab
store. Follow-up work covers surviving
quorum and recovery of the newest writable volume.

`cargo test --offline -p xtask` passed 247 unit and two integration
tests. `make test-host policy-check` passed with optional remoteos-sdl
absent. No full OS gate rerun for the host controller changes. Local
receipts and consoles are in `_build/evidence/<run>` using the full
run names in the selected events.

### Second controller loss on ARM, December 20

[Procedure](supervisor.md#cold-recovery-after-a-second-controller-dies)
· [Selected events](dec20/second-loss.jsonl)
· [Source and local evidence digests](dec20/second-loss.sha256)

Base 1a8a792325 with the indicated changes. Linux subreaper, QEMU
10.2.1 TCG AArch64 virt-10.2, Buildroot ABI 7 source, 64 MiB private
disk, three reserved board slots and a local three-member etcd 3.5.16
mTLS cluster. Concurrent labs shared a host. M6 and M7 remain partial.

|Final run|Second kill point|Reap ms|Cold service ms|Observation|
|---|---|---:|---:|---|
|lw43cr|Committed before attachment|40|31,231|All seven source records. Disk matched the sealed source.|
|dRf1bi|Writing after new HTTP transfer|51|32,178|Seven source records, 21 acknowledged and recovered. Disk differed from the source.|
|kahE7X|Writing, then one byte changed at 4 MiB|Unmeasured|Unavailable|Whole image check rejected the volume before recovery admission. No cold boot.|
|LBmnNw|Existing recovering control|Single controller loss|Separate scenario|Three-slot cold restart and verified release passed in 31,926 ms from the first kill.|

Reap and service intervals start at the second SIGKILL in the new
scenarios. They include a forced minority interval before epoch three.
Both positive runs read the last durable record from a fresh guest,
synchronized a marker, verified new HTTP content, exited and passed
full disk comparison. Neither volatile execution nor TCP survived
the second crash. There is no host loss test. The verified write
is on a disposable copy. Verify persistence across lab teardown.

Earlier trials used a shared event file for two process clocks. Use
the final runs for separate timestamp streams. In 0aE5oC the original
eight records grew to 22 acknowledged and 23 complete records. The
cold guest read index 22 and verified its new write. That initial run
used ping. H4EAK1 and FKp6b1 added cold HTTP and recovered 20 and
eight records respectively. NL3yFV rejected the damaged volume.
All eight guardians removed scratch and recorded zero children left.
Private logs are under `_build/evidence/checkpoint-supervisor-<suffix>`.

Final `cargo test --offline -p xtask` passed 247 unit and two integration
tests. `make test-host policy-check` passed with optional remoteos-sdl
absent. The full OS gate was not rerun for these host controller changes.

### ARM volume restart across lab teardown, December 20

[Runbook and trust model](volume.md) · [Selected events and receipts](dec20/volume.jsonl)
· [Source and local log digests](dec20/volume.sha256)

Base 31e9b98079 with the indicated controller changes. Linux local
storage, QEMU 10.2.1 TCG virt-10.2 AArch64, Buildroot, saved seL4
source boot pair, one 64 MiB disk. Both generation-one producers
published before releasing recovered-3. Each subsequent boot started
in a fresh guardian after the preceding lab removed scratch.

|Producer and instance|Records|Restart observations|
|---|---:|---|
|hSTIQe writing, 18f32f3de4a467de|23|oCq8yY published generation two in 27,802 ms. MfA98A read it and published generation three in 28,504 ms.|
|EoWs3i commit, 18f32f46b6fd287b|7|wKYkri published generation two in 25,411 ms.|

These are complete restart scenario durations. Each guest verified
the cold marker, previous generation sector, record prefix and new
HTTP payload before syncing the next marker. Independent file checks
confirmed each manifest pin, predecessor and component digest. Direct
comparisons of successive disks matched everywhere outside the one
512-byte sector at 5 MiB. The writing producer preceded the restart
marker check refinement. The commit producer and all restarts used
the final source.

Tsldaw killed the publishing worker after sync and before rename.
The guardian reaped the switch. No generation two was visible. The
retry used generation one and produced files byte-identical to the
interrupted staging directory. A concurrent process 7NZUPL failed
on the lock. Ng8ZOP refused generation one's pin after publication.
Independent private copies failed before launch with a missing loader
(C2PkqS), linked loader (ZqtHKl), altered image (7wtmS8) or altered
disk (OmLVm8). All seven expected failures retain failed verdicts.
The staged duplicate and damaged test copies were removed after
verification. All twelve guardians reported scratch removal and zero
remaining children. Private logs use the full run names in the receipts
under `_build/evidence/`.

`cargo test --offline -p xtask` passed 249 unit and two integration
tests. `make test-host policy-check` passed with optional remoteos-sdl
absent. The full OS gate was not rerun for these host changes. M6–M8
remain partial. Further work covers
transfer and exclusive admission across separate storage roots.

### ARM v7 source storage fence, December 20

[Procedure and boundaries](volume.md#arm-v7-fenced-move) ·
[Receipts and ordered events](dec20/fenced-fp.jsonl) ·
[Source and local evidence hashes](dec20/fenced-fp.sha256).

Linux, QEMU AArch64 TCG and private local etcd. Both final transfers
matched all exported and read-back fields including 536870912 RAM
bytes by digest. The Buildroot shell, memory challenge, FP witness,
open HTTP exchange and writer continued. No HTTP retry was observed.
Receipt and dispatch use the existing suspension timing origin.
The writer interval includes sampling uncertainty and guest pacing.
Total includes building, booting and post-transfer checks.

|Trial|Dispatch ms|Application receipt ms|Visible write gap s|Frozen records → acknowledged total|Total s|
|---|---:|---:|---:|---:|---:|
|move|3411|5770|6.308–6.319|8 → 22|87.963|
|repeat, Make default|3409|6299|6.244–6.255|7 → 24|90.261|

Both rejected the retained NBD client and stale rotation. Both
rejected promotion with the ordinary source digest, then with the
tagged source fence but no receipt. Publication succeeded once.
Absent and final-mismatch verified the receiver then failed promotion
with the owner still staged. Final-before and final-after lost the
worker to SIGKILL on opposite sides of rotation. No negative trial
dispatched. Ordinary passed without NBD. Reboot passed the independent
cold transfer in 70.284 s after correcting an invalid outer timeout
option that prevented the initial invocation from starting.

The two base runs precede the patch at 9314a578b5. One, missing,
mismatch, before and after exercised the initial implementation before
persisting the NBD requirement in the source fence. The other eight
trials used the final source manifest. All 15 removed scratch with
zero children left. Full logs remain under local _build/evidence by ID.
Clean clone cargo test --offline -p xtask passed 260 unit and two
integration tests. make test-host policy-check passed with the optional
remoteos-sdl check skipped. No new kernel or target image change,
full OS gate or physical acceptance was claimed. Destination provider
enforcement remains open.

### ARM v7 destination storage enforcement, December 20–21

[Protocol and reproduction](volume.md#destination-provider-and-fault-cuts) ·
[Receipts and selected events](dec20/destination-fp.jsonl) ·
[Final source and local evidence hashes](dec20/destination-fp.sha256).

Single Linux host, QEMU AArch64 TCG, Buildroot, arm64-le-v7-el0,
512 MiB RAM and a 64 MiB disposable disk. Two separate nbdkit
providers, the lab controller and three etcd members share the host.
Dispatch and HTTP application receipt are measured from the existing
suspension origin. The overall guardian duration includes setup,
boot and post-transfer testing. Concurrent qualification runs share
CPU and I/O. These are observations, not an isolated benchmark.

#### Failure history

* The first host compile failed on a missing mutable binding. Fixed
  before launching any guest with the new path.
* Pilot and primary failed the original receiver write assertion.
  Both first wrote at 8392704. The assertion assumed 8388608.
  The replacement checks coverage for the actual range of records
  and the marker, including writeback crossing a page. Primary added
  direct monitor writes to the independent libnbd probes.
* Committed, granted and damaged and their final-prefixed reruns
  reached the requested fault before dispatch. The final-prefixed
  runs include the QEMU probes. Both kill points reported SIGKILL,
  and the modified disk failed its digest check. The providers logged
  no successful destination writes. Missing and mismatch reached
  receiver verification and failed the promotion transaction.
* Final-main and pressure passed with the original fixed sleep for
  writer shutdown. Ordinary and cold passed their separate controls.
  Repeat returned to the guest prompt without the requested writer
  marker. It cannot establish the final write count. The replacement
  polls for two further acknowledgments and checks the count against
  the recorded sequence. Early numeric loop labels wrapped in the
  echoed command and could be parsed as sequence data. Use alphabetic
  labels. The 40-second host deadline remains.
* Default stopped at invalid source cut before grant rotation.
  The ABI check combines several conditions. This evidence does not
  identify which failed. Keep that refusal and investigate.

Retry, load and raw all recorded an echoed line starting with
`4 5 6;` and failed the sequence parser. Success, stressed and
baseline used the corrected polling command and required explicit
counts. Baseline is the ordinary raw-file control. Pressure and
stressed use AOS_RECEIVER_IPC=1 and AOS_RECEIVER_PERIOD=seven.
Both native workloads progressed across the move. Stressed observed
at least 2000 complete rounds, 8000 malformed request denials and
2000 network refusals.

|Trial|Dispatch ms|Application ms|Visible write gap s|Records at cut → total|Guardian s|
|---|---:|---:|---:|---:|---:|
|final-main|3964|5438|5.922–5.933|7 → 23|102.169|
|pressure|7622|9916|9.911–9.922|8 → 22|118.577|
|success|4920|6123|6.996–7.007|7 → 22|113.928|
|stressed|4660|6047|6.833–6.844|7 → 20|116.054|
|baseline|3970|6133|6.224–6.236|7 → 24|95.116|
|confirmation|6271|7952|8.245–8.256|7 → 23|113.042|

The fenced functional passes matched export and readback including
RAM, CPU, interrupts, virtual timer state, devices and FP. They
preserved the split HTTP response and reported no HTTP retry. Both
ends denied the actual QEMU writes outside their grant. There is
no guarantee of uninterrupted service. The application target of
less than 5000 ms was missed.
Recovery across controller death before first dispatch remains open.

The final source manifest applies to success, baseline, stressed and
confirmation. The earlier failure cuts preceded the polling change,
which runs only after dispatch. Guardian records, provider logs and
serial captures are retained locally in _build/evidence by ID. The
clean final clone passed cargo test --offline -p xtask (262 unit
tests and two integration tests) and make test-host policy-check.
Optional remoteos-sdl was unavailable. This host-only change did not
run make gate or qualify physical hardware or cross-host fencing.

All 23 guardian receipts reported zero remaining children and
scratch removal. These include the failed development runs.

### ARM export refusal and bounded retry, December 21

[Runbook](volume.md#exercise-a-busy-arm-source) ·
[Trial receipts](dec21/preflight.jsonl) ·
[Source and raw evidence hashes](dec21/preflight.sha256).

On AArch64 virt under QEMU TCG, clean and ordinary both reported
block-busy twice without fault injection. The third attempts exported
the guest. Busy and pending held a real source NBD write. Both refused
three busy cuts. Busy accepted attempt four. Pending also refused an
ineligible FP context on attempt four and accepted attempt five.
The earlier December 20 invalid-cut message lacked the refusal field.
Its original cause remains unknown. This reproduces one failure mode
that previously had the same generic error.

|Trial|Held write|Dispatch ms|Application receipt ms|Source records → final|
|---|---|---:|---:|---:|
|clean|No|6879|8599|7 → 21|
|busy|Yes|9836|12101|8 → 24|
|ordinary|No|4986|6836|7 → 21|
|pending|Yes|6740|9370|8 → 23|

All four matched full v7 export and readback, retained the TCP
response without observed HTTP retry and rejected direct QEMU writes
outside the grants. Pending additionally verified that the exact
held provider request reached fdatasync for the source PID.
Loss and loss2 killed the controller after the first busy refusal,
before releasing the write. Neither committed or dispatched.
Cancel resumed through all 12 denied attempts, kept the receiver
off the switch and verified the original process and 16 records.
The v5 warm control passed import. The v6 relocated probe cancelled
after 12 attempts with 20 records on the surviving source.

#### Directory lock regression

A parallel Rust run failed bounded_header_and_persistent_admission
with EAGAIN on reopening a rejected directory. A duplicate descriptor
reproduced this behavior deterministically. The original run does
not identify which process held the lock. Explicitly unlock only
when refusing admission, before handing out a store. The regression
proves that a duplicate of a successfully issued store continues to
exclude another writer. The original test and new regression passed
in three consecutive runs of all 264 unit and two integration tests.

#### Two-provider timing trial

[Commands and timing definitions](receiver.md#fenced-v7-move-timing).
Both switches were set to the same value in each trial. SS and PS
use period seven and native IPC. Serial and parallel pairs ran in
distinct local trees alongside other tests. These shared-host samples
cannot isolate a causal effect on application latency.

|Trial|Stage ms|Frozen verification ms|Last stop bounds ms|Dispatch ms|HTTP ms|Minimum IPC rounds|
|---|---:|---:|---:|---:|---:|---:|
|serial|426.8|64.0|5486–5699|6328|8680|—|
|parallel|432.3|33.6|4606–4823|5141|7859|—|
|serial2|431.8|67.2|5472–5685|5968|7450|—|
|parallel2|398.2|35.8|4667–4884|5164|7531|—|
|ss1|516.9|62.4|4535–4750|5027|8758|1632|
|ps1|334.9|42.5|4610–4900|5184|6959|1552|
|ss2|498.2|60.6|4199–4488|4769|6175|1856|
|ps2|311.3|31.8|4148–4338|4724|6401|1872|

All eight verified the receiver and complete journal and reported
no HTTP retry. Each parallel verification finished sooner than its
serial counterpart. Stage and application time did not consistently
improve. No trial passed the strict five-second application gate.
Keep the default unchanged. Damage used parallel staging and verification,
then changed the disk after commit. It failed the attached disk check
before writer publication and dispatch.

The event timestamps put 1045–1252 ms between storage-revoked and
source-reaped (including 871–1053 ms for guest export), 1024–1556 ms between verified-before-activation
and dispatched and 1406–3731 ms between dispatched and application-receipt
(outward-rounded bounds over the eight comparisons). These intervals
include harness work and host scheduling. Even eliminating the entire
measured stage and frozen verification durations from each sample
would leave every application receipt above 5000 ms. Profile source
capture, authority handoff and response delivery separately before
changing defaults. Retain writer exclusion and receiver readbacks.

#### Final checks

The final held-write run verified 25 records and a 9561 ms application
receipt. The exhaustion repeat refused all 12 cuts and verified 16
source records without connecting the receiver. The separate cold
storage epoch control released the volume in a 70544 ms run. Of 21
supervised runs, 18 returned success and three failed as injected
(two controller kills and a corrupt destination). All reported zero
children left and scratch removed. Controller cleanup does not establish
recovery after loss of a physical machine.

[Build and regression log extracts](dec21/preflight.txt) identify the
base revision and tools. The gate used the same target header, VMM
and block implementation as the final tree. Its host snapshot predates
the final checkpoint.rs, epoch_provider.c, epoch/fenced.rs and volume.rs
edits. The final tree passed make test-host policy-check and the three
xtask repeats above. The optional remoteos-sdl binary was unavailable.
Held and exhaust exercised the final host changes. The eight timing
comparisons used the final staging and timing code. Earlier trials
were incremental, including initial busy, clean and loss runs before
the extra held-write assertion. The hash list identifies final
sources and local raw evidence under _build/evidence. The checked-in
JSONL contains selected events and receipts, not raw disk or RAM data.

Make gate exited zero with 25 AArch64, 10 x86-64 and 10 RISC-V
board passes, including the two-guest VNET routing and durable
reconciliation scenario on ARM. Some trust tests check only a loader
marker. These counts do not qualify physical boot, guest migration on
another ISA, or a production deployment. The separate long soak was
still running and uses earlier sources.

### ARM source RAM comparison, December 21

[Commands and trusted scratch](receiver.md#source-ram-backing-comparison) ·
[Selected receipts](dec21/backing.jsonl) · [Checksums](dec21/backing.sha256) ·
[Host tests](dec21/backing.txt).

These single-host AArch64 TCG trials used two real NBD providers,
parallel staging and parallel frozen-file verification. The initial
sequential file copy (file) took 1046 ms for RAM against 666 ms
for its anonymous control (qmp). Compare added a second, independent
QMP sweep. Damage altered the last byte of the output. These four
runs used an earlier implementation before overlapping readback.
The first pair used the default period, as confirmed from receiver
build commands. Only IPC-labelled rows and busy use period seven
with extra native IPC. All rows include the time for retries in the
dispatch and HTTP columns.

Pipe rows use the bounded readback worker, control rows use anonymous
QEMU RAM. Compare2 repeated the same-source comparison with the
worker. Both compare runs matched all 536870912 bytes by digest
against QMP. Their file capture times before the extra sweep were
897.262 and 676.435 ms respectively. Corrupt repeated the last-byte
fault with the worker. Both negative trials failed with source RAM
copy mismatch after source revocation and before staging, commit or
dispatch. No recovery from that failure is implied.

|Trial|Source RAM ms|Receiver RAM ms|Dispatch ms|HTTP ms|Final records|Minimum IPC rounds|
|---|---:|---:|---:|---:|---:|---:|
|busy|719|400|7875|10063|22|1840|
|compare|1298|387|4924|6754|22|—|
|compare2|1080|394|4838|7213|22|—|
|control|909|384|6368|11290|22|—|
|control2|778|381|4436|6957|22|—|
|controlipc|817|431|4842|6526|19|1696|
|controlipc2|744|382|4787|7537|20|1696|
|file|1046|380|5220|6424|20|—|
|pipe|801|382|5323|7682|22|—|
|pipe2|713|383|4177|5366|20|—|
|pipeipc|787|413|4858|6801|19|1632|
|pipeipc2|722|395|4295|6052|19|1728|
|qmp|666|414|4398|6769|21|—|

Across the four paired comparisons the worker path recorded 22–108 ms
less source RAM time. Application time rose in one loaded pair. No
receipt met the strict five-second goal. The trials shared a host with
other jobs, so neither paired deltas nor the 5366 ms best case are
service guarantees. Keep the monitor default.

All 13 successful runs matched export and readback, progressed beyond
the source journal count, acknowledged every final record, reported
no HTTP retry and denied direct QEMU writes at all three boundaries.
Busy also verified the held source write. All 15 reported scratch
removal and zero remaining children. The host suite and policy check
passed with remoteos-sdl skipped. Cargo passed 265 unit and two
integration tests. This change is confined to host qualification.
No new full OS gate, hardware or cross-host result is claimed.

### ARM controller loss after storage commit, December 21

[Scenario commands and clock definitions](volume.md#fenced-arm-controller-recovery) ·
[Receipts](dec21/recovery.jsonl) · [Hashes](dec21/recovery.sha256) ·
[Toolchain and host tests](dec21/recovery.txt).

On one Linux host, two surviving voters of the three-member etcd cluster and a supervisor
surrounded two successive AArch64 virt-10.2 QEMU TCG receivers.
The guest was the single-vCPU Buildroot v7 workload. No whole-board
stream was used. The failure injection pauses the controller before
the custodian observes its children and sends SIGKILL. This does
not test an unannounced crash, custodian failure or loss of a host.

The first six storage scenarios (unsuffixed committed, granted,
intent, dispatched, damage and missing) failed at unexpected child
exit. The existing reaper required SIGKILL from every child. The
new storage path records each wait status. On rerun nbdkit exited
with status zero after parent death. Both QEMU processes still had
to exit via SIGKILL. The older supervisor retains its original check.
All 18 receipts, including failed development runs, reported zero
children remaining and scratch removal.

The four successful replacements matched the complete v7 export
and receiver readback, resumed the guest process and journal, checked
a fresh HTTP response, rejected stale owner and slot revisions and
denied duplicate admission, writer and dispatch transactions.
The old connection was lost. Times below are milliseconds since the
kill request. Custody includes the provider rotation and NBD probes.
Release includes stopping the test workload. The last two runs by
revision (suffix 3) also checked that slot 3 was absent after release.

|Loss point|Custody|Dispatch|Fresh HTTP|Release|Source records|Final records|
|---|---:|---:|---:|---:|---:|---:|
|committed2|269|9581|26791|32345|7|19|
|committed3|265|9345|25328|31400|7|20|
|granted2|266|9775|26919|33007|8|22|
|granted3|264|9476|30780|36865|7|21|

Both intent and dispatched repeats refused retirement by quorum
and retained the original owner without admitting a replacement.
Missing2 rejected absent provider evidence. Damage2 rejected a
truncated sealed ram.bin. Neither reached replacement readiness.
Normal passed the fenced move with an HTTP receipt at 6287 ms,
still above the five-second target. Legacy passed the earlier
three-slot restore scenario. The final host test and policy check
passed with remoteos-sdl skipped. Cargo passed 266 unit and two
integration tests. No new target OS gate or physical trial was run.
Raw logs are local under _build/evidence. The checked-in extracts
distinguish worker and custodian clocks. Each starts separately.

### Unannounced controller loss, December 21

[Commands and clocks](volume.md#unannounced-controller-failure) ·
[Receipts](dec21/unannounced.jsonl) · [Checksums](dec21/unannounced.sha256) ·
[Host checks](dec21/unannounced.txt).

One Linux host ran AArch64 virt-10.2 TCG boards with the single-vCPU
Buildroot v7 workload and private NBD providers. The initial seven
unsuffixed trials failed before injection with unknown supervisor
children. The check incorrectly required all three voters to remain
alive. Cluster admission deliberately kills the elected leader and
checks the new term. The revised check compares the two surviving
member processes with the actual supervisor children outside the
registered controller tree. The preceding report now states the
surviving count correctly.

For the race trials the custodian checked staged ownership, pinned
four process identities and killed the controller without SIGSTOP.
Control used the earlier cooperative granted barrier. Suffix 2
identifies the first rerun of each scenario. Suffix 3 repeats
the initial randomized cases after tightening receipt validation.
The delay column measures microseconds from detecting the trigger
to requesting SIGKILL. Writer and intent refer to quorum decisions.
Published refers to the local writer file. Dispatch means the worker
logged execution. No dispatch log is insufficient evidence to retry.
HTTP is a fresh request verified in milliseconds from kill. Records
are the final verified journal length, including the retired disk
for the retirement trial.

|Trial|Delay µs|Writer|Published|Intent|Dispatch|HTTP ms|Records|
|---|---:|---|---|---|---|---:|---:|
|activate2|144077|Y|Y|Y|Y|refused|—|
|activate3|33995|Y|Y|Y|N|refused|—|
|control|—|Y|Y|N|N|30258|22|
|dispatch2|87616|Y|Y|Y|N|refused|—|
|dispatch3|26684|Y|Y|Y|N|refused|—|
|lostdispatch2|6|Y|Y|Y|N|refused|—|
|lostwrite2|5|Y|N|N|N|32558|22|
|publish2|33758|Y|Y|N|N|31268|24|
|publish3|37003|Y|Y|N|N|30535|23|
|retire2|3612|Y|Y|Y|Y|refused|22|
|writer2|1329|N|N|N|N|29229|20|
|writer3|40177|Y|N|N|N|28544|21|

Five of 11 unannounced kills admitted exactly one replacement.
Each passed RAM and device readback, a new HTTP connection, journal
progress, revocation and slot release. Six denied replay. Lostwrite2
and lostdispatch2 saw successful etcdctl output without a recorded
controller acknowledgment. Lostwrite2 recovered without a published
writer. Lostdispatch2 retained the committed owner. Dispatch3 also
lacked the dispatch acknowledgment. Retire2 verified the original
writer's final 22 records against seven at the cut. All 19 guardians
reported scratch removal and zero remaining children, including
the seven failed registration attempts. These results depend on the
surviving custodian and quorum on one machine. They do not measure
planned migration downtime or demonstrate physical host fencing.

During development root_must_be_private_and_lock_exclusive failed
with EAGAIN on a parallel run. A duplicated descriptor can keep a
directory locked after its original is closed. The actual holder
during that failure was not identified. The test now explicitly
checks exclusion with a duplicate and waits up to one second for
post-close contention only. Production locking is unchanged. Five
consecutive runs of cargo test --offline -p xtask passed 268 unit
and two integration tests each. Make test-host policy-check passed
with optional remoteos-sdl skipped. No new target OS gate was run.

### ARM v7 sequential controller and custodian loss, December 21

[Commands and acceptance](volume.md#sequential-arm-process-failures),
[events and results](dec21/dual.jsonl), [versions and host tests](dec21/dual.txt),
[hashes including private local evidence](dec21/dual.sha256).
The version refers to the checkpoint format. The guest is AArch64
Buildroot Linux, 512 MiB RAM, with a 64 MiB private volume. The Linux
observer, both controllers, QEMU boards, switch, NBD providers and
three-member etcd lab ran on one machine. Two voters remained after
the leader fault. The worker and custodian died in sequence by SIGKILL.

|Trial|Observed decision|First fresh HTTP ms|Through release and checks ms|Journal|
|---|---|---:|---:|---|
|before2|Observer committed retirement and recovered|29731|35881|7 to 21|
|reply2|Recovered after missing custodian receipt|33129|38667|7 to 22|
|retired2|Fenced the spare before admission and recovered|37274|43116|7 to 21|
|admitted2|Retired epoch 3 before grant|—|—|7 unchanged|
|writer2|Retired published writer|—|—|7 unchanged|
|intent2|Activation recorded, replay refused|—|—|7 unchanged|
|write2|First observed durable write, replay refused|—|—|7 to 8|

Timers start at the original controller kill. Each successful recovery
used a new connection. The four refusals leave the slot occupied until
lab teardown. They demonstrate no service recovery. All seven receipts
show cleanup with zero remaining children. The single-controller
granted regression also passed. These are individual samples during
parallel execution in separate development trees. The final tree
image hashes differ. Each restore checks its own image and seal. No
byte-reproducibility or migration downtime claim follows.

The first reply attempt failed because the custodian had already
recorded the response. The failed receipt is retained as reply.
The same trigger passed on rerun. Six earlier development runs passed
before the final journal reconstruction and quorum classification
checks. They are excluded from the table. A scratch build initially
omitted the handoff module update and policy-check later found a
formatting difference. Both were corrected. Five offline xtask runs
passed 269 unit and two integration tests each. Make test-host and
policy-check passed with the optional remoteos-sdl binary unavailable.
No new make gate, target code change or formal assurance is claimed.

The [offline disk rehearsal](dec21/rehearse-0QUgaG.json) reran the
[transported example](runbook.md#pc99-service-diagnostic). Both
compressed files matched their published checksums. Full disk,
partition and FAT checks passed on the 8,000,000,000 byte PC99 and
16,000,000,000 byte Pi files. PC99 IPC and the display marker ran
under EPYC-Rome-v2 TCG. The ARM virt reader checked the Pi payload
without executing it. No cluster installation or physical write occurred.

### Scoped ARM recovery credentials, December 21

Repeated the [seven sequential kill points](volume.md#roles-during-sequential-loss)
and the granted single-controller regression with the revised Linux
harness. All eight final runs passed. The [selected events](dec21/dualroles.jsonl)
identify each instance and cut. Check the [versions and test output](dec21/dualroles.txt)
and [source and artifact checksums](dec21/dualroles.sha256) together.
Raw logs are local under _build/evidence. The scratch checkouts had
identical changed sources and individually built, distinct ARM images.

Each dual run recorded 21 observer-side permission denials, including
revoked-owner replay for both clients. Both worker processes also
received permission denied on a direct slots/4 mutation and on ten
private key opens apiece. None found an inherited descriptor pointing
into the private quorum directory. In each of the last four cases the
observer verified the custodian's peer identity, denied stale admission,
granted once and refused the duplicate. The observer and initial
controller remain privileged as described in the [audit](audit.md).

|Second process loss|Fresh HTTP ms|Through release and checks ms|Outcome|
|---|---:|---:|---|
|Before retirement|33925|40269|Recovered|
|After successful etcd response without worker receipt|29850|35695|Recovered|
|After retirement and spare readback|37988|44105|Recovered|
|After admission, writer publication or activation intent|—|—|Three retries refused, journal unchanged at 7 records|
|First durable write|—|—|Retry refused, 7 to 8 records|

Times start at first process loss. Recovered service used a fresh
connection. Every guardian reported scratch removal and zero remaining
children. This is single-host QEMU recovery with a surviving observer
and two live voters. No physical host, network partition or live
migration result is implied.

The first integration build failed on an overlapping Rust borrow.
Moving the instance borrow after delegation fixed it. Development runs
before final peer checking are excluded. Five offline xtask runs passed
271 unit and two integration tests each. Make test-host and policy-check
passed with the optional remoteos-sdl test skipped for lack of a binary.
The target OS was unchanged and make gate was not rerun.

### Read-only initial ARM placement, December 21

The [placement protocol](volume.md#initial-controller-placement)
ran on one x86-64 Linux host, QEMU AArch64 virt, AArch64 Buildroot,
checkpoint format v7, 512 MiB guest RAM and a private 64 MiB volume.
Two etcd voters survived the leader fault. The observer and both
workers used the scoped identities. The observer built the source and
receiver in each disposable checkout. The [source and log hashes](dec21/placement.sha256)
include private local files. The [selected events](dec21/placement.jsonl)
and [tool versions, images and tests](dec21/placement.txt) travel
with the repository. Each checkout had matching changed sources.
Image digests differed between checkouts.

All seven sequential SIGKILL scenarios passed. All 28 initial placement
operations closed the first connection after the quorum decision.
Each reconnected, denied a stale query, verified status by an atomic
transaction and rejected replay. The busy slot and cooldown tests ran
in the observer. Both live workers in every trial obtained explicit
etcd denials on seven puts each (98 in total). Each reported denial on
write-open of four protected files and ten key read attempts.
The SIGURG probe to the observer returned EPERM. The filter checks
covered unshare, setns and clone3 fallback. Ordinary child creation
and QEMU threads worked. The namespace flag mask on legacy clone was
not independently fault-injected.

|Second kill|Fresh HTTP ms|Through release and checks ms|Observed outcome|
|---|---:|---:|---|
|Before retirement|27678|33534|Recovered|
|Retirement reply lost|32331|38164|Recovered|
|After retirement and new disk readback|45759|51600|Recovered|
|After admission, writer publication or activation intent|—|—|Three refusals, disk unchanged|
|First durable write|—|—|Refused replay, journal advanced from 8 to 9|

Times start at the first process loss and include new connection
establishment. These parallel single samples measure local recovery.
There is no physical host or live migration result. All seven guardians
removed scratch and reported zero children remaining. Four earlier
development runs passed before the complete confinement checks and
are excluded from the table.

The original single-controller granted regression also passed with
fresh HTTP at 34113 ms and release checks at 40463 ms. Five offline
xtask runs each passed 272 unit and two integration tests. Make
test-host and policy-check passed. The optional remoteos-sdl test
skipped because its external binary was absent. Target OS sources
were unchanged. No new make gate or physical run is claimed.

## Observer-mediated recovery

Reproduce with
[the dual trial commands](volume.md#sequential-arm-process-failures)
and the [forced cancellation](volume.md#cancellation-before-the-source-fence). See the [trial extracts](dec21/recoveryauth.jsonl),
[versions and host checks](dec21/recoveryauth.txt) and
[digests](dec21/recoveryauth.sha256). Full local receipts are under
_build/evidence by ID. Source hashes identify the qualification overlay
on separate scratch checkouts. Image hashes describe the final local
build in each trial, recorded before reusing its workspace.

The pilot dual-before run (checkpoint-supervisor-zg4koK) exhausted
all twelve export attempts before either controller was killed.
The read-only initial identity could no longer cancel its standby
directly. The failed etcd transaction returned permission denied.
After moving cancellation and release into the observer, dual-cancel
forced twelve deferrals with a real outstanding write, verified the
source and write, revoked storage and released the reservation. The
original fault now has its own successful rerun (before2).

One Linux host ran concurrent, independent QEMU AArch64 virt trials
with seL4, a Buildroot guest, NBD storage and a local etcd quorum.
Each time below is one observation from initial controller loss.
The HTTP probe opened a fresh connection. The interval includes
recovery work and does not measure a live migration pause.

|Second failure before admission|Fresh HTTP ms|Recovery through release ms|
|---|---:|---:|
|Before retirement|33980|40643|
|After retirement, reply withheld|30368|36182|
|During early storage readback|43830|49439|

All three restored the export, checked disk readback and extended
the guest journal. Neither quorum role allowed direct writes.

All six failures at or after admission retained ownership and denied
retry. With either the writer or activation reply withheld, no
custodian dispatch receipt appeared and the disk was unchanged. In
the post-write case, the journal advanced and reconstruction matched.
The nine dual-loss trials and forced cancellation recorded 190
denials of direct key writes. The single-controller granted regression
returned fresh HTTP at 31176 ms and released at 37065 ms. All eleven
final runs and the failed pilot left zero children and removed scratch.

Five offline xtask runs each passed 273 unit and two integration
tests. Make test-host and policy-check passed with the optional
remoteos-sdl binary absent. Host qualification changes only. No new
make gate, physical boot, remote quorum, continuous network session
or independent fencing result is claimed.

## Two supervised emulator nodes

See the
[runbook](runbook.md#two-supervised-emulator-nodes),
[authority model](roles.md#membership-across-pc99-and-arm-virt-restarts),
[event extracts](dec21/nodes.jsonl), [input pins and versions](dec21/nodes.txt)
and [local receipt digests](dec21/nodes.sha256). Raw logs live under
_build/evidence by run ID. Separate local scratch trees received the
same qualification files. The PC99 disk uses the EPYC-Rome-v2 TCG
model and port tap with no guest UART. Its QEMU log warns about
unsupported CPU features. The ARM virt board uses the native loader
and Cortex-A57. The host runs three mTLS etcd voters on loopback.

|Run|Elapsed ms|Pause record after timeout|QMP dispatch on timeout|
|---|---:|---|---|
|cluster-nodes-8OAnkt|33093|Committed|None|
|cluster-nodes-BH5jqi|35548|Committed|None|
|cluster-nodes-56oANf|33067|Committed|None|

All three observed PC99 IPC endpoint removal and the native ARM ring
self-check across five boots per run including a duplicate PC99.
Each refused six prohibited store operations and the duplicate join.
The elected leader died, term 2 advanced to 3 and another voter was
suspended during a pause decision. The server timed out in each
run. The decision was present after the voter resumed. The controller
withheld delivery and checked the running monitors and active states.
Each original emulator then died by SIGKILL in turn. Both rejoined
with stable certificate fingerprints and fresh boot tokens. In each
run two authorized pauses reached QMP paused and resumed. One clone,
two stale and two replayed commands were refused. All runs cleaned up.

Development run cluster-nodes-cAlepV failed because the harness
recognized only client deadline errors. The corrected check accepts
the terminal server timeout too. The separate negative test
cluster-nodes-iCtNHf overwrote the first four bytes of a private
copy of arm/agentos.img with BAD! after copying the pair inputs.
PC99 joined. The ARM snapshot failed its digest check before launch.
Both failure receipts report zero surviving children and scratch removal.

The installed disk rehearsal rehearse-jjFt0v passed with the updated
PC99 launch path and Pi payload readback. The initial host formatting
check failed on the widened IPC disk constant. After rustfmt,
make test-host policy-check passed with the optional remoteos-sdl
binary missing. Offline xtask passed 274 unit and two integration
tests. This host-only change makes no new target gate or verification
claim. The two boards run on one machine. Data-plane continuity,
independent host authentication, Pi execution and Ryzen compatibility
remain open. Remaining work includes gateway
isolation and in-system progress.

## Confined gateway results


[Reproduction](runbook.md#exercise-gateway-failures),
[trust model](roles.md#confined-per-board-gateways),
[events](dec21/gateways.jsonl), [commands and versions](dec21/gateways.txt)
and [checksums](dec21/gateways.sha256). Receipts are local under
_build/evidence by ID. Independent scratch checkouts used the same
qualification source overlay, IPC PC99 and native ARM virt inputs
as the two supervised emulator node lab.

|Run|Total ms|Gateway deaths before receipt|Successful replacement pauses|
|---|---:|---:|---:|
|cluster-gateways-R7B3Pn|21970|2|2|
|cluster-gateways-2fstZY|21413|2|2|
|cluster-gateways-K1icFz|20777|2|2|

Each run used four gateway processes. Each verified inherited socket
ownership, denial of six key opens, denial of new Unix connections,
UDP and a second voter port, and two denied quorum mutations.
The separate ARM and PC99 gateways died after QMP confirmed stop
but before returning success. Both cuts left the emulator alive.
The supervisor fenced the process and revoked the old grant. With
the replacement's public token the old client could neither propose
nor read the permit. Each new gateway completed one pause, resumed
and refused replay. Two PC99 boots per run exercised the IPC service.
ARM returned an empty guest list at both gateways' startup, after the
first PC99 gateway died and after ARM resumed. These are fresh CC
requests. No guest ran in this trial. PC99 peer survival between
boots is a monitor check only.

The initial socket filter also blocked anonymous socket pairs.
The first gateway failed with EPERM and the controller saw EOF in
cluster-gateways-1Z4Res. Allowing local pairs restored child launch
while fresh Unix stream connection probes still returned EPERM.
The original membership trial cluster-nodes-qRttD0 and the storage
cancellation regression checkpoint-supervisor-AiQR0Q passed.
All six retained runs including the failure left no children and
removed scratch. Offline xtask passed 274 unit and two integration
tests. Make test-host policy-check passed with remoteos-sdl skipped
because the external binary was absent. No new target gate, physical
cluster, formal assurance or live migration result is claimed.
Guest placement requires separate qualification.

## Guest placement through a gateway

See
[reproduction](runbook.md#place-a-managed-arm-guest),
[authority](roles.md#managed-buildroot-admission),
[trial events](dec21/guestjobs.jsonl), [input hashes and toolchain](dec21/guestjobs.txt)
and [local receipt digests](dec21/guestjobs.sha256).
Three parallel Linux scratch trees ran QEMU TCG PC99 and ARM virt
with three local mTLS voters. Times cover build, both launches and
teardown. Guest uptime samples bracket suspend, resume and the
second integrity command. They are not pause measurements.

|Trial|Elapsed ms|Guest uptime before and after, s|
|---|---:|---|
|cluster-guest-YZpuZY|73182|13.73 to 15.96|
|cluster-guest-H6o2F5|73835|13.99 to 16.10|
|cluster-guest-DD3wio|75628|13.95 to 16.10|

Each of six two-client races returned one winner. Only ARM admitted
Buildroot. An unissued reservation could be cancelled. The same
operation failed after permit issue. Each first gateway died before
acknowledgement after Linux produced a proof. Overlap was refused
while QEMU survived. The supervisor fenced the board and retired
the slot. The replacement refused its predecessor's permit and
started a new job. Each second guest completed CC suspend, resume
and destroy, with three subsequent stale-handle denials. PC99 still
answered a supervisor probe and completed its own pause and resume.

The guest reported 485596 KiB usable memory against the 512 MiB
profile. Handle 1 and shell PID 136 repeated across boots. Each
workload wrote its own 32-byte ID and 1048576 zero bytes in /tmp.
An independent host sha256sum matched the guest reports for all
six jobs. Each replacement preserved its file and advanced uptime
across suspension. No disk durability, remote placement or migration
claim follows.

The original cluster-nodes-PvSZuW and cluster-gateways-S1Aldf
regressions passed. All five receipts recorded cleanup with zero
remaining children. Offline xtask passed 275 unit and two integration
tests. Make test-host policy-check passed with the optional
remoteos-sdl executable absent. The [full gate](dec21/guestjobs-gate.txt) on c85d590355 exited zero with 25 ARM virt, 10 generic x86 and 10 RISC-V passes, including two-guest VNET. Later I/O and cold replacement harness changes were tested separately.

### Managed ARM guest I/O on 21 December

[Events](dec21/jobio.jsonl) · [Versions and tests](dec21/jobio.txt) ·
[Source and local receipt hashes](dec21/jobio.sha256)

Three Linux TCG trials passed in 64.895, 61.038 and 62.121 seconds
including builds and setup. Each lost the first gateway during a
32 KiB HTTP response. The replacement guest on a new disk completed
its own download, with the last 16 KiB sent 66–69 ms after suspension
acknowledgement. These are controller event intervals. No migration
pause was measured. The original guest connection did not survive
board loss. Host sha256sum independently reconstructed the six full
disk hashes from job IDs, recorded response digests and zero padding.
A seventh disk matched in the fault run. Corrupting byte 67108863 of
the eighth after board exit caused the expected failure in chunk 1023.
The final quorum transaction confirmed retained ownership, no permit,
no release and no published digest for the damaged job.

Plain guest placement, gateways and membership passed again. All
seven runs removed scratch and left zero children. Offline xtask
passed 275 unit and two integration tests. Make test-host and policy-check
passed with remoteos-sdl skipped. This host harness exercises an
instrumented Buildroot workload on ARM virt with a PC99 IPC peer.
It supplies no physical DMA or multi-host storage evidence.

### Cold data recovery after gateway loss on 21 December

[Transactions and receipts](dec21/jobrestore.jsonl) ·
[Toolchain and tests](dec21/jobrestore.txt) ·
[Implementation and local evidence hashes](dec21/jobrestore.sha256)

Three runs took 63.280, 65.500 and 63.639 seconds end to end.
The new 64 MiB copy was synced and verified 125.112, 115.090 and
137.112 ms after the original release transaction returned. From that
release to suspension of the cold replacement after its first new
write took 21.596, 23.186 and 22.111 seconds. These controller times
include board startup, authorization, guest boot and application work.
They exclude the earlier detection and fencing interval.

All three runs denied a wrong digest and duplicate attachment. Host
sha256sum matched the guest's inherited sector and both full disk
images in each run. The original remained unchanged. The replacement
used a fresh shell, temporary file and HTTP request. No memory or
network session moved. The source fault failed with source digest
mismatch before a second board launched. The destination fault failed
in chunk 1023 and verified the retained slot. Both had zero children
and removed scratch. Fresh I/O and plain placement passed. Offline
xtask passed 275 unit and two integration tests. Make test-host
and policy-check passed with the optional remoteos-sdl binary absent.

Rehearsal D28U90 against the ZkqGSY compressed disks passed in 30.432 s.
The x86 USB diagnostic reached its IPC marker. ARM virt firmware read
and hashed the Pi payload without executing it. Neither archive installs
the managed guest or cluster controller. No physical media was written.

### Independent transfer and large archive repeat on 21 December

[Receipts and phases](dec21/transfer-repeat.jsonl) ·
[Versions and guest log excerpt](dec21/transfer-repeat.txt) ·
[Hashes](dec21/transfer-repeat.sha256) ·
[Commands](runbook.md#repeat-the-large-archive-and-arm-transfer-checks)

The Intel VMX control FOKXPk passed in 29.306 s. Linux executed
the userspace fixture in a padded 228806140-byte initramfs with
1024 MiB guest RAM, exercised block and network I/O and verified
teardown and zeroed pool reuse. This does not qualify a stock archive
of that size, AMD SVM or a Windows installation.

Separate ARM virt TCG boards imported the per-guest v7 state of one
instrumented Buildroot guest with storage fencing on the same Linux
host. The compared receipts cover 512 MiB of RAM, integer and FP
state, devices, virtual counter and interrupts. The manifest alone
remains marked restorable=false. Import requires the qualified
receiver protocol. The controller holds back the HTTP response.
The final stop bounds cover the last successful cut. Dispatch and
application times include earlier attempts. The journal gap measures
host visibility between consecutive records across ownership change.

|Trial|Final stop bounds (s)|Dispatch (s)|Application (s)|Journal gap (s)|
|---|---:|---:|---:|---:|
|Ordinary concurrent|3.588–3.801|4.083|5.371|6.246–6.257|
|Held write concurrent|3.585–3.878|6.199|7.918|6.646–6.658|
|Ordinary repeat|3.493–3.684|3.856|6.038|6.813–6.824|

The first two trials ran alongside the mismatch test and full gate.
The repeat ran after those tests exited. Host load was uncontrolled.
All three missed the five-second application target. The busy case
also missed dispatch. The interval from dispatch to application
receipt ranged from 1.287 to 2.182 seconds. Keep timing qualification
open.

All three had matching export and readback, continued the original
HTTP request without observed retry, verified 23, 23 and 24 journal
records respectively, revoked the destination writer and released
ownership. The held write caused a block-busy refusal before a later
cut succeeded. The mismatched storage receipt failed at txn-13 with
staged-1 still owning the instance and no commit or dispatch. All
four guardian receipts report scratch removed and zero children.
This experiment provides no cross-host or cross-ISA guarantee.

### Receiver period comparison on 21 December

[Reproduction](receiver.md#receiver-vmm-and-guest-period-comparison) ·
[Evidence](dec21/cadence.jsonl) · [Host tests](dec21/cadence.txt) ·
[Hashes](dec21/cadence.sha256)

|Trial|Profile|Dispatch ms|HTTP µs|IPC rounds minimum|Journal records|
|---|---|---:|---:|---:|---:|
|pilot|seven-vcpu|3440|5609426|—|20|
|control|seven|3856|5326235|—|19|
|ipc|seven-vcpu|3683|6030815|2240|20|
|baseipc|seven|3926|5515440|1760|21|
|busy|seven-vcpu|5224|7693672|2192|21|
|back|seven|3839|6193163|—|19|

Every application receipt missed five seconds. Keep the default.
Shorter periods coincided with earlier dispatch but later callbacks
in the two pairs. Concurrent work and low sample counts prevent causal
attribution. All six matched the full receiver state, finished the
HTTP request without retry and released after revocation. The separate
damaged disk failed after commit without granting a writer. The back
trial reused the pilot build tree. Both root and manager recompiled
without the flag. The seven-service marker set remained intact.
All seven guardians removed scratch and left zero children.

### Fenced ARM v7 pre-copy on 21 December

[Procedure](receiver.md#fenced-arm-v7-pre-copy) ·
[Trials](dec21/precopy7.jsonl) · [Tools](dec21/precopy7.txt) ·
[Hashes](dec21/precopy7.sha256)

NCorsu seeded 131072 pages. The running refresh wrote 243 and the
final stopped pass wrote 449. Disk updates sent 1, 3 and 8 sectors.
The source journal advanced from 5 to 7 during the RAM copies.
The receiver matched the original 512 MiB and state digests and
verified all 26 records without an HTTP retry. Dispatch took 4389 ms
and application receipt 7649683 µs. The latter missed five seconds.

4bG7mw rejected the altered seed before final suspension, cancelled
the replica and verified the source with 18 records. PyE48k rejected
the mismatched storage receipt without promotion. The original v5
cRwVBa passed with 19 records. Busy trial 8a9d77 failed after twelve
attempts. Attempts 5–12 still had one occupied interrupt list register
and the VMM refused the FP context. The source resumed, verified its
FP witness and revoked storage after exit. No dispatch occurred. The
trial did not explicitly confirm replica cancellation on exhaustion.
All five guardian receipts recorded zero remaining children.

### RAM refresh limits and cancellation

[Reproduction](receiver.md#bound-the-v7-refresh) · [Events](dec21/refresh.jsonl) ·
[Toolchain](dec21/refresh.txt) · [Hashes](dec21/refresh.sha256)

The initial normal, busy and limit trials used the
[earlier implementation](dec21/refresh-initial.sha256). They measured
6812680 and 8839652 µs to the application for the first two cases.
The third stopped before writing page two and verified the original
17 records. The earlier exhausted trial prompted explicit cancellation
of the replica even after a successful refresh.

With that fix the one-page cap again refused page two with no
suspension attempt and 17 records on the original guest. Busy-cancel
recorded 12 block refusals and 18 records. Damaging the seed also
cancelled, with 20 records. All three confirmed that the separate
receiver stopped unsealed. The mismatched receipt denied promotion
with staged-1 still the owner. The 16384-page repeat completed with
28 records, dispatch 4002 ms and application 5841689 µs. The busy
retry with native pressure verified 24 records, at least 1776 IPC
rounds, dispatch 6772 ms and application 8536568 µs. The v5 control
verified 19 records and missed the application limit by 4579 µs.
All ten guardian receipts recorded zero children and scratch removal.
The final host run passed 276 xtask unit tests, two integration tests,
test-host and policy-check with remoteos-sdl absent.

### FP workload active during RAM pre-copy

[Procedure](receiver.md#validate-the-online-fp-workload) ·
[Receipts](dec21/onlinefp.jsonl) · [Tools](dec21/onlinefp.txt) ·
[Hashes](dec21/onlinefp.sha256)

Moving FP startup before the seed removes a guest setup step between
the last online pass and the final cut. The guest process identity and
start ticks were checked at completion. The two page counts below
exclude the 131072-page seed. All transfers read the full RAM on every
pass. Fewer destination writes do not imply less QMP traffic.

|Case|Refresh / frozen pages|Dispatch ms|Application µs|Journal records|
|---|---:|---:|---:|---:|
|Default v7|231 / 234|4040|5749584|26|
|Seven services, 16384-page limit|251 / 63|3851|5233927|22|
|Busy, seven services, native IPC|268 / 209|6618|8774344|23|
|Original v5 control|241 / 136|2708|4272075|19|

All four moved with exact readback, no observed HTTP retry and
verified release. Only the v5 control met the application deadline.
The busy run completed at least 1968 native IPC rounds. The one-page
limit, 12 forced busy refusals and altered RAM cancelled with 17, 16
and 15 verified source records respectively. Each retained the FP
witness and cancelled the replica. A mismatched storage receipt stopped
promotion. A zero page budget and a conflicting rejection mode both
failed before replication but took 39434 and 39687 ms because the
controller had already booted a source. All ten runs cleaned up.

### Full regression gate and interim soak

The [full gate](dec21/cadence-gate.txt) at 1e1ed08e2f exited zero
with 25 ARM virt, 10 generic x86 and 10 RISC-V board passes, including
71 two-guest VNET challenges. The optional remoteos-sdl binary was
absent. The dedicated receiver tests exercise the opt-in profile.
Subsequent host-side pre-copy changes ran separate tests.

For the separate 24-hour soak, [cycles 0 through 46](dec21/soak-interim.jsonl)
each had a mixed native NIC and Linux guest pass, then a successful
volatile whole-board handoff with advancing guest uptime. Host
stop-to-running times ranged from 1645 to 1734 ms with a median of
1668 ms. This is an interim sample from soak-kdItZg on the
[earlier source](dec20/soak-source.sha256), checked against the
running checkout. It does not cover per-guest pre-copy, current
release readiness or completion of the soak.

### Pre-copy admission before board startup

[Receipts](dec21/earlyplan.jsonl) · [Host tests](dec21/earlyplan.txt) ·
[Source and artifact hashes](dec21/earlyplan.sha256)

The same zero and conflicting budgets now fail in 31 and 34 ms
respectively from scenario start. Both event logs contain only the
source record. These intervals exclude Make and Cargo startup.
The one-page case cancelled before the second changed page with
18 source records. The 16384-page case wrote 228 refresh pages and
31 frozen pages. Its last stop was bounded by 4.017–4.230 s. Dispatch
took 4229 ms, application receipt 7042255 µs and the observed gap
between journal writes was 7.342–7.353 s. All 23 records survived.
The ordinary fenced control verified 24 records with 5182 ms to
dispatch and 7637245 µs to application receipt. Both retained the
HTTP request and matched the entire state readback. These shared-host
trials miss the five-second application target. Neither establishes
a performance advantage. All five trials cleaned up. Offline xtask
passed 276 unit tests and two integration tests. Make test-host and
policy-check passed with the optional remoteos-sdl check skipped.

### PC99 revocation diagnostic and ARM pair

[Procedure](runbook.md#pc99-revocation-diagnostic) ·
[Media digests](dec21/pair-WY3OjN.sha256) ·
[Trace excerpts and scanout hashes](dec21/pc99-denials.txt) ·
[Trials including failures](dec21/pc99-trials.jsonl) ·
[Source hashes](dec21/pc99-source.sha256)

On 2026-12-21 two Linux scratch builds, pair-3ZXPKd and pair-WY3OjN,
produced matching checksums for all three diagnostic files. Build base
2d2567ed88 with the recorded changes was reconstructed over 286709131b
in the local test trees. The scratch Git revision alone cannot identify
this source. Signed ELFs include debug data, so the earlier service and
foundation disks retain separate disk and partition pins. Both original
profiles passed QEMU boot tests. The first revocation pilot reached the
kernel fault check but failed the old 16-bar oracle. The new mode
requires a separate pattern. Two early pair attempts failed while
building U-Boot because the assembler could not load its arm64 binutils
libraries. The reruns used the matching libbfd and libopcodes from the
cross-toolchain package directory in LD_LIBRARY_PATH.

On Q35 TCG the optical and IDE debug traces each show six starts,
128 checked service replies, the client's failed retry report,
a badged unmapped write fault checked by root, suspension and endpoint
removal. The USB run with no UART or debug port first showed 32 bars
at 1833 ms from launch. This is one host-side observation including
firmware and polling. Retaining the service slot and changing the write
address each caused a different rejection before boot completion. Both
negative screenshots lacked the success pattern. The damaged signed
bundle failed before the first PD started. See the [TCB](../TCB.md#pc99-revocation-diagnostic)
for the distinction between a client report and kernel fault delivery.

The [provisioning receipt](dec21/provision-ipF8pF.json) covers
8,000,000,000 and 16,000,000,000 byte regular files. The
[first archival rehearsal](dec21/rehearse-wQ5qst.json) matched both
whole disks and verified the Pi FAT payload using virt U-Boot. The
first transferred copy of the pair lacked arm/virtboot.bin. The old
media rehearsal failed after both disk checks. We copied the reader
from pair-WY3OjN and verified its pinned digest. Selecting the service
profile for a revocation archive was rejected. No physical media were
written. The standalone Pi image still targets rpi5b_2gb. It contains
no host cluster controller. The ARM virt runs do not execute that Pi
payload. Upstream [Pi 5](https://docs.sel4.systems/Hardware/Rpi5.html)
and [PC99 x64](https://docs.sel4.systems/Hardware/X64.html) platform
notes were checked again on December 21. The HP and Pi remain unqualified.

In the supervised lab the new PC99 boot was admitted alongside a
separate native ARM virt board. Five starts included a refused clone,
two replacements and leader and minority failures. The gateway trials
kept credentials and QMP on the host. Managed Buildroot execution passed
creation, interruption, restart, HTTP and block tests. With source
damage the controller staged loader files but stopped before a second
ARM boot. With destination damage it reported chunk 1023 and retained
the second slot. The successful recovery copied disk state into a fresh
guest. No running x86 guest was transferred to ARM.

The [cluster and readback receipts](dec21/pc99-cluster.jsonl) include
the successful rehearsal using only the transferred pair and archives.
The old compressed media also passed after the reader was restored.
The service-only rebuild and original archived service inputs each
passed their separate five-boot membership run.

The [ARM v7 migration regression](dec21/pc99-transfer.jsonl) used
separate ARM virt machines and an instrumented Linux workload.
Run `make qualification-checkpoint-fp-precopy AOS_FP_MAX_REFRESH_PAGES=16384`
twice and repeat with 1 using the [receiver setup](receiver.md). The
one-page cap cancelled before final suspension with 18 source records
and the original writer alive. Both transfers at 16384 matched all
exported and read-back fields including 512 MiB RAM digests, continued
the HTTP exchange without observed retry and retained all 24 journal
records. The table gives host observations in seconds. Stop and write
gap intervals are rounded outward.

|Run|Final stop bounds|Dispatch|Application receipt|Visible journal gap|
|---|---:|---:|---:|---:|
|uuOjR2|3.583–3.797|3.797|4.726|6.930–6.941|
|PbKOYi|3.696–3.985|3.985|6.446|6.164–6.175|

One application receipt missed the 5 s target. Both journal gaps
exceeded 6 s. Dispatch alone understates disruption. This is a
same-ISA lab result under concurrent tests. It establishes neither
uninterrupted execution nor unmodified production guest compatibility.

[Regression evidence](dec21/pc99-gate.txt) covers 25 ARM, 10 x86
and 10 RISC-V board passes in make gate, including 71 two-guest VNET
checks. Its target sources match this change. The gate started before
the final host-only changes to media, mod, provision and quorum/membership
under xtask/src/qualification. Separate final harness runs covered
the new pair, cluster, archive rehearsal, 277 xtask unit tests, two
integration tests, make test-host and policy-check. The optional
remoteos-sdl binary was absent. Formatting passed for changed Rust
files. Cargo fmt --all --check failed on unrelated existing differences
including libs/rust-pd/src/ipc.rs. The earlier soak is separate.

### PC99 survivor and portable media

[Procedure](runbook.md#pc99-survivor-and-portable-kit) ·
[Root traces and screen hashes](dec21/survivor-serial.txt) ·
[Trial index](dec21/survivor-trials.jsonl) ·
[Trust limits](../TCB.md#pc99-survivor-and-cpu-pressure)

The new PC99 client executes in a seventh VSpace. Client 5 has no
mapping at 0x4000000000. Client 6 has a private 4096-byte page there.
Root checks all 512 words, including while client 6 is blocked. Client
5 has priority 150 and a 1000 µs budget per 100000 µs. Its finite loop
makes no voluntary yields. The lower-priority client 6 (149) checks
32 replies before that loop finishes and a further 32 after the
faulting client is suspended. A separate report endpoint and two
different TSC challenges distinguish these rounds. Root checks the
TSC deadline locally and requires a badged VMFault on a non-present
user write. The count is trusted client testimony. The frame check
and scheduling samples are independent root observations.

A clean PC99 output directory and five more runs exercised 12 traced
boots and six USB-only boots. All six disk hashes agreed. In those
traces root observed 98–778 µs of client 5 usage before the first
response and 13515–25412 µs after it, 13734–25510 µs total across
the two intervals. This exceeds one budget and includes kernel costs.
The TSC interval for the second challenge through suspension and
unmapping ranged from 2456476 to 5341772 ticks. QEMU USB first observed
64 green and white bars at 4627–7258 ms including firmware and polling.
No hardware timing limit follows. All six signed-bundle damage trials
withheld the signal.

Each of five separate optical negative builds returned failure and an
absent marker. In a fresh checkout per trial run
`make qualification-pc99-survive` after one of these changes.

|Trial|Change|Last rejection|
|---|---|---|
|stale|In pc99_survivor.c XOR the returned challenge with 1.|pressure|
|corruption|After the second respond call toggle bit 0 of page word 511.|survivor|
|late|In pc99_challenge set only the final elapsed limit to 1 tick.|survivor|
|nopressure|Reduce the client 5 loop from 5000000 iterations to 1.|survivor, zero remaining usage|
|retained|Replace the service-slot deletion test before the first root reply with false.|retry|

The first pilot used the old 32-bar checker and was rejected. The
first harness build lacked an exhaustive match. The first unit test
build had a borrowed temporary and the initial kit build had a length
type mismatch. Corrected runs are listed separately.

#### Correcting a stale priority in incremental builds

The trial index retains superseded results. Do not use pc99-survive-JUXVKy,
pair-OcL0Ut, provision-ipp51n, rehearse-znFKiF, cluster-nodes-cf4M5B,
cluster-gateways-AHkTEB, cluster-guest-recover-pPAHsw or boot-kit-y1r7Oz
as release inputs. They used a scratch tree whose TOML still said 151.
Its disk digest began aa26ef3a. The root task configured priority 149
from system_desc_x86_64.c, but the generated PD table did not agree.
Two trees had matching individual ELF hashes while their PD bundles
differed at the priority byte. A second kit build (JsiMDh) rejected
the fresh disk under the first pin. A change to the generation recipe
alone had left the configuration stamp unchanged.

The recipe now compares a freshly generated table on every build and
replaces it on a content change. The [build checks](dec21/survivor-checks.txt)
include the table transition and the clean and repaired disk hashes.
The stale disk was subsequently rejected in provision-BRWlOj.
The [current pair](dec21/survivor-pair.sha256) matches across the two
kits. The [source list](dec21/survival-source.sha256) binds the changed
code in four scratch trees. The earlier service and revocation profiles
retain their archived media identities. They also accept the rebuilt
ARM virt companion. The survivor profile requires the newer companion.

#### Portable rehearsal

[Final lab receipts](dec21/survivor-lab.jsonl) ·
[Kit receipt](dec21/kit-27pHca.json) ·
[Transport and file digests](dec21/kit-27pHca.sha256)

The first corrected kit in the shared workspace is under
`_build/evidence/boot-kit-27pHca/`. Extract agentos-diagnostic-kit.tar
into an empty directory. It contains only boot-kit/. Compare the archive
and manifest hashes against the transport record before use.
The intermediate raw pair is outside that archive under pair/.
The archive is a local test artifact, excluded from Git. Rebuild with
the [kit command](runbook.md#pc99-survivor-and-portable-kit).
A fresh install generates new GPT identifiers. Keep its provision.json
and SHA256SUMS with those exact files.

Both the copied directory and an independent archive extraction passed
with PAIR_INPUT, BOOT_RECEIPT, BOOT_DISKS and AOS_PC99_IPC unset.
The corrected membership, gateway and managed guest recovery runs
used the pinned seven-domain disk. Supervisor credentials remained on
the build host. Seven separate rehearsal attempts with modified copies
failed before QEMU launch. The guardian reported zero remaining children.
To repeat, copy the five files per trial, set BOOT_KIT to that copy,
apply one change, and require a failing make qualification-rehearse.

|Change|Expected refusal|
|---|---|
|Move virtboot.bin aside|Missing file|
|Overwrite four bytes at reader offset 128|Pinned digest mismatch|
|Append junk to SHA256SUMS|Manifest mismatch|
|Set passed to false in provision.json|Unsuccessful provision receipt|
|Overwrite four bytes at compressed Pi archive offset 128|Archive digest mismatch|
|Replace the PC archive by a symlink to its original bytes|Regular input required|
|Substitute the earlier six-domain provision receipt|Wrong PC profile|

The [regression gate](dec21/survivor-gate.txt) passed 25 ARM, 10
generic x86 and 10 RISC-V board checks, including 71 two-guest VNET
challenges. It used the same target C code and started before the
portable kit, final pin and PC99 TOML regeneration changes. Normal
make gate does not exercise the opt-in PC99 table. The final sources
separately passed the clean and incremental builds, both kit runs,
rehearsal, membership, gateway failure, managed recovery, make test-host,
policy-check, 280 xtask unit and two integration tests. The optional
remoteos-sdl binary was absent. Rust formatting passed for the changed
files. The ongoing soak belongs to earlier source. No physical host,
cross-ISA guest transfer or production installation was qualified.

### PC99 bounded client recreation and port isolation

[Acceptance](acceptance.md#pc99-recreation-and-direct-io-denial) ·
[Runbook and fault patches](runbook.md#pc99-client-recreation-gate) ·
[Trust and authority](../TCB.md#pc99-bounded-recreation) ·
[Root serial excerpts](dec21/recycle-serial.txt) ·
[Negative results](dec21/recycle-negative.jsonl) ·
[Trial records](dec21/recycle-trials.jsonl) ·
[Input hashes](dec21/recycle.sha256)

The standalone QEMU profile passed on three builds, including a fresh
x86 output directory (YJ48s8). The other two were incremental builds
Hs5U3g and jspOCZ. All three produced identical raw and ISO hashes.
The board was q35 with 2 GiB, TCG and OVMF. DVD used max with a UART.
Disk used EPYC-Rome-v2 and a debug port. USB used EPYC-Rome-v2 and
neither console. First USB observations were 2166, 2603 and 2088 ms
respectively for Hs5U3g, jspOCZ and YJ48s8. These are host polling
times. The matching scanout covers 512 by 16 pixels.

Each successful boot required seven distinct initial domains and two
further client launches. In each generation the active allocator refused
a 2 MiB request with a live 4 KiB frame. The client saw all 512 words
zero, installed a nonzero pattern and checked 128 service replies.
Root required a retry through the deleted slot and a kernel fault on
the attempted write to the peer's private VA. It checked the dirty
pattern through its own read mapping and revoked the client's reserve.
It then retyped a full 2 MiB child, deleted it, checked 260 empty root
slots and challenged the survivor. The next start reused the original
physical frame address. This checks one page's contents and the entire
reserve's availability. It does not sample every reclaimed byte.

Three separate report badges 0x6000 through 0x6002 arrived in order.
On each challenge the survivor checked a stale alias and the ungranted
logging slot before 32 entropy service status checks. The 18 serial
batch samples ranged from 1,831,140 to 3,987,170 local TSC ticks,
including the root integrity check. These are neither calibrated time
nor a service guarantee. The separate survivor suite retains its
higher-priority CPU pressure interval. The final survivor instruction
at 0x4001ef (opcode EC) produced exception 13, code zero, DX 0x3ff.
The host checked the linked probe location and opcode. The negative
cases forced a wrong instruction, wrong PC and wrong DX separately.
There is no inference about DMA, physical UARTs or AMD virtualization.

Every one of the ten injected recreation builds rejected its fault
without a success marker. Both six-domain regressions also failed at
the intended rejection. Each positive suite independently booted
a damaged nameserver bundle and verified refusal. The allocator is
boot-only, serialization is implicit, the caller test code is trusted,
and missed reports can stall boot until the external watchdog fires.
Verify supervisor recovery,
partial launch rollback and live generation accounting. M2 remains open.

#### Media and control plane regression

Clang embeds checksums of source files in the debug line tables.
Changes inside disabled conditional blocks can therefore change the
image digest. A preliminary boot-kit attempt Vm79af rejected the
rebuilt PC99 disk with the previous digest table and removed scratch.
The kernel remains the SDK release build. The updated [pin table](../../xtask/src/qualification/provision.rs)
binds the four rebuilt PC99 disks to their own partitions. ARM virt
now has a 7,281,944-byte pinned companion. Earlier companions retain
their previous length and profile restrictions. The Pi payload and
firmware partition did not change.

The three smaller PC99 profiles passed 128 MiB regular-file provisioning
with the Pi diagnostic. KE56Wu refused the standalone recreation disk
as a survivor input. LGluML built and rehearsed the portable survivor
kit at 8,000,000,000 and 16,000,000,000 bytes. ARM virt U-Boot read and
hashed 2,813,332 bytes from the Pi medium. It never executed the Pi
image. Earlier kit 27pHca passed another rehearsal. All disk writes
targeted lab files. The archive for LGluML has SHA-256
`e5803afea562d5eaecb1f6a3e797b9cc17e806e015281ba3e75f51f0665a34c3`.

Using Vm79af's independently validated raw pair, whose image digests
match LGluML, LohCOB observed five boots, two restarts and clone
refusal. A9gtjK killed two gateways and exercised two rotations.
xuezVn completed managed ARM cold replacement with an inherited
sector, three stale denials and slot release in 89.225 s end to end.
The host held credentials and controlled both emulators. These tests
do not demonstrate physical clustering or guest memory migration.

[Boot observations and tool versions](dec21/recycle-boots.jsonl)
include the kernel and root module digests, the optical and port
traces' common linked probe and the USB scanout hashes. The local
scratch trees started at 286709131b with the subsequent source changes
overlaid through this increment. Use the source hashes in the ledger
to identify the tested inputs. The current PC99 module uses the
x86_64_generic release SDK, seL4 MCS, no guest and the opt-in marker,
IPC, revoke, survive and recycle flags. The root and linked probe are
part of the trust boundary. There is no system verification claim.

The unpacked LGluML archive passed independent rehearsal JJymrW in
37.716 s. The negative ledger includes expected failed make results.
The other two failed records in the trial ledger preserve the stale
table refusal and the deliberate attempt to provision the lab disk.
The final host run passed make test-host and policy-check, with the
optional remoteos-sdl binary absent. Offline xtask passed 282 unit and
two integration tests. Rust formatting passed for the changed modules.

The concurrent [make gate run](dec21/recycle-gate.txt) passed 25 ARM,
10 x86 and 10 RISC-V board checks. The final VNET case reported 71
challenges. After guest destruction the first replacement request
returned code 8. A second attempt obtained handle 3. This gate began
before the port probe, reserve overcommit check and final media pins.
The log identifies six differing inputs. The main.c change was confined
to the optional recycle branch. The standalone runs above exercised the
final profile separately. No result here upgrades the prior soak to a
test of this build.

### Direct RAM sweeps with fenced v7 storage

[Procedure](receiver.md#file-backed-v7-pre-copy) ·
[Trials](dec21/directv7.jsonl) · [Toolchain and tests](dec21/directv7.txt) ·
[Source hashes](dec21/directv7.sha256) · [Series inputs](dec21/directv7/)

One Linux host ran separate AArch64 virt-10.2 TCG boards with one
Cortex-A57 CPU each, the Buildroot workload, the local relay, two block
providers and the ownership quorum. The controller read 512 MiB on
each pass. Destination changes below exclude the 131072-page seed.
The application time includes the remaining half of a request sent by
the controller after dispatch and the guest callback. It is a local
workload observation. The final_stop interval in the ledger bounds
suspension through activation separately.

|Trial|Refresh / final pages|Dispatch ms|Application µs|Journal records|
|---|---:|---:|---:|---:|
|Prior anonymous control|226 / 224|4555|6198517|23|
|Current anonymous control|229 / 37|3945|6242976|24|
|Stopped file capture without pre-copy|—|3888|7234438|20|
|Direct file|233 / 24|4752|6469226|25|
|Direct with extra source QMP read|199 / 216|5689|7970386|26|
|Busy storage with native IPC|231 / 223|5974|8419804|22|
|Seven services, parallel verification 1|228 / 42|3595|4969315|22|
|Seven services, parallel verification 2|243 / 22|4454|7480213|21|
|Seven services, parallel verification 3|223 / 12|4671|6565879|21|

The second repeat alone rules out a timing pass. The first two frozen
sweeps took 654405 and 635045 µs. Despite similar scan times, their
callbacks arrived over 2.5 seconds apart. The relay interval from the
last data to the callback SYN rose from 1156581 to 2159460 µs. The
interval from that SYN to the request rose from 4780 to 260689 µs.
These intervals do not identify the cause. A faster copy cannot be
assumed to yield a proportional change at the application boundary.
Trials 1 through 3 ran sequentially on a shared host with other activity,
including the earlier soak. Other scenarios overlapped. The samples
do not establish a speedup, tail latency or a physical service bound.
Next isolate dispatch-to-callback delays using the relay intervals and
repeat with controlled host load. Do not promote this path by default.

The frozen compare hash matched the independent source dump and receiver.
The one-page budget and damaged seed cancelled with 18 and 17 verified
source records. Both retained the FP witness and abandoned the unsealed
replica. A final receiver bit flip failed before staging after the source
lost write authority. Recovery from that point is open. A mismatched
storage receipt left staged-1 in place. Compare with a custom limit,
an unknown mode, incompatible busy damage, retention and recovery
requests all failed before launching boards. No trial left children.

The [transfer build](dec21/directv7-run.sha256) used 9d95f76996 plus
the two checkpoint files. The first control preceded both edits.
Some early runs preceded the test-only direct sweep case. The later
[checker build](dec21/directv7.sha256) also adds the offline command.
The original and reduced receipts gave the same [failed timing verdict](dec21/directv7-series.json) and identical per-instance measurements.
The checker rejected duplicate identity, a removed storage acknowledgement
and altered stage, disk, final RAM, direct flag and callback events.
The first checker policy run flagged Rust import order. Formatting and
the full host checks passed after correction, with remoteos-sdl absent.
No board code changed. These observations do not extend the kernel proof,
qualify a physical node, or establish network migration between hosts.

Separately, [soak cycles 47 through 51](dec21/soak-interim.jsonl)
passed mixed boots and volatile whole-board moves on the earlier build.
The five move intervals were 1655–1668 ms from stop to running. Cycle 52
had begun at collection time. This is interim evidence only.

### Download completion to callback on v7

[Reproduction](standby.md#cumulative-download-acknowledgement-and-receiver-scheduling) ·
[Receipts](dec21/v7cpu.jsonl) · [Samples](dec21/v7cpu-samples.jsonl) ·
[Host checks](dec21/v7cpu.txt) · [Code](dec21/v7cpu.sha256)

The direct v7 Linux lab used one emulated A57 CPU per board, Buildroot,
seven short service periods, parallel disk verification, two storage
providers and a private local quorum. All runs enabled host scheduling
measurement. The reference at a471bab15b predates the extra relay
fields. The next two ran concurrently and preceded the extra unit
tests. The last used the final source and shorter guest and VMM periods
under the same reservations. The soak was active. The observations are
from a shared machine and cannot measure a causal effect of changing
periods or enabling the additional trace.

|Case|Dispatch ms|Callback µs|Last data to full ACK µs|ACK to FIN µs|FIN to SYN µs|vCPU thread ms during FIN to SYN|Run queue ms during FIN to SYN|
|---|---:|---:|---:|---:|---:|---:|---:|
|base|3544|4741494|—|—|—|—|—|
|tune|5392|7132722|2170|8206|1529269|258.390|0.680|
|busy with IPC|3911|6138907|2026|3438|1453576|247.652|3.082|
|tune2 with seven-vcpu|3795|9010291|99552|6395|4005456|823.386|14.809|

All four moves activated and released, matched the receiver RAM and
reported no HTTP retry. The journal checks covered 21, 21, 22 and 23
records respectively. The IPC case completed at least 1840 rounds.
Three missed the five-second target. In tune the dispatch alone
missed it. Retain the standard period and the existing deadline.

In both measured seven-service runs, the download was acknowledged
and closed within 11 ms of the last data. Most of the remaining
last-data-to-SYN interval elapsed after the FIN. The shorter-period
trial had a 4005 ms FIN-to-SYN interval. Its guest uptime advanced
2.25 s around the digest command. Guest uptime and host relay times
have separate origins and cannot be subtracted across clocks. Recorded
host run queue waits were small. These measurements cannot distinguish
guest scheduler delay from seL4 budget exhaustion or device waits.
The next comparison needs guest process scheduling counters around
the digest and receiver refill evidence while preserving the same job.

The host sampler consumed 5.8–35.3 ms of thread CPU in these trials.
All 29 window deltas and bounding margins were independently recomputed
from raw samples. Sample rows store before and after times in µs, then
CPU ns, run queue ns and timeslices relative to the first reading.
A window uses the last sample ending at or before its start and the
first sample starting at or after its end. The three fine intervals
reconstructed each coarse interval exactly. Serialized packet samples
had only the four allowed fields. Host tests and policy passed, with
the optional remoteos-sdl check skipped. No kernel, guest image or PD
changed. This host measurement does not establish physical migration.

### Retained direct v7 pre-copy

[Procedure](receiver.md#archive-a-staged-direct-v7-transfer) ·
[Receipts](dec21/retainv7.jsonl) · [Commands and hashes](dec21/retainv7.txt) ·
[Build inputs](dec21/retainv7.sha256)

On one Linux host, QEMU 10.2.1 TCG ran AArch64 virt-10.2 boards
with one Cortex-A57 CPU each, a 512 MiB Buildroot guest, two 64 MiB
storage providers and local mTLS quorum. Source a45dae871b plus the
listed edits used isolated build trees. The production kernel and guest
code were unchanged. The full board gate was not repeated. The host
suite and policy passed with the optional remoteos-sdl tool absent.
Six conflicting configurations failed before launching a board.

|Direct file transfer|Archive µs|Dispatch ms|Callback µs|Journal records|
|---|---:|---:|---:|---:|
|Retention off|—|3657|5043790|21|
|Retention on|726719|4210|5520407|22|

Both completed with matching RAM and FP results, no reported HTTP
retry and final ownership release. Both missed the five-second target.
The runs overlapped. The difference in callback times does not estimate
archive cost. The archive timer covers package assembly, quorum check
and publication while fenced. There was no sensitive directory on
the control run.

The sealed package had mode 0700 and seven mode 0600 files. A separate
build tree loaded it into a fresh stopped receiver. The manifest pin,
cut, RAM, disk, FP, CPU, device, interrupt and virtual tick values
matched the live transfer. Ten offline fault checks rejected modified
inputs. The original file hashes remained unchanged. The plaintext
test package was removed after verification. This is file cleanup,
without a media erasure guarantee.

The [copy fault](dec21/retainv7-damage.patch) failed output readback.
The [storage fault](dec21/retainv7-wrong.patch) reached staged-1 with
an incorrect storage acknowledgement and failed the read-only
transaction before publication. Neither produced a retained or partial
package, committed an owner or dispatched the guest. The source had
already been reaped. No automatic recovery from these failures was
demonstrated. This archive is suitable for trusted offline inspection.
A current authorization and a separately tested recovery path are
still required to resume execution.

The raw disk regression used `make qualification-checkpoint-fp-exhaust
AOS_RECEIVER_PERIOD=seven`. Both intentionally damaged register banks
were rejected under the original unprefixed source fence. Neither
receiver activated. All six scenarios left zero child processes.

### Supervised recovery after direct pre-copy

[Procedure](volume.md#controller-loss-after-direct-v7-pre-copy) ·
[Trial ledger](dec21/recoverv7.jsonl) · [Build inputs](dec21/recoverv7.sha256) ·
[Versions, host tests and admission failures](dec21/recoverv7.txt)

One Linux host ran QEMU virt-10.2 AArch64 TCG boards with Buildroot,
one emulated A57 per board, 512 MiB guest RAM, 64 MiB disks, local
NBD providers and three mTLS voters. The supervisor survived. Each
scenario reserved three slots. The original board and provider were
reaped before replacement. The worker's private seal came from the
final paused guest frames. Neither a whole-board stream nor a user
archive was used. The stopped-copy control omitted the online passes.

Times in ms start at injected controller loss. HTTP is a new connection.
Completion includes verification, shutdown and release. These numbers
exclude detection and the preceding migration. The concurrent trials
do not measure a physical recovery bound or planned migration downtime.

|Trial|Replacement dispatch|Fresh HTTP|Completion|Journal before / after|
|---|---:|---:|---:|---:|
|committed|10238|34346|40158|9 / 25|
|grant|11103|31448|37282|9 / 22|
|race, unannounced after writer publication|9235|25744|31314|8 / 21|
|full, repeated grant|10478|30726|37850|8 / 22|
|plain, stopped-copy grant|9006|29661|35463|7 / 21|

All five replacements matched the complete exported state, verified
the FP witness, advanced their journals and released ownership. The
race controller received SIGKILL 48186 µs after its trigger. The
quorum recorded a writer grant and no dispatch decision. Each successful
replacement used epoch 3 and a new HTTP connection. No uninterrupted
execution or original socket survival is claimed.

Intent (uncertain), actual dispatch (dispatched) and lost activation
reply (replay) each retained target-2 and refused replacement. In
replay the quorum held the decision even though neither a successful
activation response nor dispatch appeared in the worker transcript.
Damage and missing deliberately failed on truncated RAM and absent
provider evidence respectively. Neither committed epoch 3. All ten
runs removed scratch and left zero children.

The committed, grant, uncertain and damage pilots ran before moving
option validation ahead of voter startup and adding the transcript
unit test. The pilot supervisor file hashes are in the host log.
The other six used final inputs over 37e8347b2a. Seven additional
misconfigurations failed before launching children. Offline xtask
passed 285 unit and two integration tests. Host tests and policy
passed with remoteos-sdl absent. No board program changed. The existing
hardware and kernel proof boundaries are unchanged.

### Direct RAM pre-copy with two controller losses, 21 December

[Runbook](volume.md#split-placement-for-direct-v7-pre-copy) ·
[Trial records](dec21/dualpre.jsonl) ·
[Host results and pilot hashes](dec21/dualpre.txt) ·
[Transfer inputs](dec21/dualpre-transfer.sha256) ·
[Final inputs](dec21/dualpre.sha256)

One Linux host ran QEMU 10.2.1 ARM virt, one emulated Cortex-A57 per
board, a 512 MiB Buildroot guest, 64 MiB volumes and three local mTLS
etcd voters. The observer survived both controller kills. Scope is
process failure with local scratch intact. No seL4 proof, host failure
tolerance or physical cluster result follows.

Across the development runs all nine requested second-loss points
were reached. Before retirement, on lost retirement reply and after
early readback the observer could admit a new execution. After
admission all six later cases retained recovered-3 and denied retry,
including both withheld replies and the first observed write.
The first dual-reply run failed to reach injection. All twelve cuts
had occupied list registers. It cancelled and released. A fresh run
recovered in 37.337 s with 131072, 246 and 14 pages written in the
three passes. The journal advanced from 8 to 21 acknowledged records.
A fresh HTTP request succeeded. The old connection did not survive.
Dual-before took 37.281 s with pre-copy and 38.180 s in the stopped
control. These are individual recovery intervals from first loss
through validation under concurrent load. They cannot establish a
speedup or bound the guest pause.

The [altered receipt](dec21/dualpre-wrong.patch) failed with direct
receipt mismatch after VerifySeal and before Commit. Independent
busy cancellation released the slot after twelve refusals with the
source still progressing. These cases never published a writer.

The pilot inputs override three transfer files as recorded in the
host log. Pilots preceded the explicit observer marker check and
exercised ten denied writes per role. Transfer runs exercised thirteen
per role when both roles completed. Final inputs also enable direct
busy cancellation. The ledger labels each input set separately.
The base was eea3ab1ccb. Offline xtask passed 285 unit and two
integration tests. Host tests and policy passed with remoteos-sdl
absent. Only the host qualification harness and documentation changed.

The final dual-retired repeat took 49.452 s and advanced from 9 to
23 records. The final dual-write repeat denied retry. All 16 trials,
including the two nonzero exits, removed scratch and left zero children.
The full OS gate was not rerun for this host-only change.

### Retained HTTP download through controller loss, 21 December

[Runbook](volume.md#retaining-a-guest-download-across-controller-loss) ·
[Trial records](dec21/gateway.jsonl) ·
[Tools, tests and negative configuration checks](dec21/gateway.txt) ·
[Final inputs](dec21/gateway.sha256)

The same single-host Buildroot and v7 direct pre-copy setup used a
restricted QEMU 10.2.1 user network under the surviving observer.
One controller died after commit or after writer grant. Dual cases
also killed the custodian before retirement, on lost retirement reply
or after readback before admission. The harness checked for execution
before admission and required storage fencing. The observer held half a
16 KiB response across the loss. Times below are individual runs
under concurrent load. Hold includes pre-failure execution. Other
columns start at the first loss and measure dispatch, guest digest
callback and validation through release. All times are milliseconds.

|Final input case|Hold|Dispatch|Callback|Completion|Journal before / after|
|---|---:|---:|---:|---:|---:|
|committed|43017.936|9733|11281.124|36068|8 / 24|
|dual-before|46156.144|12845|14592.51|43500|9 / 25|
|dual-reply|45722.592|12006|13812.807|40944|9 / 24|
|dual-retired|54591.75|22163|24261.327|51147|8 / 24|
|granted|44321.046|9894|11799.936|36314|10 / 24|

The five-second dispatch target was missed. The gateway stayed alive
on the same host. Each successful hold run delivered the remaining
8192 bytes with cumulative acknowledgement, client FIN and digest
callback. The guest memory, FP state and storage checks passed. Both
control runs instead completed a fresh request. A working client or
gateway on another host, uninterrupted service and physical DMA
containment remain untested.

The initial dual-retired attempt delivered 8192 bytes and reached
the callback but had two client FIN observations. The strict relay
check rejected the transfer before normal release. That failure is
retained as trial dual. A repeat uses the same inputs and thresholds.
Failure of the evidence check after execution cannot authorize a retry
of that instance. All trials use separate disposable instances.

The two gateway kills stopped before observer replacement admission.
A [changed first byte](dec21/gateway-prefix.patch) failed before
gateway-held. Three unsupported configurations stopped before voter
launch. All trials removed private scratch and left zero children.

The pilot and plain control predated dual support and mandatory TCP
tail validation. Pilot file hashes are recorded in the host results.
The base was 6b44f3e585. Offline xtask passed 285 unit tests and
two integration tests. Host tests and policy passed with remoteos-sdl
absent. No target program changed. The full OS gate was not rerun.

### Observer preboot for retained gateway recovery, 21 December

[Reproduction](volume.md#preboot-a-recovery-spare) ·
[Trials](dec21/preboot.jsonl) · [Inputs](dec21/preboot.sha256) ·
[Tools, tests and rejected profiles](dec21/preboot.txt)

One Linux host ran ARM virt-10.2 under TCG, a Cortex-A57 per board,
Buildroot with 512 MiB guest RAM, private 64 MiB volumes and three
local mTLS voters. The observer reserved a third 2048 MiB board slot.
The spare booted while the source was running. The five successful
transfers used the same surviving gateway within each trial and
completed the original request without retry.

All times are milliseconds. Boot is preparation of the recovery board.
It occurs before the first controller loss except in the cold control.
Hold includes running source time. Dispatch, digest callback and full
validation through release are relative to first controller loss.

|Loss point|Boot|Hold|Dispatch|Callback|Completion|Journal before / after|
|---|---:|---:|---:|---:|---:|---:|
|granted|6430|39152.864|3377|5228.215|37326|9 / 25|
|committed|9134|40902.165|3715|5637.94|32288|10 / 24|
|dual-before|9105|41217.43|5117|6655.188|31701|8 / 23|
|dual-reply|8670|41723.807|4913|6626.879|33074|9 / 24|
|granted (cold)|6377|46155.926|9672|12586.298|39836|9 / 26|

Three of four prebooted runs dispatched under 5000 ms. Dual-before
missed by 117 ms. All callbacks exceeded 5000 ms. The runs overlapped
under load, so these observations establish neither a bound nor a
statistical speedup. The ledger matches the spare's QEMU PID to the
epoch 3 dispatch intent and the provider PID to the storage probe.
Both dual runs retained the same spare process pair through both
worker revocations.

A changed blank disk, [stale spare revision](dec21/preboot-stale.patch)
and killed gateway all failed before spare admission with no spare
link, dispatch or fallback. Four incompatible profiles failed before
voter startup. Every guardian reported scratch removal and zero
children. Offline xtask passed 285 unit and two integration tests.
Host tests and policy passed with remoteos-sdl absent. The base was
e31fd1c68d. No target code changed. The full OS gate was not rerun.
Physical hosts, failure of the observer and gateway relocation remain
outside these results.

### Sealed RAM direct to spare, 21 December

[Commands and acceptance](volume.md#direct-restore-into-the-prebooted-spare) ·
[Trial records](dec21/directspare.jsonl) ·
[Inputs](dec21/directspare.sha256) ·
[Host tests and profile refusals](dec21/directspare.txt)

The observer used the same three-slot ARM virt-10.2 Buildroot setup
as the [preboot tests](#observer-preboot-for-retained-gateway-recovery-21-december).
It loaded the verified 512 MiB RAM component into the paused spare
without an intermediate recovery RAM file. The original worker seal
and pre-commit verification remain. In dual cases the observer used
the same board and staged components after the recovery decision.
Only the control used file staging after both controller kills.

All times are milliseconds. Load includes package validation and the
frame writes. RAM measures receiver readback in direct runs and the
ordinary frame write in the control. Dispatch, digest callback and
completion start at the first loss. Completion includes verification
and release. These trials ran concurrently.

|Loss point|Load|RAM|Dispatch|Callback|Completion|Journal before / after|
|---|---:|---:|---:|---:|---:|---:|
|granted|545.955|288.313|3706|5362.463|28061|9 / 23|
|committed|526.676|289.572|3558|5277.544|30077|9 / 24|
|dual-before|496.213|243.853|4017|6479.541|31246|9 / 23|
|dual-reply|516.068|259.699|4636|6173.585|28870|8 / 22|
|dual-before (control)|—|300.677|4938|6474.659|30043|10 / 25|

The four direct runs met the 5000 ms dispatch target individually.
All digest callbacks exceeded 5000 ms. The dual-before control also
met the dispatch target. This small concurrent sample cannot establish
a speedup or an upper bound. All five completed the original TCP
download, acknowledged storage progress and released the slot.

Changing the final byte of guest frame 255 after loading stopped the
dual-reply trial at independent readback. The [stale revision
injection](dec21/preboot-stale.patch) stopped the grant trial before
import. Neither submitted state or dispatched. All seven trials
removed scratch and left zero children. Four unsupported profiles
failed before voter launch. Offline xtask passed 285 unit and two
integration tests. Host tests and policy passed with remoteos-sdl
absent. The base was 2a70bb031d. Only host code changed. The full
OS gate was not rerun. Independent hosts and observer failure remain
outside these results.

### Guest callback scheduling on the direct spare

The [six recovery runs](dec21/jobcpu.jsonl) used overlapping local
QEMU instances in separate build trees. Repeat the [four grant
commands](standby.md#guest-callback-scheduling-during-direct-recovery).
Repeat background-plain with AOS_FP_RECOVER=dual-before and background
with AOS_FP_RECOVER=dual-reply, retaining the latter's host sampler.
All times below are milliseconds. FIN to SYN measures the relay gap
between the download close and the new callback connection. Sampler
CPU covers the host sampling thread. A pass in the receipt records
functional checks independently of the five-second timing targets.

|Loss|FP job|Dispatch|FIN to SYN|Callback|Sampler CPU|
|---|---|---:|---:|---:|---:|
|granted|default|3291|1337.835|4924.924|—|
|granted|trace|3187|2568.719|5803.602|13.419|
|granted|background|3223|1602.595|4864.638|7.519|
|granted|background-plain|3582|1077.539|4971.172|—|
|dual-before|background-plain|3926|724.627|5685.990|—|
|dual-reply|background|3875|2489.450|6582.234|12.376|

All six retained the original connection without HTTP retry, matched
the FP witness, advanced the storage journal, released the slot,
removed scratch and left zero children. All dispatched within five
seconds. Three missed the callback target. The sampled grant runs
recorded 361.192 and 92.322 ms of guest shell run queue wait around
the digest at nice 0 and +10 respectively for the competing witness.
Dual-reply recorded just 0.034 ms for that interval despite its long
relay gap. These counters omit child wait. They cannot explain the
whole gap. The unsampled lower-priority callback took 46.248 ms longer
than the default. One observation per condition with concurrent load
cannot isolate probe cost or establish a scheduling improvement.

[Host results](dec21/jobcpu.txt) and [input hashes](dec21/jobcpu.sha256)
cover the harness change on d3ed7d74b5. Unknown job mode, trace with
ordinary preboot and background with a lost gateway all failed before
voter launch. The host gate skipped remoteos-sdl. No full OS gate or
physical run was performed for this host-only change.

### Balancing with a fixed resident on equal logical hosts

[Repeat the five cases](runbook.md#balancing-with-a-fixed-resident).
[Selected timed events and receipts](dec21/resident.jsonl) include
three intended nonzero exits. [Host checks](dec21/resident.txt)
ran on separate local trees with the same [source inputs](dec21/resident.sha256).
The offline harness passed 287 unit and two integration tests.
Host and policy checks passed with the optional SDL binary absent.
Only the host qualification path changed. No full OS gate ran here.

|Resident assignment|Observed decision|Stop to running (ms)|Request to checked payload (ms)|
|---|---|---:|---:|
|None, original 2/4 GiB budgets|Move|1936|3521|
|Source, 4/4 GiB|Move on third sample|1943|4598|
|Target, 4/4 GiB|Three refusals|—|—|
|Source killed after recommendation (resident only)|Refused before reservation|—|—|
|Unknown|Refused before build|—|—|

In the equal-host move, peak logical RAM fell from 4096 to 2048 MiB.
All three reverse probes declined. The quorum refused reversal with
329 s of cooldown remaining. The destination checked a 16384 byte HTTP
payload on the original flow and seven consecutive volatile writes.
Resident shell 136 retained its private file, lacked the mover's
marker, advanced from 17.47 to 54.52 seconds uptime and returned
both ICMP replies. Neither placement denial attempted reserved-1
or started the target. All five guardians reported scratch removal
and zero remaining children.

These measurements cover a whole-board QEMU stream on one machine.
They exclude persistent storage and independent host schedulers.
The resident was observed on either side of the move. No bound on
continuous resident progress follows from these two observations.

### Quorum capacity during equal-host migration

[Linux reproduction and refusal checks](runbook.md#capacity-revision-faults)
· [seven final cases](dec21/capacity.jsonl)
· [host checks](dec21/capacity.txt)
· [source inputs](dec21/capacity.sha256)

The equal-host run bound the RAM inventory at revision 5. The store
charged both sides at 6, committed ownership and cooldown at 7,
and removed ownership and zeroed the charge at 8. Each transition
matched its audit revision. Three independent stale writes failed.
The 216722322 byte QEMU stream took 1963 ms from stop request to
running. The harness checked the original HTTP payload 3546 ms
after the move request, six volatile writes and resident shell 136
at 53.28 seconds uptime. The single-board control took 1865 ms from
stop request to running. Concurrent runs give no overhead bound.

Five Make commands exited nonzero as required. Balanced placement and
resident loss still stopped before reservation. Three independent
identical-value rewrites left the following observations.

|Rewrite|Inventory revision|Retained owner|Process or cooldown evidence|
|---|---|---|---|
|Before reservation|5 to 6|admitted-1 at 4|Source running, no target launch|
|After source fence|6 to 7|reserved-1 at 6|Receiver paused, no cooldown|
|After both exits|7 to 8|target-2 at 7|Cooldown retained, capacity still charged|

None created the refused transition's audit. All seven guardians removed
scratch and left zero children. The retained release charge was observed
before lab cleanup. Restart reconciliation and physical fencing remain
open. The capacity controller is confined to the fixed local pair.
These tests exercised whole-board QEMU transfers without persistent disks.

The offline harness passed 288 unit tests and two integration tests.
Host tests and policy passed with the optional remoteos-sdl check skipped.
No full OS gate ran for this host-only change.

### Certified local exit and release reconciliation

[Commands and expected refusals](runbook.md#reclaiming-a-retained-pair-reservation)
· [five timed receipts](dec21/reconcile.jsonl)
· [host tests](dec21/reconcile.txt)
· [source inputs](dec21/reconcile.sha256)

After a 1974 ms whole-board QEMU pause and a checked payload at
3570 ms from request, a fresh release process refused while the
receiver ran. The supervisor waited for the last board to exit. The
first release failed on the changed RAM inventory. Revision 9 bound
the three local exits to owner revision 7 and inventory revision 8.
The two remaining voters died and a quorum read failed. All three
restarted with the original ten records unchanged in term 4.

The next process committed the release and died by SIGKILL before
replying. A third process could not repeat it. At revision 10 the
release audit and zero RAM vector matched, the owner was absent and
the cooldown still had revision 7. Exit certification to final readback
took 6032.941 ms including the intentional store outage. This interval
occurred after workload termination and measures capacity recovery.

The competing rewrite advanced inventory to revision 10 after restart.
Release failed with the target still recorded and both 2048 MiB
charges intact. The original stale-release test also exited nonzero
as required. Normal paired migration and the separate seven-record
voter restart passed. All five guardians removed scratch and left no
children. The offline harness passed 289 unit and two integration
tests. Host and policy checks passed with optional remoteos-sdl
absent. This host-only change did not run the full OS gate.

The same privileged supervisor survived throughout. These results
exclude supervisor loss, cooldown expiry, arbitrary inventory changes,
physical host retirement and guest restart after failure.

### Recovery across real cooldown expiry

[Reproduction](runbook.md#pair-recovery-after-cooldown-expiry)
· [six QEMU trials](dec21/pair-expiry.jsonl)
· [host checks](dec21/pair-expiry.txt)
· [source inputs](dec21/pair-expiry.sha256)

Each timed case used the standard 330 s etcd lease. The controller
confirmed presence 300 s after starting observation and waited for
deletion. The interval excludes earlier work after the lease grant.
No lease was shortened or revoked by the harness.

|Trial|Observed wait (ms)|Stop to running (ms)|Result|
|---|---:|---:|---|
|Live pair|320412|1976|Release still denied while running, nine records restored after exit|
|Restored pair|331867|1950|Ten records restored before expiry, then released|
|Single-board control|320507|1889|Owner retained until explicit reverse transaction|

In the live case shell 136 retained its private file and advanced to
351.16 s uptime. Both paired cases confirmed zero charge at revision
11, absent owner and cooldown and refusal of a replay after a lost
release reply. The original short recovery still preserved cooldown
revision 7 and released at 10. Rewriting a leased cooldown with its
own value caused refusal with owner revision 7 and inventory 8 intact.
The inventory rewrite control also exited nonzero as required. All
six guardians removed scratch and reported zero surviving children.

Offline xtask passed 290 unit and two integration tests. Host and policy
checks passed with optional remoteos-sdl absent. The separate raw export
changes came later. No full OS gate ran for this host-only increment.
Both long delays used a running quorum. Continuous loss of all voters
for a full lease interval remains untested.

### Pinned PC99 and Pi 5B raw disk export

[Reproduction](runbook.md#export-the-two-verified-diagnostic-disks)
· [ten receipts](dec21/raw-kit.jsonl)
· [host checks and published hashes](dec21/raw-kit.txt)
· [source inputs](dec21/raw-kit.sha256)

The 27pHca kit exported under rehearse-cUCEHd in 37644 ms. A
separate ordinary rehearsal passed in 37143 ms. QEMU observed
the PC99 survivor marker with EPYC-Rome-v2 on both port and USB
runs and shut down via QMP. The ARM virt firmware reader checked
2813332 bytes from the Pi partition without executing that payload.

The two exported files passed independent qualification-readback
checks for sizes, disk IDs, FAT contents and whole-disk hashes.
Copies in the shared workspace were published after sha256sum
checked both files. The local directory is
`_build/evidence/diagnostic-disks-rehearse-cUCEHd/`. The sparse
pc99.raw is 8000000000 bytes and pi5b.raw is 16000000000 bytes.
They are local diagnostics, excluded from Git.

Missing or mismatched manifest pins, an invalid export mode, a
modified compressed Pi archive and a missing kit argument failed
before rehearsal. A separate repacked fixture used a valid new
manifest pin but an incorrect expected Pi disk digest. The PC disk
passed before the Pi mismatch. No raw pair was published in any of
these six negative runs. Preparing the first corruption fixture
failed to preserve NFS permissions on local storage. A fresh copy
without ACL preservation allowed the test to run.

Offline xtask passed 291 unit and two integration tests. Host tests
and policy passed with optional remoteos-sdl unavailable. No full
OS gate, physical write, physical boot or cluster installation was
performed for this host-only change.

### Supervisor-only QMP in the Linux gateway lab

[Reproduction and fault patches](runbook.md#test-supervisor-monitor-custody)
· [seven timed receipts](dec21/noqmp.jsonl)
· [host checks](dec21/noqmp.txt)
· [source inputs](dec21/noqmp.sha256)

The four-generation gateway trial completed in 30084 ms. All four
children passed the socket checks. Only the two ARM gateways inherited
CC. Each incarnation recorded a refused early consume, a successful
consume and a refused replay. The supervisor observed four paused
boards. Both first-generation gateway losses left a paused board,
and the opposite board answered its progress check. Both replacements
resumed. The supervisor retired and revoked all four incarnations.

The separate membership trial passed five boots. Managed Buildroot
placement, guest network and block I/O, and cold disk recovery passed
in 74021, 86972 and 90158 ms respectively. These times include setup
and teardown. Nine additional gateway starts across those three runs
passed the monitor checks. Cold recovery started a new guest.

Two intentional nonzero exits tested the boundary. The monitor leak
caused foreign inherited socket in the PC child and an EOF while the
supervisor awaited readiness. Withdrawing the permit after gateway
acknowledgement failed the second consume attempt in txn-6. Neither
trial reached a supervised pause. All seven guardians removed scratch
and reported zero surviving children.

Offline xtask passed 291 unit and two integration tests. Host tests
and policy passed with optional remoteos-sdl absent. The change was
confined to the host harness and the full OS gate was not rerun.
The tests used PC99 and ARM virt QEMU on one Linux machine. They
establish no Pi boot, physical fence or isolation from a compromised
supervisor. The ARM CC operator grant remains privileged.

### Supervisor-only ARM guest control

[Runbook and fault patches](runbook.md#test-supervisor-console-custody)
· [timed receipts](dec21/nocc.jsonl)
· [host checks](dec21/nocc.txt)
· [source overlay](dec21/nocc.sha256)

On one Linux host with QEMU 10.2.1 and etcd 3.5.16, the PC99 and
ARM virt gateways passed in 29557 ms and membership in 48194 ms.
Managed Buildroot placement, network and disk I/O, and cold recovery
passed in 62906, 67851 and 69285 ms including setup and teardown.
The four gateway and nine managed worker launches excluded both
control sockets. All six guest attempts consumed a grant exactly
once and refused replay. Each first ARM gateway died after a witnessed
create. Each replacement completed suspend, resume, file verification,
destruction and three stale handle denials. In the recovery case the
guest read the expected sector. Independently hashing the old attempt
ID, hyphen, prefix digest, newline and 414 zero bytes reproduced
e84c35a37d1fe0b407bfb864394f7946402e0fcf0f9e21da4f63bcecef9f9d69.

Leaking CC caused the ARM child to reject a foreign socket before
readiness. Withdrawing the create permit after A failed txn-10
before a job file appeared. The supervisor now knows whether CC
responded even when the worker dies. This covers loss of gateway
confirmation only. Cold replacement does not preserve execution state.

Offline xtask passed 291 unit and two integration tests. Host tests
and policy passed with optional remoteos-sdl absent. This host change
did not rerun the full OS gate. The lab assumes a trusted supervisor
and Linux host. No physical cluster or new kernel proof is implied.

All three storage fault commands failed as required. Corrupting the
source produced a digest mismatch before replacement admission. Both
fresh and recovered destination disks rejected a changed last byte
in chunk 1023. Each recorded one prior release and retained the
affected slot. All ten runs reported zero surviving children and
scratch removal. Fault receipts deliberately retain passed=false.

### Reopening the managed cluster after supervisor loss

[Reproduction](runbook.md#kill-the-managed-supervisor)
· [timed receipts](dec21/guestloss.jsonl)
· [host checks](dec21/guestloss.txt)
· [scratch source overlay](dec21/guestloss.sha256)

One Linux host ran two QEMU 10.2.1 boards and three etcd 3.5.16
processes. SIGKILL after consuming the grant left no creation
receipt. Killing after a synchronized write left a single Buildroot
witness. Both trials reaped seven descendants, reopened the same
three voter IDs in a higher term, rejected overlap and replay,
denied four stale gateway operations and quarantined the slot.
They completed in 23460 and 44544 ms including build and startup.

A changed consume record caused retirement to fail and the observer
confirmed the slot and original permit were still held. Corrupting
the disk's final byte caused verification to fail in chunk 1023.
The hold was confirmed again with no digest publication. An unknown
loss stage failed before launch. The three negative receipts preserve
the errors. The ordinary gateway and cold replacement tests passed
in 29553 and 70575 ms. The independent cleanup suite passed all four
process loss cases with no remaining children, scratch removed and
the unrelated sentinel alive. Offline xtask passed 292 unit and two
integration tests. Host tests and policy passed, with remoteos-sdl
absent. Host harness changes only. The full OS gate was not repeated.

Three independent restore runs verified the original 64 MiB file,
published its digest once, denied a second release, booted fresh PC99
and ARM generations and admitted one replacement job. Recomputing
each inherited sector digest from its prior ID, HTTP prefix digest,
newline and zero padding matched the new guest's observation. Each
replacement kept its own PID and file hash across suspension, finished
its split HTTP response, destroyed the guest and rejected three stale
handle calls. The source digest remained unchanged.

|Run|Quorum checked (s)|Disk published (s)|Replacement claim (s)|Replacement witnessed and suspended (s)|Total run (s)|
|---|---:|---:|---:|---:|---:|
|2dqcvH|0.703|1.174|11.563|30.447|76.430|
|gtEP99|0.855|1.406|13.074|35.073|83.102|
|CqpNZ1|0.376|0.911|13.263|34.959|81.577|

The first four times start at the observer's event after reaping the
supervisor and its descendants. They exclude failure detection and
fencing time. Totals include preparation and teardown. These cold
starts lose the original RAM and connection. They measure neither
migration downtime nor a recovery guarantee for independent hosts.

### Offline trust rotation during managed supervisor recovery

[Reproduction and fault patches](runbook.md#check-offline-rotation-and-temporary-recovery-authority)
· [eleven receipts](dec21/rotation.jsonl)
· [host checks](dec21/rotation.txt)
· [source overlay](dec21/rotation.sha256)

Seven trials on one Linux host reopened the original three-member
etcd 3.5.16 store after the supervised PC99 and ARM virt QEMU
processes exited. Each identified 30 distinct public keys across
generations, verified six current listener identities and rejected
three retired peer probes. All 168 retired-client denial events
matched the expected verifier errors by source address and port
in the corresponding API logs. These included root and controller.
All seven trials revoked the retirement role. Each of three restores
also revoked the publication role before replacement admission.
Each temporary role had three denials while active and two fresh
client denials after revocation. No continuing watch was tested.

|Restore run|Quorum checked (s)|Disk published (s)|Replacement claim (s)|Replacement witnessed and suspended (s)|Total run (s)|
|---|---:|---:|---:|---:|---:|
|uivqFD|1.774|3.406|14.635|33.096|80.521|
|IuttM1|1.427|3.063|14.512|33.966|89.980|
|OShmUH|1.117|2.759|13.417|33.994|85.182|

The first four columns of measurements start after process reaping.
Totals include initial preparation and teardown. Each replacement
read the independently recomputed source sector, completed its own
transfer and denied three stale operations. These are cold starts.
No cross-host downtime or connection continuity is established.

The changed claim and last-byte corruption tests retained the slot.
Adding the old root to trust before validation stopped startup.
Adding it after validation elicited a response on the live API and
stopped recovery before granting retirement authority. All four
negative receipts preserve nonzero exits. The ordinary gateway loss
and voter role regressions passed. All eleven guardians reported no
surviving children and removed scratch. Offline xtask passed 293
unit and two integration tests. Host tests and policy passed with
optional remoteos-sdl absent. No full OS gate rerun for host-only
changes. The observer still has administrative access to all voters.

### Recovery clients confined before exec

[Runbook and four fault patches](runbook.md#verify-recovery-client-confinement)
· [thirteen receipts](dec21/rolejail.jsonl)
· [host checks](dec21/rolejail.txt)
· [source overlay](dec21/rolejail.sha256)

Three cold restores on a single Linux host with QEMU 10.2.1 and
etcd 3.5.16 each ran 16 restricted client processes. Each role
received one pre-grant denial, three denials while active, one
successful transaction, one refused replay and two post-revocation
denials. All twelve transaction stderr markers matched their intended
roles. A separate controller comparison confirmed publication before
either replacement boot. Independently recomputed sector hashes
matched all three replacement guests.

|Run|Publication confirmed (s)|Replacement witnessed and suspended (s)|Total (s)|
|---|---:|---:|---:|
|lY9BxF|4.217|34.058|82.592|
|bIgXll|3.237|35.869|79.982|
|16ECCB|3.811|38.229|85.508|

Both intermediate measurements start after reaping the failed local
process tree. Total time includes preparation and teardown. These
cold starts measure no migration pause or physical fence latency.

The extra root key and inherited open key file each stopped the
trial before granting retirement authority. Skipping revocation
failed the slot denial probe. Replacing the published digest failed
the independent txn-19 comparison. None launched a replacement.
The changed claim and corrupted disk tests still failed at their
intended checks. The two quarantine trials and ordinary gateway and
cold replacement regressions passed. All thirteen runs removed
scratch with no surviving children. Across the seven standard
supervisor-loss trials, 168 retired client denials matched the voter
logs by source address and port.

Offline xtask passed 294 unit and two integration tests. Host tests
and policy passed with optional remoteos-sdl absent. This host-only
change did not rerun the full OS gate. The observer, its privileged
administrative tools and host are still trusted.

### December 21 desktop media and managed pair

[Procedure](runbook.md#full-hd-desktop-rehearsal) ·
[Results and selected events](dec21/desktop.jsonl) ·
[Disk receipt](dec21/desktop-kit.json) ·
[Build inputs](dec21/desktop.sha256) ·
[Regression log extract](dec21/desktop.txt)

The retained boot-kit-mr6rnc, repeat boot-kit-gNNKTl and final
boot-kit-YBX5GV builds matched
on the PC99 optical image and both small source disks. Compare the
FAT hashes for resized media. The GPT disk ID changes and the two
resized PC disks differ. The retained local tar is 5335040 bytes with
SHA256 3fb67d3d60ff5e28632c0de73ade3dc8705fe709d0991687affd7918893e2351.
Only boot-kit is in that archive. Independent export rehearse-O0txv0
took 41237 ms. Fresh regular-file readback checked all 8000000000
and 16000000000 bytes and both FATs in 142447 and 217154 ms.

The original USB trial reached the 1920 by 1080 pattern at 7372 ms.
The independently exported PC image reached it at 7077 ms. Both
remained visible on a second sample four seconds later. The expanded
disk trial read 9728 SATA and 9216 NVMe bytes. No write or discard was
counted and both 64 MiB files matched after shutdown. The port trial
observed 32 survivor calls, intact page, slot deletion, a denied
unmapped write and removal of endpoints. A changed nameserver ELF
caused a digest mismatch and no success pattern. These checks depend
on the trusted harness and emulated hardware.

The first compile missed the Read import. Pilot 2 lost the VGA device
and rejected a 640 by 384 scanout. Explicit VGA fixed the mode.
Pilot 3 booted before probing the disks and failed. Explicit boot
indices made the firmware inspect both first. These failures are
preserved in the ledger along with the successful fourth pilot.
The initial monitor-side rewrite attempt returned a passing run with
no observed write. It provides no negative evidence. The replacement
SeaBIOS guest actually wrote 512 identical bytes to SATA and the
counter check rejected the operation despite unchanged contents.
The [scratch fault](dec21/desktop-changed.patch) changed the first
byte after QMP shutdown and failed the independent comparison. Apply
only in a disposable tree and run the standalone 1080p test. The old
kit still passed at its original resolution. Explicit 1080p requests
rejected that kit in both rehearsal and membership. An incorrect
manifest digest prevented export.

The PC99 and ARM virt pair completed five boots and two restarts with
a clone denial. The gateway run killed two gateways and rotated twice.
The guest I/O run included a lost creation reply and a normal creation.
The recovery run checked cold replacement. A separate supervisor kill
and restore reaped seven processes, retained the source disk and
completed a fresh workload in a 99187 ms scenario. This elapsed time
includes setup and teardown. These local Linux-hosted QEMU trials
measure neither migration pause nor physical cluster recovery.

On the ARM side U-Boot under virt read and hashed 2813332 bytes from
the Pi disk without executing that payload. The kit contains diagnostics.
There is no installation of cluster services, device isolation evidence
on the HP or Pi, new guest qualification or change to proof scope.

The retained kit predates the helper extraction for the write test and
explicit display enforcement at cluster admission. Its source media
match the final build. The final host code rehearsed that retained
kit again, refused legacy membership under the explicit selector and
accepted the matching input. The separate board gate used the host
overlay before the admission change. The assembly exercise ran via
its dedicated Make target. The fast suite leaves it disabled by default.
The in-tree development signing key is public. A successful digest
check does not establish production provenance.

#### Parallel ARM migration regression

[Transfer and rejection receipts](dec21/desktop-transfer.jsonl) cover
separate AArch64 virt machines under QEMU 10.2.1 on the same Linux lab
host. No PC or Pi image participates. Follow the [file-backed v7
setup](receiver.md#file-backed-v7-pre-copy) with these options.

```sh
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=busy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel
make qualification-checkpoint-fp-precopy AOS_FP_SOURCE_RAM=file AOS_FP_PRECOPY=reject
```

Wdbx4t passed functional checks and **missed the five-second target**.
From the harness timing origin, dispatch took 6369 ms, the application
callback 8268776 µs and the full challenge 27905 ms. The final stop
was bounded at 3476991 to 3688097 µs excluding previous stop attempts.
The gap between disk records 9 and 10 was bounded at 7714245809 to
7724391148 ns. The trial acknowledged 22 records and observed no HTTP
retry on the held connection. The guest memory challenge covered
262144 bytes and the FP result matched. A concurrent board gate was
running. These are single-run observations. The rejection trial refused
the damaged seed before the final suspension, left the receiver switch
disconnected and observed the source continuing through 18 records.

### December 21 launcher cleanup and ARM service transcripts

[Evidence extract](dec21/launcher.txt) ·
[Build inputs](dec21/launcher.sha256) ·
[Reproduction](runbook.md#direct-qemu-launcher-loss-on-linux)

The first externally bounded board gate expired at 660 seconds after
44 board checks during the two-guest VNET case. The process group
contained the launcher. The emulator had its own group and survived.
After checking the scratch directory, serial log and exact PID, the
operator stopped it with SIGTERM and verified exit. The isolated
networking rerun passed 71 challenges. With the direct Linux launcher
fix, killing xtask after QEMU started made its child disappear within
49 ms, including polling. The subsequent ordinary two-guest VNET
run passed all 71 challenges. This applies to direct noninteractive
test children. It provides no distributed workload fence.

The ARM TAP link initially failed on memset. Linking m3_bare_metal.o
unblocked the ARM test but introduced a log_drain_rings_vaddr dependency
on x86. The final test-only rule uses the memory-only C runtime. The
first boot failed assertion six because the old serial OPEN used short
messages. The driver rejected it and the old test skipped five checks.
After the runner switched to the documented mux framing, three QEMU
runs produced 16 successes, the shared-page line and zero failures.

The final `make test-target-all QEMU_TEST_TIMEOUT=120` passed both
transcript checks. AArch64 exercised EventBus, serial and log drain.
Generic x86 checked root boot only. ARM replay accepted the intact
capture and refused the x86 capture, a missing serial line, a lone
success sentinel and the original failing run. CC-PD and guest
lifecycle are outside this TAP image. The host unit suite passed 298
tests and two integration cases. The excluded SeaBIOS write case
passed separately. Host tests and language policy passed with the
optional remoteos-sdl binary absent.

The 1800-second rerun of `make gate QEMU_TEST_TIMEOUT=420` exited
zero with 25 AArch64, 10 x86_64 and 10 RISC-V board passes including
two-guest VNET. It used the desktop overlay before the launcher and
TAP changes. The changed launch paths have the focused checks above.
The [final host regressions](dec21/launcher.jsonl) repeated pinned
kit rehearsal and managed supervisor loss with the 1080p selector.
Both removed scratch with zero remaining children. The 87179 ms
restore run was a cold replacement. No additional full gate ran on
the launcher overlay.

### December 21 direct ARM storage retry series

[Controls and failures](dec21/busy-v7/control.jsonl) ·
[Default series](dec21/busy-v7/legacy.json) ·
[Experimental series](dec21/busy-v7/io.json) ·
[Host tests](dec21/busy-v7/tests.txt) ·
[Inputs](dec21/busy-v7/source.sha256) ·
[Procedure](receiver.md#retry-after-an-in-flight-block-write)

Three pairs used separate Linux build trees on one 32-logical-CPU host,
QEMU AArch64 virt, direct file-backed guest RAM, native IPC, seven short
service periods, parallel verification and an intentionally held write.
Paired runs overlapped each other, builds and a separate soak. This is
a loaded sample and does not isolate causality. The runs used the
incremental 286709131b tree with the recorded source overlay on base
5275d21c16. Times below are callback microseconds from the existing
harness origin, including the initial hold and any refused attempts.

|Pair|Default run|Retries|Callback µs|io run|Retries|Callback µs|
|---|---|---:|---:|---|---:|---:|
|1|intGc1|4|7782723|uI0Ubs|7|8582281|
|2|BsivN3|4|7503678|SjJhlC|7|8715246|
|3|9WbvJM|3|7714437|QoHl0D|5|7069023|

All six passed functional transfer checks with 21 to 24 acknowledged
records, no observed HTTP retry, matching destination RAM and FP checks
and release after writer revocation. Both timing gates failed. Median
callback increased from 7714437 to 8582281 µs. The final stop upper
bounds ranged from 3720880 to 4206172 µs. Keep the default. Avoid
extrapolating to production devices or transparent physical migration.

An earlier pilot with delays capped at 69 ms exhausted the 12 attempts.
O4kaWe failed migration despite safe cancellation. Its paired ordinary
run aLSx7a succeeded functionally at 7110968 µs. Neither pilot is in
the six-run series. The revised io schedule starts at 69 ms and grows
to 411 ms. With the write held permanently it cancelled after 12
refusals and observed 19 source records. The spare short-backoff
regression passed functionally. A disallowed transfer profile failed
before launch. The checker refused a removed resume, an altered delay
and mixed policies. The previous ordinary series still missed the
deadline. The host suite passed 300 unit and two integration tests,
with the separate desktop write case excluded, and test-host and
policy-check passed with optional remoteos-sdl absent. These host
changes did not rerun the full board gate.

### December 21 · source block scheduling

[Commands](receiver.md#source-storage-scheduling) and [compact
receipts](dec21/source-block/). On madmax, Linux, rustc 1.98.0,
QEMU 10.2.1 virt-10.2 TCG, two independent ARM64 seL4 boards per move,
Buildroot Linux, v7, 512 MiB guest, three local voters. Paired runs
overlapped each other, builds and an older soak. Success requires the
storage fence, destination RAM and FP checks, continued TCP workload
and writer release. The callback clock includes the injected write
hold and failed cuts. Times below are µs except the disk gap in ms
rounded up. Dispatch bound starts at the last suspend request.

|Pair|Source|Run|Retries|Callback|Stop min|Stop max|Through dispatch max|Disk gap max ms|Challenge ms|
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
|1|Default|MWiGVA|4|7025297|3882558|4095859|4096762|7245|28481|
|1|Block|QPFG2r|1|7398337|3878646|4090676|4091625|7511|28096|
|2|Default|pJudvZ|6|8541780|3609095|3798427|3799295|7804|28936|
|2|Block|OeIZxU|1|6019763|3467916|3654400|3654982|5871|27214|
|3|Default|79jjU2|6|9250081|3784488|3997273|3997779|8572|29869|
|3|Block|ZmtQiH|2|7089622|3549124|3836905|3837970|6063|27864|

The six transfers passed functional checks, with 21–23 acknowledged
records, no observed HTTP retry and at least 1568 complete IPC pressure
rounds per run. Both series failed the application gate. Median callback
fell from 8541780 to 7089622 µs. The first pair regressed despite fewer
refusals. Keep this lab-only. No physical, cross-ISA or uninterrupted
execution claim follows.

With [permanent busy](dec21/source-block/cancel.json), Xf3wyB exhausted
12 attempts and observed 17 source records with the destination
disconnected. A non-busy profile was rejected before launch. The first
two source trials ddc1cK and 8iGkF7 failed when the diagnostic prefix
flushed before the service name and unrelated lines intervened. Flush
on the complete line fixed this. Their default pilot aBR4vq was excluded.
The checker rejected a missing service, repeated binding set, mixed
periods, inconsistent IPC counter and altered stop duration. Prior
directv7 and both busy-v7 series still failed their timing gates.

The [trial overlay](dec21/source-block/trial-source.sha256) on
286709131b includes every changed code path through d464b7d918 and
this experiment. Only the offline receiver_series.rs checker changed
for [final replay](dec21/source-block/source.sha256). Check with
`sha256sum --quiet -c docs/qualification/dec21/source-block/source.sha256`
at this revision. The host suite passed 301 unit and two integration
tests. The ignored SATA write case passed separately. make test-host
policy-check passed with optional remoteos-sdl absent.

[Additional checks](dec21/source-block/regression.jsonl) on the final
overlay used make qualification-checkpoint-fp-precopy with the
[direct RAM flags](receiver.md). In wVanYq, AOS_FP_SOURCE_RAM=compare,
the frozen third pass, QMP, export and destination readback matched.
The 5516383 µs callback missed the target. LUKMhM with damage failed
the RAM digest after revocation and before staging. hScXaT with file
and AOS_FP_STORAGE=mismatch failed with staged-1 ownership before
commit or dispatch. Both failures were expected. The guardians reported
zero remaining children and removed scratch. Cleanup cannot establish
safe source restart after revocation.

On the trial overlay, `make gate QEMU_TEST_TIMEOUT=420` exited zero
with [45 board checks](dec21/source-block/gate.txt), including
two-guest routing and durable reconciliation. This gate used the
same target code as final replay. The dedicated migration runs above
exercise the opt-in source image.
M6 remains open.

### December 21 · direct pre-copy disk staging and seed verification

[Procedure](receiver.md#stage-a-disk-while-rereading-a-seeded-receiver)
and [local evidence extracts](dec21/seed-stage/). The source and
receiver use the same AArch64 TCG topology as the block scheduling
trial, with short source block periods, seven receiver services,
native IPC pressure and parallel frozen file verification. Concurrent
builds, transfers and a soak share the host. The controller overlaps
full receiver seed readback and disk population only after staging.
Measurements include host preemption.

The scratch trees used the previous source-block overlay and the
three updated Rust files. The [pilot](dec21/seed-stage/pilot.sha256)
preceded the explicit parallel_seed receipt field. Pilot Tl7hDc
took 256420 µs for staging and 6363604 µs to callback. EQ1o4R used
serial staging at 313543 µs and 5914567 µs to callback. Both passed
functionally and are excluded from replay. The first matched pair used
the [trial overlay](dec21/seed-stage/trial.sha256). Only the offline
checker changed for the [final overlay](dec21/seed-stage/warm.sha256)
and replay. No target code changed.

The replay tool rejected mixed staging modes, a missing stage event,
a modified RAM digest, an impossible total duration, an undeclared
stage and a changed mode flag. Existing directv7 and both source-block
series replayed with their timing failures intact. Host results were
302 unit and two integration tests passed. The ignored SATA write
case passed separately. make test-host policy-check passed with the
optional remoteos-sdl binary absent. The preceding full board gate was
on 52c01306bf target code. This host-only change did not rerun it.

|Pair|Mode|Run|Staging µs|Overlap lower bound µs|Stop upper bound µs|Callback µs|Disk gap upper bound ms, rounded up|Challenge ms|
|---|---|---|---:|---:|---:|---:|---:|---:|
|1|Serial|lqVxKs|320415|0|4125183|6266772|7155|26436|
|1|Parallel|hpn5Dl|253599|76684|3985615|6467746|6053|26645|
|2|Serial|NUSlIV|317601|0|4274447|6382018|7090|27550|
|2|Parallel|pK1Jxw|245951|67531|4355401|7271473|6658|26621|
|3|Serial|69hgTj|319090|0|3651676|6060248|6604|26452|
|3|Parallel|cbvpGJ|249286|62525|3678789|5462545|6351|23557|

All six functional transfers passed. Both series returned nonzero on
the five-second callback gate. Median staging fell from 319090 to
249286 µs. Median callback increased from 6266772 to 6467746 µs.
These few concurrent runs support keeping this opt-in. The measured
overlap alone cannot account for the remaining delay.

[Failure extracts](dec21/seed-stage/injections.jsonl) include a
pre-launch refusal for incompatible storage and two late one-byte
corruptions, pilot 6Drwb4 and final dIdkAd. Both completed disk
population before RAM refusal. The receiver remained paused, the
quorum confirmed staged-1, and no commit, destination writer or
dispatch event appeared. All three guardians reported zero remaining
children and scratch removal. No automatic rollback is inferred.

A separate ordinary transfer C7l8RZ with AOS_FP_STORAGE=transfer,
AOS_FP_STAGE=parallel and no source period override passed through
release. Its callback took 6585962 µs. This run is outside both busy
series.

### December 21 · bounded guest RAM refresh

[Run and replay](receiver.md#repeated-ram-refresh-under-guest-writes)
on the Linux host with QEMU 10.2.1 TCG virt-10.2, separate seL4
source and destination, Buildroot AArch64, 512 MiB guest, private
64 MiB storage, local three-voter authority and seven receiver services
under IPC pressure. The [source overlay](dec21/ram-pressure/source.sha256)
uses the existing qualification worktrees based on 286709131b.
Host jobs overlapped and the older soak was active.

The [development receipts](dec21/ram-pressure/development.jsonl)
preserve failures and superseded runs. MzNVku missed the initial
one-second readiness probe. Bounded polling kept the same PID but
introduced a line wrap where the echoed command looked like the
result marker. Five trials rejected that malformed identity. Splitting
the emitted marker with printf eliminated the ambiguity without
loosening duplicate checks. While j1Qu1r was running I rebuilt the
host tool in its scratch tree. The attempted launch resolved to
xtask (deleted) and failed. I separated the scratch trees and changed
the Linux replica launcher. An initial formatting gate failed on
the new regression test and was corrected before the host rerun.

In [YYVNiu](dec21/ram-pressure/move/result.json) I replaced the
scratch launcher with an identical copy after worker startup.
[The observed inodes](dec21/ram-pressure/replica-inodes.txt) matched
between controller and replica and differed from the new pathname.
The move met its 6144-page goal with 4343 changed pages and 4096
distinct advancing indices. The final suspension through activation
was bounded between 3817390 and 4105706 µs. Callback took 5605733 µs
and the disk visibility gap was at most 6150038089 ns. The full
challenge took 25548 ms. There were 22 acknowledged records.
Ownership was released. The five-second callback gate failed.

In [nsMa28](dec21/ram-pressure/cap/result.json) the 2048-page limit
stopped the refresh before the next write. The frames scanned included
2273 advancing indices. In [zcxNO3](dec21/ram-pressure/persistent/result.json)
refreshes changed 4345, 4183 and 4325 pages. All three observed all
4096 advancing indices and missed the 2048-page goal. Both trials
cancelled with zero cut attempts, validated the FP process and source
writer, retained 19 and 20 source records respectively and released
the cancelled reservation. The ordinary [control](dec21/ram-pressure/control/result.json)
Z4SqC1 passed through release without guest memory pressure at
6038649 µs to callback.

Replay reported functional success and failed timing. Altering the
observed page count, removing a convergence decision, omitting the
release or adding dispatch to cancellation caused rejection. The
previous directv7, source-block and parallel seed series retained
their timing failures. Host tests passed 304 unit and two integration
tests plus the separately invoked SATA write case. make test-host
policy-check passed with optional remoteos-sdl absent. These changes
affect the host harness and guest workload. The OS gate was not rerun.
Physical link
saturation, general workload migration and M6 remain unqualified.

### December 21 · stock applications under fenced pre-copy

[Reproduction](receiver.md#stock-application-stream-across-a-direct-cut)
and [compact receipts](dec21/stock-stream/). Three AArch64 Buildroot
transfers under QEMU 10.2.1 virt-10.2 TCG, with file-backed source,
512 MiB guest, separate seL4 receivers, seven shorter service periods,
IPC pressure, parallel frozen file verification and local voters.
Other experiments and the earlier soak ran on the same Linux host.
The [overlay](dec21/stock-stream/source.sha256) uses the existing
286709131b scratch base. The first direct run preceded the replay
extension. The remaining two preceded additional unit tests. The
guest workload and control path were identical in all three.

|Run|CPU user ticks|Final stop upper bound µs|TCP callback µs|Disk gap upper bound ns|Challenge ms|
|---|---|---:|---:|---:|---:|
|19pCd7|75 to 567|4024198|5892020|6749824348|27585|
|974MG5|77 to 632|3798670|5640250|6381164914|26804|
|FGIzeb|67 to 590|3811095|5656976|5802036122|27639|

Each retained reader PID and birth tick pair survived with a matching
digest. The controller observed no probe build, ELF or port 82 guest
forward in the three receipts' original run directories or in the
[cancellation trial](dec21/stock-stream/cancel/events.jsonl).
UtBBOP saw twelve block-busy refusals, twelve resumes and 23 source
records. The source completed the stream and the cancelled reservation
was released. A separate host sha256sum confirmed its digest.

All three moves passed functional replay and missed the five-second
gate. The checker refused changed CPU or reader birth ticks, a changed
digest, missing stream open, enabled probe forward and mixed workload
series. Prior RAM pressure, source-block and parallel seed samples
retained their deadline failures. Pilot zj1iqT and cancellation NWUrXf
preceded the stronger CPU identity check and are excluded. VmblhF
was the incompatible workload test. The previous stock scenario
6GXruc also passed functionally.

On the final overlay, B1NP5x with the shorter source block periods
completed the stock stream after two busy retries at 6860799 µs to
callback. iY9vjr with the custom probe and ordinary transfer also
passed through release at 5971456 µs. Both missed the callback target.
The host suite passed 306 unit and two integration tests plus the
separately invoked SATA write case. make test-host policy-check passed
with optional remoteos-sdl absent. The host-only change did not rerun
the full board gate.
These trials provide no physical or cross-ISA migration evidence.

### December 21 · Linux monotonic clock across direct pre-copy

[Procedure](receiver.md#linux-monotonic-clock-during-direct-transfer)
· [series](dec21/guest-clock/series.json)
· [per-run receipts](dec21/guest-clock/direct)
· [host test sources](dec21/guest-clock/source.sha256)

On madmax, three concurrent isolated trials used QEMU 10.2.1 TCG,
virt-10.2 Cortex-A57, one CPU per board, seL4 source and fresh
receiver with Buildroot Linux, 512 MiB guest RAM and private storage.
All three passed functional transfer, FP digest, clock, TCP, write
and release checks. No sampled backward steps occurred. All missed
the exclusive five-second application deadline. Series replay reported
functional true and returned a deadline error.

| Run | Samples | Largest guest gap (ms) | Host dispatch (ms) | Host callback (ms) |
|---|---:|---:|---:|---:|
| utbYvq | 33806 | 647.638048 | 3741 | 5425.372 |
| Q4zWXY | 55062 | 574.995136 | 4804 | 6664.577 |
| bnHc3m | 46837 | 686.794400 | 4560 | 6924.473 |

The [pilot](dec21/guest-clock/pilot) preceded the post-signal
256-sample requirement and is excluded. Relative to the source
manifest the [pilot overrides](dec21/guest-clock/v5-overrides.sha256)
identify that earlier build. The [three measured builds](dec21/guest-clock/v6-overrides.sha256)
differ from the host suite only by the later addition of a unit test.
Rust 1.98.0 and Clang 23.0.0git built the controller and workload.
The source manifests cover the overlay on the existing qualification
trees. Compact events omit private paths and full console logs.

Offline xtask tests passed 307 unit and two integration checks. The
ignored identical_sata_write test passed separately. Make test-host
and policy-check succeeded with optional remoteos-sdl absent. Clock
with busy storage and an unknown workload were refused before boot.
Replay rejected a missing clock-start, backwards set to one and a
mixed stock/clock series. The retained stock series still passed
functional checks and missed its deadline. No new board gate or
physical qualification was run. M6 remains open.

### December 21 · concurrent RAM readback and quorum staging

[Reproduction](receiver.md#concurrent-quorum-staging-and-paused-ram-verification)
· [series](dec21/fence-read/series.json)
· [compact events and results](dec21/fence-read/direct)
· [source overlay](dec21/fence-read/source.sha256)

Three concurrent independent madmax runs used the clock trial setup
above and local voters. Each paused receiver hashed all 512 MiB during
the staging procedure. All three passed the transfer, release, FP,
storage and clock checks. No sampled backwards steps occurred. All
missed the callback deadline. One also missed the dispatch target.

| Run | Minimum overlap (ms) | FP context refusals | Dispatch (ms) | Callback (ms) |
|---|---:|---:|---:|---:|
| nfD1v0 | 257.733 | 0 | 3578 | 5165.136 |
| fQgqr9 | 254.738 | 6 | 5753 | 6795.127 |
| TI0Cec | 262.608 | 0 | 3550 | 5299.828 |

The six retries count toward application interruption. For fQgqr9
the final continuous stop through dispatch was bounded above by
3396.223 ms. The rest includes earlier attempts with source resumes.
An [earlier pilot](dec21/fence-read/pilot) took 5034.468 ms to
callback and is separate from the series
([source differences](dec21/fence-read/pilot-overrides.sha256)).
Concurrent host load precludes inferring a net speedup.

[Early corruption](dec21/fence-read/damage) halted before disk or
CPU import with staged ownership, a paused disconnected receiver and
zero running writers. [Late corruption](dec21/fence-read/late) after
disk staging passed FP verification but failed the receiver RAM digest.
Both returned nonzero before commit, with scratch removed and zero
children. The late patch was reversed and the overlay rechecked.

The checker refused omitted readback, a changed cut, zero overlap and
a mixed ordinary/overlap series. Earlier clock, stock and parallel
disk series replayed with functional success and their original timing
failures. Combining stream with fence was rejected before boot.
Offline xtask passed 307 unit and two integration tests. The ignored
SATA write test passed separately. Make test-host and policy-check
succeeded with remoteos-sdl unavailable. No target code changed or
physical hardware ran. The full board gate was not repeated. M6 is open.

### December 21 · bounded context retry under IPC load

[Command and fault procedure](receiver.md#bounded-early-fp-context-retry)
· [three trials](dec21/context-retry/direct)
· [series](dec21/context-retry/series.json)
· [source overlay](dec21/context-retry/source.sha256)

Three concurrent fresh QEMU AArch64 Buildroot transfers on madmax
used the same single-vCPU seL4 topology, clock workload, 512 MiB
pre-copy and concurrent quorum staging as the previous series.
All three passed the functional checks and dispatched within five
seconds. All three missed the application deadline. No sampled
backward clock steps occurred.

| Run | FP refusals | Scheduled waits (ms) | Dispatch (ms) | Application (ms) |
|---|---:|---:|---:|---:|
| o7Wms5 | 1 | 23 | 3656 | 5037.754 |
| nzRKbl | 6 | 960 | 4608 | 5823.824 |
| 3lhP6H | 0 | 0 | 3454 | 5125.421 |

The six-refusal path requested 1095 ms less sleep than the previous
policy would request for six FP refusals. Scheduling changes can
alter the sequence itself. The first-attempt success also missed
the deadline. Actual callback performance still depends on the
rest of the transfer and guest execution. A separate
[pilot](dec21/context-retry/pilot) with the same controller before
the replay changes used 549 ms of scheduled waits over five refusals
and took 5879.234 ms to callback
([pilot overlay](dec21/context-retry/pilot.sha256)).

The [withholding run](dec21/context-retry/held) exited nonzero after
ten real FP-context refusals and two controller-withheld eligible
cuts. All twelve attempts resumed the source. It passed the disk,
FP and clock checks and the writer advanced from 21 to 23 records.
The quorum cancelled the reservation, denied the stale target claim
and released the reservation. The harness revoked source storage
during cleanup after source exit. No destination storage grant,
commit or dispatch occurred. Scratch was removed and zero children
remained. The disposable patch was reversed and hashes rechecked.

Replay refused missing retry, wrong reason, altered delay, early
suspension, asserted timer on acceptance, wrong attempt count,
duplicate and mixed-policy inputs. The previous fence, clock and
parallel seed series retained functional success and timing misses.
The new option with no fence, damage mode or busy storage was denied
before boot. Offline xtask passed 309 unit and two integration tests.
The ignored SATA write test passed separately. Make test-host and
policy-check passed with optional remoteos-sdl unavailable. No new
board gate or hardware qualification ran. M6 remains open.

### December 21 · verify previous RAM during source stop

[Reproduction](receiver.md#read-the-previous-ram-pass-during-source-stop)
· [compact transfers](dec21/stop-read/direct)
· [series](dec21/stop-read/series.json)
· [source overlay](dec21/stop-read/source.sha256)

Three concurrent independent QEMU transfers on madmax used the
same AArch64 seL4 topology, 512 MiB Buildroot guest, clock workload,
IPC load, direct pre-copy, local quorum and context retry policy as
the previous series. All passed functional checks including complete
frozen RAM comparison, FP state, disk fencing, TCP continuation and
release. All dispatched in under five seconds. Only O3v4UY met the
exclusive application deadline. The series command returned nonzero.

| Run | Minimum stop overlap (ms) | Dispatch (ms) | Callback (ms) | Max observed disk visibility gap (ms, rounded) |
|---|---:|---:|---:|---:|
| O3v4UY | 186.627 | 3482 | 4638.472 | 5236 |
| v120N9 | 203.809 | 3572 | 5116.485 | 6033 |
| S0nGGu | 200.116 | 3985 | 5440.057 | 6517 |

No sampled clock regression occurred. The largest interval was
1032.308144 ms of guest time. The visibility gaps include writer
scheduling and sampling. Even the fastest callback does not establish
a five-second disk guarantee. A separate [pilot](dec21/stop-read/pilot)
recorded 5203.615 ms before the admission and replay edits
([overlay differences](dec21/stop-read/pilot-overrides.sha256)).

[One byte of damage](dec21/stop-read/damage) produced a guest RAM
digest mismatch. The test observed source write denial and just two
online passes. No frozen pass, ownership stage or commit appeared.
Cleanup removed scratch and reported no children. The injection was
reversed and input hashes rechecked. A real loss here could still
require recovery from a previously durable copy.

Replay denied a missing read, changed prior digest, zero overlap,
duplicate workload and mixed modes. Existing context, fence and
clock series retained their functional and deadline results. Busy,
comparison and stock stream combinations were rejected before boot.
Offline xtask passed 309 unit tests and two integration tests. The
ignored SATA write test passed separately. Make test-host and
policy-check succeeded with remoteos-sdl absent. The board gate was
not repeated. No physical tests ran. M6 remains open.

### December 21 · rebuild after a fenced pre-copy mismatch

[Procedure](receiver.md#rebuild-a-damaged-ram-image-from-the-fenced-source)
· [series](dec21/reseed/series.json)
· [transfers](dec21/reseed/direct)
· [source overlay](dec21/reseed/source.sha256)
· [injected file override](dec21/reseed/damage-overrides.sha256)

Three fresh concurrent single-vCPU AArch64 QEMU/seL4 transfers on
madmax used the same Buildroot clock probe, native IPC load, 512 MiB
RAM, private disk, quorum and context retry policy as the stop-read
trial. All three detected the one-byte discrepancy after source
storage revocation, replaced 131072 pages and matched the separate
QMP dump before source exit. Each passed the later seed verification,
VMM re-export, TCP, FP, clock, disk and release checks. None met the
application deadline. Series replay produced functional true and
returned a deadline error.

| Run | Full third pass (ms) | Third pass to QMP confirmation (ms) | Dispatch (ms) | Callback (ms) | Disk records acknowledged |
|---|---:|---:|---:|---:|---:|
| XOu9uF | 401.210 | 416.791 | 4237 | 5569.136 | 24 |
| UwTjjr | 586.977 | 403.473 | 5623 | 6922.025 | 25 |
| NJtDOy | 410.491 | 401.969 | 4015 | 5397.100 | 23 |

QMP confirmation intervals include log and scheduling costs. No
backwards step was sampled. The [undamaged run](dec21/reseed/ordinary)
wrote 33 pages in the third pass, skipped rebuilding and took
5037.516 ms to callback. The [earlier injected pilot](dec21/reseed/pilot)
took 7303.574 ms before adding the replay and component assertions
([overrides](dec21/reseed/pilot-overrides.sha256)).

The [strict control](dec21/reseed/strict) refused the same prior
damage. [Repeated corruption](dec21/reseed/second) failed the full
copy readback ([overrides](dec21/reseed/second-overrides.sha256)).
Both stopped without publishing a frozen pass or granting destination
ownership. Their test harnesses returned nonzero, removed scratch
and reported zero remaining children.

Replay rejected a missing rebuild decision, a contradictory observed
digest, one omitted page, a wrong QMP hash, equal pre-repair hashes
and a mixed ordinary/rebuilt cohort. The earlier stop-read, context
and fence series replayed with functional success and deadline misses.
Busy storage, comparison source and stream combinations were refused
before boot. Offline xtask passed 309 unit tests and two integration
tests. The ignored SATA write test passed separately. Make test-host
and policy-check succeeded with optional remoteos-sdl absent. No
target code changed. No new physical or full board gate ran.

[Source loss](dec21/reseed/lost) after the complete overwrite and
first 32 MiB of QMP validation returned broken pipe, with no final
reference, authority stage, commit or dispatch. Cleanup removed
scratch and left no children. See [fault inputs](dec21/reseed/lost-overrides.sha256).
The test patches were reversed in disposable trees and hashes checked.
The controller cannot automatically restore execution once that
source is gone. M6 and crash recovery remain open.

### December 21 · source process loss during RAM confirmation

[Procedure](receiver.md#source-emulator-loss-with-retained-host-memory)
and [source hashes](dec21/witness/source.sha256) for the opt-in
stop-witness path on Linux with QEMU 10.2.1 TCG, AArch64 Buildroot,
512 MiB guest RAM and transferred storage. Each trial damaged one
byte of the receiver seed and killed source QEMU after the first
32 MiB of frozen QMP readback. The [pilot](dec21/witness/pilot)
returned a callback at 6551.076 ms before the series checker update.
The [three fresh runs](dec21/witness/direct) each confirmed source
exit, checked the original prefix and the full RAM digest through a
separate stopped reader, then closed it before staging. Each recorded
23 acknowledgements, no observed HTTP retry and zero backwards clock
samples. The verifier interval runs from confirmed exit to verified
readback and is part of the transfer.

| Trial | Verifier ms | Dispatch ms | Callback ms |
|---|---:|---:|---:|
| 3OFXp6 | 503.605 | 3917 | 5209.576 |
| Hdi4Jx | 490.866 | 5584 | 7417.964 |
| qhMJsD | 482.341 | 4114 | 5325.540 |

[Series replay](dec21/witness/series.json) passed functional checks
and failed the strict five-second callback test in all three cases.
Replay rejected duplicate runs, mixed policies, a removed verification
event, changed PID, signal or prefix, writable mapping and a reader
reported still alive.

[Strict mode](dec21/witness/strict) and [loss before the first
span](dec21/witness/early) failed with broken pipe.
[Retained memory corruption](dec21/witness/tamper) failed with
original QMP prefix mismatch. No control staged, granted a destination
writer or dispatched. All three cleaned scratch and left zero children.
The witness directory records pilot, loss (also strict), early and
tamper source overrides. The reseed loss patch was re-anchored for the
current indentation. Historical results use the version at abf5f6900b.
Fault patches were reversed in disposable trees and current input hashes
checked after restoring the pilot checker.

Offline xtask passed 310 unit and two integration tests. The ignored
SATA test passed separately. Make test-host and policy-check passed
with optional remoteos-sdl absent. Busy storage, comparison source
and stream options were rejected before boot. Reseed, stop-read and
context-retry series retained functional passes and deadline misses.
Only host qualification code changed. No full board gate ran.
The controller, Linux host and backing memory survived. Host loss,
controller loss, physical fencing and the M6 deadline remain open.

### December 21 · kernel seals after source exit

[Procedure](receiver.md#kernel-seals-for-retained-board-memory)
and [source inputs](dec21/sealed/source.sha256) for QEMU 10.2.1
TCG AArch64 Buildroot on Linux. The [pilot](dec21/sealed/pilot)
returned a callback at 5675.413 ms. Its source differs in the test
fixture and offline series checker. The measured trials include the
same one-byte seed corruption and source death after a 32 MiB QMP
prefix as the preceding experiment. Overrides in the sealed directory
identify injected and pilot sources.

An [outstanding writable mapping](dec21/sealed/aliasseal) produced
EBUSY. A [write attempt](dec21/sealed/writeseal) after sealing
returned EPERM. Neither reached verifier launch, staging, writer
grant or dispatch. Both removed scratch and left zero children.
[Busy storage, stream and comparison options](dec21/sealed/options.jsonl)
failed before any launch.

The first host test opened a write-only descriptor for a readable
shared mapping and failed at mmap. With read-write access the kernel
denied sealing until unmap and denied the old writer after sealing.
Offline xtask passed 311 unit and two integration tests. The ignored
SATA write test passed separately. Make test-host and policy-check
succeeded. Only the host harness changed. No full board gate ran.

[Three fresh runs](dec21/sealed/direct) and their [series replay](dec21/sealed/series.json)
passed functional checks. Each confirmed a sealed independent 512 MiB
read, no HTTP retry and zero backward clock samples. The verifier
interval includes sealing, from confirmed source exit through reader
completion. The FIN to SYN interval covers download close to callback
connection start.

| Trial | Verifier ms | Dispatch ms | FIN to SYN ms | Callback ms | Acknowledgements |
|---|---:|---:|---:|---:|---:|
| E0VqEU | 551.430 | 4349 | 1719.298 | 6305.387 | 23 |
| PNpn6J | 548.908 | 4188 | 1155.415 | 6117.826 | 24 |
| S36V1T | 511.166 | 4430 | 1617.996 | 6353.925 | 23 |

All callbacks missed the five-second target. The concurrent trials
do not isolate the cost of sealing. Replay rejected missing and false
seal evidence, a mixed sealed and legacy cohort, missing verification,
altered PID, prefix, signal, mapping or live-reader state. The earlier
unsealed cohort replayed with the same functional success and deadline
failure. After reversing injections and refreshing the pilot test and
checker, all six disposable trees matched the source input hashes.
M6, controller and host loss remain open.

### Pi board selection and refreshed diagnostic disks

December 21, Linux x86-64, QEMU 10.2.1 TCG. Follow the
[desktop kit procedure](runbook.md#full-hd-desktop-rehearsal) and
[SD refusal procedure](arm-checkpoint.md#pi-sd-rejection-on-another-board).
The kit still contains boot diagnostics. No cluster agent, installation
onto a device, physical boot or new proof claim follows from these tests.

The archived kit's own Pi U-Boot read the intact Pi 5B diagnostic
through MMC on raspi4b, verified the payload, jumped and
[aborted](dec21/pi-board/legacy-abort.txt) at 0x107d001030. QEMU
refused a read-only SD drive. Private snapshots let the firmware use
the emulated card without modifying the underlying disk. The first
recipe used a conjunction that scripts/config expanded incorrectly.
The exact command assertion stopped that build. The corrected recipe
compares one scheme and type string. The [selector check](dec21/pi-board/selector.txt)
copied that condition from the generated configuration into the real
Pi U-Boot prompt with echo branches and temporary variables. Only
1:0x17 selected. The Pi 4 values, scheme zero and missing fields
were denied. Initial stdin probes timed out through a local timeout
wrapper. Using /usr/bin/timeout preserved stdin. No variable was saved
and the selector check issued no go command.

| Snapshot | Observation before QMP quit |
|---|---|
| [Intact](dec21/pi-board/sd-board.serial.txt) | 2813332 bytes read, hash matched, wrong board refused |
| [Missing](dec21/pi-board/sd-missing.serial.txt) | FAT load refused |
| [Changed byte](dec21/pi-board/sd-changed.serial.txt) | Exact-length read with expected and altered digests verified |
| [Added 512 bytes](dec21/pi-board/sd-extended.serial.txt) | Read capped at 2813333 bytes and length refused |

[SD events](dec21/pi-board/sd.jsonl) retain the bootloader, DTB,
base and per-case hashes. Serial excerpts omit terminal controls and
countdown. The old desktop kit failed deployment rehearsal before
export. The Pi 4 refusal log failed physical capture intake. No
physical acceptance is inferred from testing the revision expression.

Two early builds passed the SD controls but [stopped at provisioning](dec21/pi-board/refused.jsonl)
because current PC99 output differed from the archive. The root task
and build inputs had changed since the previous desktop kit. All three
runs (8Pdd3W, BooTe0, XD1SPa) reproduced the [same diagnostic hashes](dec21/pi-board/diagnostic.sha256).
The ARM virt companion was also reproducible. The new pins admit these
builds for survivor tests. Older Pi partitions are ineligible.
The independent [provision run](dec21/pi-board/provision.json) used
the second pair. The [desktop kit](dec21/pi-board/kit.json) used
the third. Its [USB trial](dec21/pi-board/desktop.jsonl) used 8 GiB,
eight emulated EPYC-Milan-v2 CPUs and 1080p display validation with
no UART or debug console. The two 64 MiB SATA and NVMe test disks
remained unchanged.

[Kit build inputs](dec21/pi-board/inputs.sha256) and
[firmware](dec21/pi-board/firmware.sha256) identify the tested overlay.
The [final inputs](dec21/pi-board/final.sha256) add one ordinary
resolution PC99 survivor disk and FAT pin. That separate build
(Akp8Bw) passed [offline provisioning](dec21/pi-board/standard-provision.json)
and [rehearsal](dec21/pi-board/standard.json) using the second ARM pair.
The final host tools [exported](dec21/pi-board/export.json) the full HD
kit and checked [both raw files](dec21/pi-board/readback.jsonl).
[Transport checksums](dec21/pi-board/kit.sha256) cover the retained tar
and kit manifest. The [receipt](dec21/pi-board/kit-provision.json)
binds archives and [raw checksums](dec21/pi-board/raw.sha256).
GPT GUIDs can differ on a fresh provisioning run.

[Node admission](dec21/pi-board/nodes.json) used the first pair,
with five boots, two restarts and clone denial. The second exercised
[four gateways](dec21/pi-board/gateways.json) with two kills and
two rotations, and [guest I/O](dec21/pi-board/guestio.json) with a
lost creation reply, slot release and three stale-handle denials in
the completed case. This uses local supervised emulators and the
separate ARM virt inputs. The Pi disk cannot run those tests.

A second [guest lifecycle test](dec21/pi-board/guest.json) and
[cold recovery](dec21/pi-board/guest-recover.json) used the retained
XD1SPa companion pair and final host tools. The replacement inherited
a sector from its parent. These results concern local process loss,
with no migration or physical membership. The separate [compressed
readback](dec21/pi-board/compressed-readback.jsonl) reproduced the raw
disk hashes. A fresh extraction of the retained tar passed all manifest
checks. Both exact-capacity file sizes are examples for emulation only.

The first gate stopped on Rust formatting. After formatting, the
old Pi receipt fixture failed because it still expected acceptance.
The parser test now requires refusal of that receipt and constructs a
positive parser input separately. The real qualification runs above
check actual disks. Final offline xtask ran 312 unit tests and two
integration tests successfully. The ignored identical SATA write test
passed through make qualification-desktop-write. Make test-host and
policy-check passed.

[Host versions and tests](dec21/pi-board/host.txt) record the
incremental base. Local builds overlaid the listed files on that
checkout. The overlays cover all tracked changes outside documentation
between that base and 0b1f4a7fd6. The [earlier gate](dec21/pi-board/early-gate.txt)
ran after the parser fixture fix and before refreshing the PC99 pins.
The 45 lines are selected board markers from make gate. The
[separate transport rehearsal](dec21/pi-board/rehearse.json)
used the retained companion pair and independently saved receipt.
Both [published raw files](dec21/pi-board/raw-readback.txt) passed
sha256sum after copying to shared storage.

The separate [offline Pi build](runbook.md#reproduce-the-pi-diagnostic-from-the-retained-inputs)
used only the [retained inputs](dec21/pi-board/offline.sha256) and
host tools. Both generated U-Boot configurations, the Pi disk and
the virt loader [matched byte for byte](dec21/pi-board/offline-output.sha256).
The pinned upstream host utilities emitted discarded qualifier and
nonnull comparison warnings. The loader binaries were unmodified
after the build. This local copy provides no distribution clearance.

The [desktop input gate](dec21/pi-board/gate.txt) also exited zero
with 45 board markers including two-guest routing and durable
reconciliation. Both full gate runs used the same target sources.
The last ordinary-resolution host pin addition was covered by host,
provision, readback and rehearsal tests without a third full gate.

### December 21 · disk-backed membership and managed recovery

[Procedure](runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery)
and [source overlay](dec21/native-disk/inputs.sha256). These local
incremental runs used checkout 286709131b2d15fed5b596f61eff1c4a9a7b9257
with the listed inputs overlaid from the working tree based on d7edebae21.
The PC used a private copy of the XD1SPa raw export on Q35, EPYC-Milan-v2,
8 GiB, OVMF, debug port and 1920 by 1080 VGA. ARM used one Cortex-A57
on virt with virtualization enabled, 2 GiB, PCI boot disk and U-Boot
2024.07. Both used QEMU TCG on one Linux host. No physical devices.

|Run|Suite elapsed|Observed outcome|
|---|---:|---|
|[Lucyoe](dec21/native-disk/nodes.json)|92.704 s|Five boots, live clone denied, leader lost, minority pause denied and each board killed and replaced. [Events](dec21/native-disk/nodes.jsonl)|
|[2q3imE](dec21/native-disk/gateways.json)|71.905 s|Two gateway kills and credential rotations. ARM listed guests after PC gateway loss. PC QMP remained responsive after ARM gateway loss. [Events](dec21/native-disk/gateways.jsonl)|
|[WUNwww](dec21/native-disk/io.json)|132.659 s|Managed Buildroot slot, lost reply, fresh replacement volume, network and storage checks. [Events](dec21/native-disk/io.jsonl)|
|[NBWfvm](dec21/native-disk/recovery.json)|129.781 s|Cold replacement inherited one record, added two and completed suspension, resume and teardown with three stale denials. [Events](dec21/native-disk/recovery.jsonl)|

Each run includes firmware construction, six [boot refusals](dec21/native-disk/serial.txt),
a private three-voter mTLS cluster and final disk and firmware hashes.
All four guardians reported zero remaining children. Elapsed times include
setup and cleanup. No migration downtime can be inferred. The PC supervisor
uses QMP and an emulated diagnostic port. ARM control requests use CC in
the gateway and guest suites. QMP, CC sockets and credentials are host
controlled. The [recovery launches](dec21/native-disk/recovery.commands)
use no direct loader injection. RUN and TEMP abbreviate private paths.
The guest received a new identity and connection. The original 64 MiB
store retained its full digest, while the replacement was checked byte
by byte against the three expected records and zero padding.

The [negative record](dec21/native-disk/negative.jsonl) preserves the
initial working-directory failure and two length failures. Passing -C
to Make fixed the harness overriding the launch directory. Per-build
size checks replaced fixed managed lengths. Seven PC input refusals
covered missing, malformed, orphan and incorrect hashes, a short disk,
a symlink and a changed boot partition even with a matching disk hash.

Both [archives](dec21/native-disk/archives.sha256) passed fresh extraction
and checksum checks. The [managed archive](dec21/native-disk/managed.sha256)
rebuilt byte-identical disk, firmware and configuration. The smaller
[companion](dec21/native-disk/arm.sha256) uses the earlier membership
recipe. Both are development signed and lack production entropy in this
test. The empty-registry profile reports the expected missing runtime
block device. The managed profile sees 131072 writable sectors.
No claim of Pi compatibility, HP boot, cross-ISA migration, external
storage fencing or production secure boot follows.

[Fault injections](dec21/native-disk/storage-faults.jsonl) changed
the source before recovery and the last byte of a replacement volume.
The source digest failed with no second ARM launch. The destination
scan rejected chunk 1023 and the quorum retained the slot. Both
guardians cleaned up. The guest tests used no physical storage.
The local [host checks](dec21/native-disk/versions.txt) included
312 xtask unit and two integration passes. The ignored identical-write
test passed separately through make qualification-desktop-write.
Make test-host and policy-check passed with remoteos-sdl absent.
The [direct suites](dec21/native-disk/direct.jsonl) passed. The direct
guest I/O row uses the [earlier inputs](dec21/native-disk/membership.sha256)
before the managed disk addition. The other four direct rows use the
final sources. The [first board gate](dec21/native-disk/early-gate.txt)
ran on [intermediate host tools](dec21/native-disk/early-gate.sha256)
and the same target sources.

### December 21 · independent initrd and transfer regressions

[Intel VMX](dec21/native-disk/initrd.json) passed on the i9-14900KF
lab host with 1 GiB guest RAM. [Firmware lengths, hvc0 and ring 3](dec21/native-disk/initrd.txt)
cover a padded 228806140-byte initramfs. This separate control does
not qualify a stock archive of every size. The read-only PCI runs
[NixOS 26.05](dec21/native-disk/nixos-load.json) and
[Rocky 9.9](dec21/native-disk/rocky-load.json) completed 72 and 89
cycles over 60195 and 61310 ms respectively. Console and sample file
hashes matched the receipts. Sequence, elapsed time and guest uptime
increased across each sample stream. These were media workloads on
Intel nested KVM. Neither installed a system or tested AMD SVM.

Use [the large archive and ARM transfer procedure](runbook.md#repeat-the-large-archive-and-arm-transfer-checks).
For the three additional pre-copy trials run the following independently
in a writable local checkout with the same QEMU, SDK, nbdkit, etcd and
Buildroot dependencies. Do not apply any source fault patches.

```sh
/usr/bin/timeout -k 15 530 make qualification-checkpoint-fp-precopy \
  AOS_FP_SOURCE_RAM=file AOS_FP_STORAGE=transfer \
  AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 AOS_FP_VERIFY=parallel \
  AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read AOS_FP_BACKOFF=context
```

These ARM runs use direct instrumented boards on one Linux machine,
separately from installed cold recovery. [Mismatch](dec21/native-disk/mismatch.json)
produced [failed promotion transactions](dec21/native-disk/denied.json)
with no dispatch. The controller and local storage remained available.
The [selected receipts](dec21/native-disk/moves.jsonl) pair each v7
export with its readback. The format remains scoped to the controlled
cut with restorable false. The live test uses a staged receiver.
No standalone snapshot restore or cross-ISA transfer is implied.

|Trial|Final stop bounds, s|Dispatch, s|Application, s|Write visibility gap, s|Acknowledged|
|---|---:|---:|---:|---:|---:|
|gXxge1 transfer|3.563–3.776|4.128|6.330|6.595–6.605|24|
|QZXk5e busy|4.542–4.754|7.893|9.796|8.323–8.333|24|
|KaeSBv pre-copy|2.887–3.074|3.074|4.281|5.114–5.124|22|
|XLq2r4 pre-copy|3.413–3.718|3.785|7.042|6.801–6.811|25|
|lJn3fj pre-copy|3.160–3.349|3.349|5.128|5.492–5.502|22|

Values are rounded to milliseconds. Final stop brackets the last
suspension and activation handshakes. Dispatch and receipt include
earlier retry delays. Visibility covers consecutive observed writes
across the cut. All five trials matched CPU, FP, interrupt, device
and 512 MiB RAM readback and released ownership. No HTTP retry was
observed for the held response. Pre-copy observed no backward guest
clock samples. Its largest intersample gaps were 304, 1163 and 617 ms.
The host ran concurrent tests. Only one trial met both five-second
targets. M6 remains open. These data establish neither uninterrupted
execution nor a performance guarantee for arbitrary guest software.

The [final full gate](dec21/native-disk/gate.txt) passed with
`make gate QEMU_TEST_TIMEOUT=300` on the final source overlay.
The 45 board markers covered 25 AArch64, ten generic x86 and ten
RISC-V checks, including two-guest VNET routing and durable
reconciliation. Existing warnings included unused declarations,
VMM macro redefinitions and possible truncation of a test diagnostic.
The [shared export rerun](dec21/native-disk/shared.json) also passed
five boots and two replacements in 140942 ms reading pc99.raw directly
from the retained shared path before staging.

### December 21 · portable disk lab and supervisor loss

[Runbook](runbook.md#disk-lab-without-a-checkout) and
[receipts](dec21/portable/). All times below measure the full scenario,
including setup, on one Linux development host. The Q35 and ARM virt
topology matches the disk lab above. Both generations used the
[firmware and disk command lines](dec21/portable/restore.commands)
with private path prefixes abbreviated. [Serial excerpts](dec21/portable/serial.txt)
show the two PC manifest checks, both U-Boot image and loader checks,
and guest block and network traffic. No direct loader injection or
OS rebuild was observed in the extracted runs.

Two incremental builds of the [archive](dec21/portable/archive.sha256)
in the same directory compared byte for byte. This does not establish
reproducibility on other build hosts. A private copy with a changed
managed firmware byte failed packaging. An extraction outside Git
passed both member manifests and expanded to the pinned 8000000000
byte PC disk. Runtime PATH contained only the tools in
[versions.txt](dec21/portable/versions.txt). Separate [refusals](dec21/portable/refusals.txt)
covered profile swaps, a foreign disk, a missing loader, a loader link,
firmware corruption, changed guest TOML, an unrelated suite and absent
PC selection. The last two failed before evidence allocation.

|Extracted run|Seconds|Checked outcome|
|---|---:|---|
|[Membership](dec21/portable/unpack-nodes.json)|66.355|Five boots and clone denial|
|[Gateways](dec21/portable/unpack-gateways.json)|50.261|Two kills, two rotations, no lost command retry|
|[Guest I/O](dec21/portable/unpack-guest-io.json)|93.359|Buildroot guest created, exercised and destroyed|
|[Guest recovery](dec21/portable/unpack-guest-recover.json)|91.822|Cold restart with retained disk state|
|[Claimed](dec21/portable/proof-claimed.json)|44.727|Supervisor killed, no restart, slot held|
|[Written](dec21/portable/proof-written.json)|64.399|Supervisor killed after I/O, slot held|
|[Restore](dec21/portable/unpack-restore.json)|101.419|New job, inherited sector, three stale denials and release|

The [restore events](dec21/portable/unpack-restore.jsonl) record SIGKILL,
seven distinct reaped children, the same three voters, term 2 to 3,
credential renewal, quarantine, file comparisons, publication and new
boot identities. The source remained unchanged. The new guest used a
private 64 MiB copy and a new connection. RAM and vCPU state were lost.
No downtime, transparent migration or host fencing result follows.

All five injected errors returned failure with zero remaining children
and scratch removed. No publication transaction or replacement gateway
appeared. A [changed claim](dec21/portable/proof-changed.json) blocked
retirement. [Guest damage](dec21/portable/proof-damage.json) failed at
chunk 1023. A changed [PC disk](dec21/portable/proof-desktop.json),
[ARM disk](dec21/portable/proof-boot-disk.json) or
[firmware](dec21/portable/proof-firmware.json) failed after quarantine.
Adjacent JSONL files retain selected events in append order. Nested
process timestamps use separate origins.

The [source build](dec21/portable/last-restore.json) passed in 140.041 s.
[Direct recovery](dec21/portable/regress.json) passed in 93.069 s with
AOS_OBSERVER_BOOT=/invalid and AOS_GUEST_CUT=invalid in the incoming
environment. The [overlay](dec21/portable/inputs.sha256) lists inputs
on checkout 286709131b2d15fed5b596f61eff1c4a9a7b9257 from work based
on 65a35a4976. Host tests, source restore and the final gate used the
same Rust and target inputs before adding LAB.md, lab.sha256 and the
packaging target ([earlier Make input](dec21/portable/gate-make.sha256)).
The package itself and direct regression used the complete overlay.
The host and policy checks passed with optional remoteos-sdl absent.
Cargo test --offline -p xtask passed 312 unit tests and two integration
tests. Make qualification-desktop-write passed the ignored case separately.

An [earlier overlay](dec21/portable/early.sha256) failed the functional
[peer deadline](dec21/portable/early.txt) after the last visible peer
087. A separate make test-child-spawn QEMU_TEST_TIMEOUT=300 on that
overlay failed after peer 001. These log positions do not identify
the failing sample. Three scratch repetitions adding a print only on
the failure path passed, so there is no measured duration for either
miss. No timeout or scheduler setting was relaxed. Reproduce the
original test under simultaneous emulator load. The cause remains open.

[Timing records](dec21/portable/timing.jsonl) give ticks at 62.5 MHz.
In the final gate the longest traced peer sample was 990.409 ms. Direct
tracing reduced the reciprocal median rate by 75.41%, outside the cost
target. A separate make test-trace-batch QEMU_TEST_TIMEOUT=300 on the
[4% profile](trace-batch.md) passed 100 pairs of 64 calls with 2.76%
median rate loss and 45.50% lower measured p99. Its single-call probe
still missed the cost target. This one trial cannot establish a
scheduler guarantee or general tracing overhead.

Five [additional portable refusals](dec21/portable/extra.jsonl) used
the managed profile. The I/O suite rejected an unknown loss stage,
restore combined with disk damage, and an all-zero 64-digit PC pin
before the first gateway boot. With supervisor loss unset, use
AOS_CLUSTER_GUEST_DAMAGE=source for cluster-guest-recover and
AOS_CLUSTER_GUEST_DAMAGE=disk for cluster-guest-io. The [storage
events](dec21/portable/storage.jsonl) show source rejection before
the second ARM boot (the gateway directory was created but empty)
and chunk 1023 rejection after a last-byte change to the replacement
disk. The latter retained the slot. All five guardians cleaned up.

The [final gate](dec21/portable/gate.txt) exited zero with
`make gate QEMU_TEST_TIMEOUT=300`. It recorded 25 AArch64, ten x86
and ten RISC-V passes, including [71 two-guest network checks](dec21/portable/network.txt).
Track default deadline misses and repeated costs.

### December 21 · UEFI installation

The [three Make scenarios](runbook.md#usb-firmware-inventory-and-diagnostic-installation)
ran under QEMU 10.2.1 TCG on one Linux host. Each used a new set of
private regular files, xHCI boot media, no NIC and private variable
snapshots. OVMF used q35 and an EPYC-Milan-v2 CPU proxy. AAVMF used
virt and Cortex-A57. CPU feature warnings remain. No hardware or
firmware was modified. The [image hashes](dec21/installer/media.sha256)
cover the local raw and compressed copies. The two initial inventory
builds and the final one compared byte-identical. Both final fixed
writer builds compared byte-identical. These are local repetitions,
not a guarantee across toolchains.

|Trial|Total time|Observation|
|---|---:|---|
|[Inventory](dec21/installer/screen.json)|70.513 s|Both architectures reported the 101187072-byte USB disk. The 1920×1080 x86 display with serial disabled matched the reviewed screen including SATA, NVMe and both USB capacities. [Console](dec21/installer/screen.txt) and [drive counters](dec21/installer/screen.jsonl)|
|[Fixed writer](dec21/installer/final.json)|128.273 s|x86 firmware provisioned an 8000000000-byte USB PC disk in 12.433 s and a 16000000000-byte USB Pi disk in 18.355 s. ARM firmware reproduced the Pi disk on virtio in 17.184 s. Times include firmware launch and shutdown. [Commands](dec21/installer/final.commands)|
|[Second fixed build](dec21/installer/again.json)|127.594 s|Same installer and output disk hashes in another checkout|
|[Measured-size path](dec21/installer/custom.json)|71.605 s|101187072-byte PC and 108004864-byte Pi test files ended in 3584 and 1536-byte partial pages. The new PC GPT and both filesystems passed inspection. [Events](dec21/installer/custom.jsonl)|

The [fixed events](dec21/installer/final.jsonl) record separate PC boots
with and without debugcon and UART. The Pi firmware reader obtained
2813332 bytes from FAT. It did not execute the Pi payload. The [writer
transcript](dec21/installer/final.txt) shows refusal of absent, stale,
wrong-size, read-only, ambiguous and occupied targets. QMP observed zero
write or discard operations to those targets and the boot and internal
disks. For both injected I/O errors the first page remained intact.
A failed read during revalidation and a failed header write each produced
one matching error counter. Each subsequent boot refused the incomplete
target without further writes. The guardian removed scratch with zero
remaining children. These checks cannot model torn physical writes.

The [earlier failures](dec21/installer/early.jsonl) include OVMF omitting
the second drive until explicit boot indexes were added. Adding a second
enrollment read caught a fault injector that armed on body writes but
failed the next sector-zero read. The corrected cases explicitly select
read or write. One scratch inventory build also failed to compile with
a stale qualification module. Restoring the source overlay fixed it.
[Input refusals](dec21/installer/refusals.jsonl) cover missing and wrong
pins, unexpected kit input, changed or wrong-length GNU-EFI source and
invalid capacities. Those preflight runs preceded the final fault split.

[Tool versions](dec21/installer/versions.txt) start with the working-tree
base and the local incremental checkout base. The [overlay](dec21/installer/inputs.sha256)
identifies the final inputs. The first fixed run omitted two unused
portable lab documents, LAB.md and lab.sha256. The repeat used the
complete overlay. The [full gate](dec21/installer/gate.txt) on the
[initial USB implementation](dec21/installer/gate-inputs.sha256)
passed 45 board checks and [71 network checks](dec21/installer/network.txt)
with make gate QEMU_TEST_TIMEOUT=300. Later changes to the offline
programs and host harness used their own end-to-end tests above.
Final make test-host policy-check passed with optional remoteos-sdl
absent. Cargo test --offline -p xtask passed 312 unit tests and two
integration tests. Make qualification-desktop-write passed the ignored
test separately.

The writer installs diagnostic media only. Physical boot, onboard
network and storage drivers, production authority and cluster enrollment
are open. No guest migration or availability result follows.

### M6 bounded direct RAM hashing · December 21

[Reproduce](receiver.md#direct-sweep-timing) with the [inputs and
controller receipts](dec21/hash-pipeline/README.md). One Linux host,
QEMU 10.2.1, independent AArch64 boards and guest-only v7 transfer.
These are concurrent lab measurements. No target image changes.

| Three runs per variant | Median frozen scan ms | Dispatch ms in run order | Application receipt ms | Under 5 s |
| --- | ---: | --- | --- | ---: |
| Baseline | 422.959 | 3737, 3490, 3349 | 5421, 5063, 4927 | 1/3 |
| Source worker | 348.624 | 3287, 6293, 3502 | 4868, 9306, 5164 | 1/3 |
| Worker and bounded token window | 335.839 | 3278, 3335, 5757 | 5399, 4570, 7487 | 1/3 |

All nine transfers passed the functional checker. All three series
failed the application deadline. Dispatch uses the recorded millisecond
field. Callback times above round to nearest ms. The combined variant
gave a 20.6% lower observed median scan. Its final suspension bounds
across runs spanned 3.088–3.609 s and write visibility upper bounds
were 5.308, 5.378 and 6.305 s. The last run needed nine attempts,
with 2.149 s before the last stop request. The 9.306 s worker-only
outlier also needed nine attempts. Host scheduling was uncontrolled.

Both comparison exports matched frozen QMP reads. The QMP-only
transfer also passed. Both byte flips failed receiver verification.
Both one-page caps stopped before page two with a surviving source.
Storage mismatch stopped with staged ownership. None of those five
refusals dispatched. All 17 runs removed scratch and left zero tracked
children. The [host tests](dec21/hash-pipeline/versions.txt) include
the separately selected SATA write test. The OS gate was not rerun
for this host change. M6 remains partial.

### M6 paced FP-context retries · December 21

[Commands](receiver.md#paced-fp-context-export-retries) and
[reduced traces and versions](dec21/context-pace/README.md).
One Linux host with overlapping groups. No change to target code.
The first five paced transfers failed retry coverage despite valid
guest receipts. A mixed-policy replay failed as required.

The 5.545 s paced callback followed six FP-context refusals.
Three waits changed. The controller requested 345 ms of sleeps
in total. The original policy would request 960 ms for exactly
those refusals. A different schedule can change which cuts are
available, so the difference cannot be counted as measured savings.
Rejected suspensions added 117–240 ms, followed by a final stop
bounded by 3.059–3.238 s. Dispatch took 3.867 s and the write
visibility gap upper bound was 5.979 s. The measured FIN to SYN
interval alone took 1.182 s.

The original policy run mEeovy exhausted twelve attempts after
four block refusals and eight context refusals. It cancelled the
replica, checked source progress and guest state and revoked storage
after shutdown. It failed the move and remains in the cancelled
directory. No dispatch or ownership commit occurred.

[All 14 attempts](dec21/context-pace/runs.tsv) include five original
and nine paced runs. Four original and all nine paced moves completed.
All 13 dispatched in less than five seconds. Only one original and
three paced callbacks met the deadline. Both complete replay groups
failed the timing gate with retry coverage satisfied. Two paced
first-attempt successes exceeded five seconds. Only one transfer
exercised the new waits, so this sample cannot establish an overall
speedup. All 14 cleanups reported no children and removed scratch.
Host and xtask checks passed, including the separately executed SATA
test. No target changes or new OS gate claim.

### M6 transaction wait telemetry · December 21

[Reproduction and traces](dec21/exit-wait/README.md).
Seven completed guest-only transfers, one polling cancellation.
All seven passed guest state checks and missed the five-second
application deadline. The median sum of twelve timed transactions
was 333.511 ms for polling and 349.305 ms for pidfd. The longest
pidfd move took eleven cut attempts, dispatched at 6.407 s and
received the application callback at 7.988 s. Both methods include
fresh authenticated processes and durable launch events.

The separate qualification-cluster run completed its local volatile
board transfer in 1867 ms from stop to running. It cannot establish
the guest-only timing target or physical multi-host operation.
Host tests, policy, 318 xtask unit tests, two integration tests
and the separately selected SATA test passed. No target code
changed. The full OS gate was not rerun.

The [storage mismatch](dec21/exit-wait/mismatch.json) failed transaction
13 with ownership still staged. No commit or dispatch followed.
All ten scenarios cleaned up their tracked children and scratch.

### M6 direct guest shell scheduling · December 21

[Reproduce](receiver.md#guest-shell-counters-on-direct-migration)
and inspect the [receipts](dec21/clock-job/README.md). Eight
concurrent QEMU transfers passed guest state, clock, storage,
TCP and ownership checks. All eight missed the five-second callback
deadline. Two also missed the dispatch deadline. Both priority
groups exercised retries and returned timing failure from Make.

| FP witness nice | Attempts to obtain a cut | Median shell wait during digest ms | Median host FIN to SYN ms | Callback range ms |
| --- | --- | ---: | ---: | ---: |
| 0 | 1, 5, 5, 8 | 299.832 | 1715.381 | 6292–8619 |
| +10 | 1, 1, 2, 6 | 184.075 | 1533.025 | 6130–7901 |

Attempt counts are sorted. The smallest guest wait was 92.495 ms
in a first-attempt +10 run. Its callback still took 6129.715 ms.
The shell counters exclude the run queue delays of its child
processes. The relay uses a separate time base. These small,
overlapping groups do not isolate the effect of nice or the cost
of instrumentation. Retain the unsampled workload as the baseline.

The checker refused mixed priorities and a copy of a trace receipt
with one ns added to digest wait. Earlier uninstrumented transfers
still replayed with their original timing failure. Direct
background-plain and trace with paced backoff were rejected before
voter launch. The host gate passed after formatting, 319 xtask
unit and two integration tests passed and the ignored SATA test
passed separately. No OS gate rerun for this host harness change.

### December 21 · ARM service retirement and refreshed paired media

The [test record](dec21/arm-turnover/README.md) includes failed pin
checks and [machine-readable results](dec21/arm-turnover/results.jsonl).
On the Microkit 2.3.1 debug image, observer channel 0 lost access and
child 4 faulted on the successor's page. Channel 1 then claimed epoch 2.
The [FAT boot](dec21/arm-turnover/fat.serial) took 261 ms through QMP
quit and the direct diagnostic took 161 ms in arm-GKUdrj. Deliberate
[overgrant](dec21/arm-turnover/overfresh.serial) and [omitted
reset](dec21/arm-turnover/stale.serial) both suppressed success.
The final offline arm-8lEnY1 rerun matched all five output digests.

The [kit](runbook.md#arm-worker-turnover-kit-hwwyu0) couples the PC99
survivor image with the new Pi payload. Whole-disk verification passed
on both published raw files. The UEFI rehearsal took 129874 ms including
failure controls, writes, readback and PC execution. The sized rehearsal
also passed. Inventory matched the expected 1080p screen. The Pi payload
was checked without execution on virt. Pi 4B tested refusal only.
No physical boot, cluster join, guest migration, native dynamic
reallocation or additional formal verification follows from these runs.

The final host suite passed make test-host policy-check and cargo test
--offline -p xtask with 319 unit tests and two integration tests. The
ignored disk test passed separately via make qualification-desktop-write.

[make gate QEMU_TEST_TIMEOUT=300](dec21/arm-turnover/gate.txt)
exited zero with 45 board passes and 71 two-guest VNET markers.
This run used the initial host overlay before pin updates. Its target
code matches the final diagnostic. The standalone ARM test exercises
the new diagnostic separately from the native OS gate.

### Direct clock comparison and independent ownership replay · 21 December

[Run records](dec21/plain-clock/README.md) and [times in microseconds](dec21/plain-clock/timing.jsonl).
Eight QEMU v7 transfers completed the guest and storage checks. The
baseline used the original witness with no shell sampling. The paired
trials kept nice +10 for the FP process. The final run included the
single-append logger. Dispatch and callback elapsed times include
refused context attempts and resumed work. They do not measure
continuous suspension. See final_stop for the last suspension bounds.

|Run|Attempts|Dispatch ms|HTTP callback ms|Upper bound on disk visibility gap ms|
|---|---:|---:|---:|---:|
|Baseline|1|3361|5178.084|5323|
|Plain 1|2|3601|4440.594|4963|
|Plain 2|7|4549|6422.270|5588|
|Plain 3|2|3137|4667.192|4985|
|Sampled 1|3|3715|5113.266|5791|
|Sampled 2|11|8638|10970.625|6629|
|Sampled 3|6|3911|6050.404|4695|
|Final plain|5|3490|4550.742|5078|

Both three-run series passed functional replay and retry coverage.
Each failed the strict callback gate, including one missed dispatch
in the sampled case. Adding the final run to plain preserved its
failure. All seven labelled records reconstructed the ownership cut.
The baseline passed single-record checks before duplicate rejection.
The old clock-job and hash-pipeline comparisons retained their timing
failures. No default change is justified by these samples.

The final host checks passed make test-host policy-check, 324 xtask
unit tests and two integration tests. The ignored SATA case passed
via make qualification-desktop-write. These were host tooling changes
and no OS gate rerun was performed for this increment.

### Split storage and CPU retry counters · 21 December

[Evidence](dec21/split-clock/README.md) and [series replay](dec21/split-clock/timing.jsonl).
Eleven direct v7 transfers passed guest, storage and ownership replay.
Only two callbacks arrived under five seconds. All three timing series
failed. The split option remains experimental.

|Group|Completed|Callback range ms|Under limit|Retry coverage|
|---|---:|---:|---:|---|
|Original context waits|4|5089–6162|0|Passed|
|Split, ordinary disk|4|4683–6811|2|Failed, no changed wait|
|Split, held then released|3|6654–7941|0|Passed|

Two released runs hit seven busy refusals before the first refused CPU
context. Both waited 23 ms on that CPU refusal. The prior schedule would
have requested 411 ms on attempt eight. This comparison holds the observed
sequence fixed. The ordinary split cohort never hit a busy refusal and
cannot establish a scheduling benefit.

A separate permanent hold forced twelve refusals and resumes, with
3501 ms requested waits. The original guest progressed, completed 17
records and retained its FP state. The controller cancelled the standby,
denied a stale grant, verified completion of the held write, revoked
storage after source exit and released the reservation. The cancellation
checker rejected six independently modified histories. Three series
controls were also rejected. Host and policy tests passed, including
326 xtask unit tests, two integration tests and the separately run
ignored disk case. This host-only change did not rerun the OS gate.

### VMM block drain generation, 21 December 2026

[Receipts, failures and source overlays](dec21/drain-clock/README.md)
and [reproduction](receiver.md#vmm-block-drain-observations). Partial M6
on the local AArch64 v7 QEMU and Buildroot profile. Seven unmodified
held-write attempts used the optional drain policy. Six migrated with
independent ownership replay. Each had one busy refusal and polled
for 0.932 to 0.942 seconds with the guest running. The fresh split
control had seven busy refusals. One concurrent drain run hit twelve
refusals and cancelled after source verification. CPU eligibility
remains a separate blocker.

All six successful callbacks missed the five-second deadline at 5.965
to 7.127 seconds. Dispatch took 4.700 to 4.916 seconds. In the three
sequential runs the final guest stop bounds spanned 2.839 to 3.268
seconds. These measurements differ from application interruption.
Neither a workload-independent improvement nor physical fencing follows.
Keep the existing default. Investigate the occupied interrupt slots and
post-dispatch guest scheduling before changing policy.

Two permanent holds cancelled after twelve refusals and eleven bounded
polls. Source checks verified 17 and 18 records. Suppressing the signal
timed out safely and still required a fresh cut. The first unarmed fault
exited before explicit release. After correction both hold modes
cancelled and denied a stale grant before final release. The checker
initially rejected the archived split schedule at refusal eleven. Its
corrected delay cap passed replay and the new CLI regression tests.
Five altered cancellation histories and four invalid series controls
were refused. Host and policy checks passed with 328 xtask unit tests,
four integration tests and the ignored disk test run separately.

The OS gate passed on the gate overlay with 45 board passes and 71
VNET markers. The specialized v7 tests above exercised the new code
path separately. All 24 archive, boot-kit and offline checks for the
existing HwWYu0 diagnostic media passed. These checks establish neither
physical boot nor installation of a cluster.

### Final paused receiver readback, 21 December 2026

[Evidence](dec21/receiver-backing/README.md) and
[commands](receiver.md#final-receiver-backing-scan). Partial M6 in
the trusted AArch64 QEMU v7 lab. On three paired comparisons, the full
file scan matched QMP and the source in every case. Reading 512 MiB
directly took 301–308 ms versus 399–403 ms via QMP on the same paused
receiver, a measured difference of 91–102 ms. Scans always ran in that
order. Two comparison callbacks missed the five-second limit including
one with ten attempts. The ordinary QMP control passed two of three
deadlines. The first file-only group passed three of three with
4.886–4.963 second callbacks and final stop bounds spanning 3.101 to
3.365 seconds.

The first damaged receiver failed before commitment. A second run
confirmed that the staged owner survived receiver death and both the
provider and QEMU denied writes. No restart was attempted. The series
checker rejected seven altered or mixed histories. Final host tests
passed with 329 xtask unit tests, four integration tests and one disk
test separately, plus test-host and policy-check. This controller-only
change did not rerun the generic OS gate.

The final file-only repeat also passed three of three, with 4.046–4.646
second callbacks and final stop bounds spanning 2.762 to 3.160 seconds.
Across all twelve intact transfers, replay verified functional results,
ownership and retry coverage. Both file-only series passed the deadline
check. QMP and paired comparison series returned failure as expected from
their measured misses. The six file-only trials do not establish an SLO
under sustained write pressure or on physical machines.

### Post-fence RAM repair, 21 December 2026

[Evidence and replay](dec21/receiver-repair/README.md) and
[commands](receiver.md#post-fence-ram-repair). Partial M6 on the
AArch64 v7 lab path. All three ordinary protected transfers and three
single-corruption repairs completed with guest continuity and independent
ownership replay. The replay checker verified 12 transactions from
storage revocation through dispatch intent on each ordinary transfer
and 16 on each repair. All six missed the five-second callback target.

|Profile|Private copy time|Repair step|Final guest stop bounds|Application callback|
|---|---|---|---|---|
|Protected|463–623 ms|Unused|3.549–4.653 s|5.274–7.961 s|
|Injected mismatch|551–638 ms|1.467–1.649 s|5.396–5.987 s|6.886–8.502 s|

The final stop bounds use host suspension and activation calls. Callback
time also includes retries and guest scheduling. The repair interval
includes both additional fence checks and full rereads. The invalid
copy and second receiver corruption each prevented commit, denied
writes and left the owner staged through receiver teardown. Eight
altered histories were rejected. Both prior file-only groups still
passed. The prior held-write group still failed its deadline.

The Rust suite passed 330 unit tests, four integration tests and the
separately selected disk test. Host and policy checks passed. Only the
host controller changed. These QEMU runs did not rerun the generic OS
gate.

### Receiver loss after import, 21 December 2026

[Evidence and replay](dec21/receiver-loss/README.md) and
[procedure](receiver.md#receiver-loss-after-import). Partial M6 and M7.
The first three injected receiver losses resumed guest traffic, then
failed at journal verification because the private replacement directory
had no source.raw. After correcting the source path all three fresh
replacements completed through revocation and capacity release. The
ordinary regression completed in 4.940 seconds to application callback.
Both corrupted input trials stopped before replacement with staged
ownership. No physical host or controller failure was injected.

Across the three corrected trials the interval from injecting SIGKILL
through a ready replacement measured 6.821–7.371 seconds. Final guest
stop bounds spanned 11.496–12.587 seconds and application callbacks took
13.122–14.771 seconds. All three missed the five-second deadline. Disk
visibility gap upper bounds were 13.642–14.869 seconds. Each trial
verified the original connection without an HTTP retry and checked
clock, memory, FP state, journal and full disk contents. Replay validated
16 control transactions per migration and rejected nine altered or
mixed histories. These measurements cover one injected precommit
receiver failure on the local v7 lab path.

Final checks passed 331 xtask unit tests, four integration tests, the
separate ignored disk test and host and policy checks. Both prior
file-only series still passed and both protected groups retained their
deadline failures. The host-only changes did not rerun the generic
OS gate.

### Reserved destination after imported receiver loss, 21 December 2026

Partial M6 and M7. [Evidence, versions and replay](dec21/reserved-receiver/README.md).
Four failed attempts exposed a grant file collision. After correction,
three direct v7 Buildroot transfers preserved the connection with no
HTTP retry, verified guest and volume state and released the extra slot.
The application gaps of 7.411 to 7.821 seconds missed the five-second
goal. The cold control took 14.230 seconds. Killing both destinations
ended with verified staged ownership and neither destination active.

The checker rejected ten altered or mixed histories. Final host
validation passed 332 unit and four integration tests, the separately
enabled SATA test and Make host and policy checks. No new generic OS
gate or physical trial ran.
Next profile the second RAM import and clock restore against the same
three-run deadline with both fences and the double-loss control.

### Parallel spare staging and readback, 21 December 2026

[Receipts and reproduction](dec21/parallel-spare/README.md). Partial M6.
Three v7 Buildroot transfers verified both RAM views, disk and guest
state after forced precommit receiver loss. None retried HTTP. Overlap
was measurable in both phases. Application gaps of 6.803 to 8.877 s
straddled the 7.401 s serial control. All missed the five-second target.
The slowest trial took nine attempts to obtain an eligible guest cut.
There is no demonstrated end-to-end speedup. Keep this opt-in and
isolate context retry cost in subsequent measurements.

The byte fault retained staged ownership. Eight replay controls were
rejected. Prior cold and reserved series retained their deadline misses
and two earlier file series passed. Host checks passed 333 unit tests,
four integration tests, the separate SATA test and host and policy
targets. This host harness change did not repeat the full OS gate.

### UEFI diagnostic media after body verification, 21 December 2026

[Reproduction, versions and receipts](dec21/efi-body/README.md).
The read-only inventory, two partial-page installations, two full-size
HwWYu0 rehearsals and one XD1SPa compatibility rehearsal passed. Every
writer trial included a QEMU read error in the gap after body writes,
unchanged enrollment and a write-free restart refusal. The current fixed
writer reproduced byte for byte. QMP showed no backend USB flushes.
Power-loss durability and bare-metal boot remain open. No cluster
service was installed. The Pi payload was read and hashed only.

334 unit tests, four integration tests, the independent SATA and C
comparison tests, host and policy checks passed. No generic OS gate ran
for this pre-OS writer change.

### Interim 24-hour soak through cycle 79

The earlier [soak checkout](dec20/soak-source.sha256) passed all 39
listed source hashes. Rechecked the first 52 archived records and
added [cycles 52 through 79](dec21/soak-interim.jsonl) with log hashes.
All 80 mixed native NIC and Linux guest passes had a subsequent
volatile whole-board handoff, distinct instance and advancing guest
uptime. Stop-to-running time ranged from 1630 to 1734 ms with median
1666.5 ms. Cycle 80 started. This ongoing job does not qualify current
firmware, per-guest migration or the final duration gate.

### Firmware flush faults on the two diagnostic installers

[Receipts and source mapping](dec21/efi-flush/README.md). The firmware
writer reported failed body flushes before touching enrollment. A
failed final flush left all bytes visible. Both OVMF and AAVMF refused
to write again. The PC final read fault also left the target uncertain
after two completed flushes. The USB geometry probe stayed byte-identical.
The updated writer reports persistence unverified on readback success.
No real devices or cluster services were installed.

The host run passed 335 unit tests, four integration tests, separate
SATA and C checks, test-host and policy-check. No new generic OS gate
ran for this pre-OS change.

### December 21 · ARM audit reader and paired diagnostics

The [ledger](dec21/arm-audit/README.md) covers seven Microkit domains
on virt and the corresponding Pi 5B 2 GB build. The collector checked
all 16 retained entries including denies, worker fault and successor
claim, with 134 overwritten. Both clients failed to read valid entries.
Changing the observer's collector channel caused an explicit audit
failure after successful turnover. The payload contains no transport
for a remote trace reader. M2 and M3 remain partial. Two timing runs
showed opposite signs for the median incremental host time per call.

[Kit 5we5mi](runbook.md#arm-audit-kit-5we5mi) paired the revised Pi
diagnostic with PC99 service IPC and the 1080p USB path. A fresh
manifest over a mismatched Pi reader and disk failed. The earlier
HwWYu0 pair passed separately. UEFI inventory took 70.096 s, the
smaller installer suite 105.499 s and the full private-disk suite
270.765 s. Times include emulation and verification. The Pi payload
was checked without execution on a Pi. No physical installation,
cluster admission, durability or migration result follows from these
tests.

### December 21 · Recovery after a precommit storage outage

The [v7 trials](dec21/provider-loss/README.md) completed three planned
handoffs without fault injection and six recoveries after forced NBD
loss during a paused import. The first board reported EIO before
retirement in all six recovery trials. A reserved receiver took over
only after the first board was reaped and the staged owner verified.
The original TCP peer and guest application exchange survived. The
controller replayed the ownership history. This requires the trusted
controller and its local artifacts to survive.

All three series missed the strict five-second callback criterion.
The planned runs took 4.476–5.267 s to callback, with two under the
limit. Recovery took 6.530–8.546 s with a serial rescue copy and
6.600–8.461 s with a concurrent copy. The latter overlapped the final
sweep by at least 356–403 ms. The controller rejected corruption
during the copy. Killing the spare as well left the owner staged.
None of these results qualify physical host failure, cross-ISA
migration or an interrupted committed writer. See
[commands and limits](receiver.md#storage-service-loss).

### 2026-12-21 · Planned v7 validation and quorum readback

The [six atomic trials](dec21/planned-check/README.md) reached
application callbacks in 4.371–4.513 s. Combined replay passed.
The repeat group missed retry coverage when checked alone. The
earlier parallel group missed the deadline once. Maximum observed
disk progress gap across the six was 5.130 s. Both corrupted
receivers failed closed. The controller restart, lease expiry,
sealed reload and altered-record tests passed locally. No new guest
or physical target is qualified. Keep M5 and M6 open. Next inject
a quorum outage during post-commit readback,
then verify decision reconciliation and single writer admission.

The retained 5we5mi desktop archive, inner manifest and compressed
images passed verification again. Streaming each image through
`zstd -dc` and `sha256sum` reproduced both
[raw disk hashes](dec21/arm-audit/disks.sha256). This checks the
diagnostic payloads only. Neither HP firmware nor Pi boot was exercised.

### 2026-12-21 · Claim timeout and post-commit quorum loss

The [local controller series](dec21/readback-outage/README.md) observed
a timed-out write that committed. Its PID matched the durable claim.
A second writer was denied. The separate real process-loss case and
uncertain-disk regression both withheld activation. Three same-value
rewrites were refused and one vacant slot was retired. Three snapshot
timeouts with a paused destination were followed by a successful
replacement race. The last readback outage took 21.295 s and the
guest awake marker arrived at 27.674 s. This misses the service
deadline. The first lost-permit failure is retained. No new physical
or guest qualification follows.
Test durable retirement across supervisor loss before attempting
recovery with external fencing.

### 2026-12-21 · Activation across local supervisor death

The [four final ARM trials](dec21/supervisor-claims/README.md) preserved
claimed and retired activation records. Both three-slot trials lost
the cleanup reply. All four ended with zero writers, no relaunch and
replay denied. Verified release took 5.649–6.162 s including faults.
No remote fencing or service recovery is established. Next exercise
loss of the outer custodian with independently witnessed disk, switch
and process fencing.

### 2026-12-21 · Reservation release after custodian loss

The [published inventory trials](dec21/custody-claims/README.md) passed
all four combinations of consumed activation and slot count. Verified
release after publisher death took 6.146–6.365 seconds including fault
probes. Neither three-slot cleanup process returned a reply. Both
releases were confirmed in the original private quorum. No new writer
started. The surviving-custodian and separate cold recovery controls
passed. Pre-publication loss and host-independent fencing remain open.

### 2026-12-21 · Independent witness before publication

The [four late witness trials](dec21/custody-witness/README.md)
refused release after process death until the surviving observer
published its original digest. All four retained the activation,
verified release and denied replay. Elapsed cleanup time was
6.670–6.777 seconds including negative probes. Neither three-slot
trial received the release reply. The original publication path also
passed. The witness still requires uninterrupted observation at the
stopped barrier. Loss of all observers and host-independent fencing
remain open.

### December 21 · ARM audit reader scheduling and paired disk rehearsal

[Source manifest, measurements and commands](dec21/arm-pressure/README.md).
Four QEMU virt trials showed worker progress, turnover and exact loss
reporting within 155–157 ms of launch with a priority 100 reader at
1000/10000 microseconds. Raising its budget to the entire period
prevented worker entry for at least two seconds while the reader kept
making protected calls. The two variants never enter the physical
images. The observer remains trusted.

[Kit jDGMGk](dec21/arm-pressure/kit.json) passed the 1080p desktop
rehearsal. Installed file tests passed membership, gateways, managed
guest I/O and recovery of a sector after a lost reply. This is local
host orchestration with a PC99 disk and ARM virt, separate from Pi
firmware execution. M1 physical, M3 general resource isolation, M5
physical membership and M6 transparent migration remain open.

### December 21 · Dedicated portable runner and voter allocation

[portable-475JjF](dec21/disk-runner/README.md) passed all four installed
disk scenarios, supervisor restore and two quarantine cuts. Five further
controls stopped at their expected errors without launching another
ARM board. Each scenario used six distinct numeric voter ports.
[The earlier collision](dec21/disk-runner/port-failure.jsonl) blocked
a gateway before the intended fault. New allocations retry collisions.
Persisted endpoints are validated before reopening. No gateway access
check was relaxed. The separate Linux runner pins the desktop image
and accepts only the documented suites and their helper roles.

The latest host tests and [runbook](runbook.md#disk-lab-without-a-checkout)
cover one local QEMU lab. The preceding board gate applied to the ARM
collector change. This host-only increment did not repeat make gate.

### December 21 · M8 soak failure after 86 complete pairs

[Failure, timing change and restart](dec21/soak-restart/README.md).
The 24-hour gate failed after 23 h 38 min. Cycle 86 reached the Ubuntu
prompt but did not return the console marker. The follow-up instance
soak-BbufAN has a fresh clock and additional phase timings.
M8 remains open. A separate Buildroot network probe passed.

### December 21 · Cold recovery after supervisor and custodian loss

The [witnessed trial](dec21/witness-cold/README.md) restored a new
Buildroot instance after a claimed or retired activation in all four
two-slot and three-slot cases. Time from custodian kill through new
HTTP payload verification ranged from 35.360 to 36.139 seconds under
local QEMU load. A disk and two boot-manifest faults blocked startup.
After admission a boot failure retained the new reservation. The
original cleanup-only case still retired the reservation without a boot.
This experiment requires the surviving local observer and voters.
Physical host loss and recovery during a second dispatch remain open.

### Witnessed disk through reboot and cold transfer

[Measurements, failures and receipts](dec21/witness-volume/README.md)
cover three retained Buildroot recoveries, a disposable control, two
blocked pending roots and one five-generation chain. A fresh reader
matched the cold record hash on each retained instance. One initial
capture exhausted its four attempts and resumed the source. The local
transfer retired a disposable source and preserved the record hash
through another destination restart. No external storage fence,
portable live state, physical fault tolerance or recovery of a pending
publication is established by these tests.

### Local cold publication reconciliation

[Two controller kills and a lost reconciliation reply](dec21/cold-reconcile/README.md)
were followed by fresh Buildroot readbacks. Both generation chains and
record hashes matched. Stale decisions, missing authority and substituted
media failed closed. The decision directory is a new trusted input.
A crash between quorum stop and durable local decision, rollback of
both directories, and loss of the physical host remain unqualified.

### Lost stop reply and temporary quorum outage

[Two interrupted stop experiments](dec21/cold-stop/README.md) recovered
a cold guest after stop worker loss, a seven-second minority read
timeout and subsequent observer death after decision sync. Four
records per guest and the generation chain matched. The earlier
timeout assertion failure is retained. Pre-send loss and a committed
wrong pin both blocked local admission. The stop worker is a trusted
same-UID lab process. Observer loss before decision sync remains open.

### Full SD export and private diagnostic archive

[Two paired rehearsals](dec21/export-sd/README.md) used the current
desktop kit and the SD controller trace gate. All payload sectors
were read and Pi U-Boot refused the emulated Pi 4B. The AMD QEMU
desktop profile passed the full HD marker and survivor checks.
Both disks passed independent hash verification after archive
extraction and replay. Neither physical target is qualified.

### Installed guest disk publication

[Five runs](dec21/managed-release/README.md) exercised cold recovery
and release with both boards booting pinned disks. The new revision
checks denied publication after parent digest replacement and after
attachment recreation with identical contents. Both negative runs
retained the claim and recorded explicit failure. A Linux host still
operates the controller, board processes and voters.

### Recovery on either side of disk publication

[Six guarded runs](dec21/release-cut/README.md) include a fresh
portable extraction. Before submission, recovery conditionally
published at revision 16. After submission with the reply discarded,
both runners observed revision 15 and issued no new publication grant.
Recreating the claim or changing the committed pin stopped retirement
and replacement. The seven-child restore regression passed. All six
guardians reported scratch removed and no remaining children.
The observer and storage survived on one Linux host. The result
covers cold restart at the selected boundaries only.

### Supervisor death with an outstanding release RPC

[Three trials and a standalone repeat](dec21/inflight/README.md)
observed one pending proposal and an unfinished KV transaction while
both private followers were stopped. Two original trials recovered a
committed release. The other trial found an absent release
and performed one conditional publication. The portable run recovered an
existing release. All four verified the cold successor disk and reaped
six children. Pre-send and lost-reply controls passed, and both conflicts
blocked replacement. The interrupted storage read regression also
passed with matching record hashes through generation four.

### Enrolled internal disk refusal

[Three UEFI scenarios](dec21/usb-target/README.md) passed. The exported
writer rejected matching enrolled SATA, NVMe and virtio disks before
writing in both geometries. QEMU also observed full USB writes on
OVMF and AAVMF and verified the output hashes. The separate private
virtio fixture retained fault coverage. USB persistence remains
unproven. The new diagnostic tools are for the private emulator lab.

### December 24 · Arm serial replies and execution order (#492)

The [reply encoder pilot](dec24/serial-reply/README.md) passed integration,
serial isolation and three functional paired boots. All three exceeded
5% direct median rate loss. Keep the original driver. Replaying its
earlier quota campaign by request position gave 5.41% and 4.04% direct
loss on pooled first and second calls. Only 9/30 boots passed all
original limits. The order analysis cannot substitute for qualification.

### December 24 · Pinned Arm soak (#460)

[Replay and cleanup](dec24/soak/README.md) passed for 91 uninterrupted
Ubuntu mixed boots paired with separate local Buildroot board handoffs
in 87,222,927 ms on 6ec8036387. Median stop to running was 1668 ms.
All mixed boots produced a udev timeout warning before passing.
The [older runs](dec23/soak/README.md) remain interrupted. No later
changes or physical deployments are covered by this result.

### December 24 · Serial instruction clock and short-copy campaign (#492)

[Recorded pilots and fresh campaign](dec24/trace-icount/README.md)
showed 3/3 ordinary pilot successes followed by 27/30 functional
passes and 7 complete cost passes. Boot 14, 16 and 21 missed the
one-second deadline. Replay agreed with the original failure
reports. Keep the default producer and exclude instrumented clocks
from ordinary qualification.

### December 24 · Paired trace deadline reporting (#492)

[Two induced and three natural deadlines](dec24/trace-deadline/README.md)
now have guest-side timing breakdowns verified against the failures.
All three natural failures included an intervening plain batch.
The ordinary series passed 27 functional and 7 complete cost checks
out of 30. Both live and archived runs failed. Keep #492 open.

### December 24 · Matched pressure and QEMU placement (#492)

The [adjacent workload](dec24/trace-contiguous/README.md) now uses
the same group allocation, refused 61st chunk and revocation checks
as the paired workload. Six matched pilots passed functional checks.
Only one met all individual, batch, sum and window limits.

[Host placement trials](dec24/trace-placement/README.md) kept the
ordinary interleaved image identical across four settings. Ten of 12
completed and two met every cost limit. The other two failed the drain
deadline. Neither change qualifies a performance claim. Keep the
ordinary paired workload and existing placement defaults.
