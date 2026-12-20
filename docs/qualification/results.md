# Local qualification ledger · 2026-12-19 Pacific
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

MAC umbrella `task_ddf70373ed324f12be4aa201ccbe9f03` stays open.
Dispatch is paused. The acceptance table supplies the completion oracles.

|Order|Held MAC task|Required output and dependency|
|---|---|---|
|M1/M4|task_3579972616fc2eb5fd759bcfd8e53502|Dedicated PC99 model, approved removable media procedure, serial, reset and DMA evidence before device enablement.|
|M2/M3|task_3dbf18c08d8b12a27835099518448d88|Supervised lifetime and peer deadline tests, protected events and collector failure before tenant access.|
|M4|task_395e7c3665d5e6d8e5c0165f4f92a759|Verified stock image fitting transport and sustained mixed guest workload after isolation gates.|
|M5|task_dbf7b60651cb65b9d9e29467d3bf419e|Dedicated nodes, quorum, durable identity and external storage/network fences after hardware qualification.|
|M6|task_e305298d793c1be94e1945b35b2b3668|Versioned per-VM state, atomic volume cut and connection probes after M5.|
|M7/M8|task_5513f5184a711294d9136673c66fc980|Multi-host pressure, loss, recovery, upgrade and soak after M6.|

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
