# agentOS Release Roadmap

This roadmap records product direction, dependency order, and release
acceptance. GitHub Issues and Projects record task state, ownership and
dependencies. Releases are integration boundaries, not date
promises, and close only when their runtime evidence matches their claims.

The current release line is `v0.11.x`. New work lands on the default branch
first. Patch releases may carry bounded correctness and security fixes without
changing the dependency order below.

The v0.11.0 line adds the [offline keyboard rehearsal](qualification/jan02/offline-targets/),
[reviewed SSH sessions](qualification/jan02/reviewed-installer/) and
[uncertain fence recovery](qualification/jan02/cm5-fence-cut/). Physical
acceptance, serial tracing costs and native GPU isolation remain open.

The v0.10.0 line adds paired image preparation, mixed-worker recovery and
opt-in Arm transfer measurements. Physical deployment, native GPU isolation
and the full tracing cost campaign remain open in #468, #516 and #492.

The v0.9.0 line adds managed execution, recovery experiments and a
six-worker compute interface. Hardware acceptance and serial performance
remain open. See [release scope](../CHANGELOG.md#090---2026-12-26).

The numbered themes below record planning history, not proof that each theme
shipped in its corresponding release. In particular, publishing v0.6.0 did
not qualify official Omarchy. The changelog, factual claim ledger and exact
release receipts define what each published revision actually proves.

## Guest usability qualification and historical prerequisites

The v0.8.0 release at `619652b34fa9458338fd69514773a86a167ce992`
passed `make demo-test` with concurrent Debian/FreeBSD authenticated SSH,
explicit multi-user checks and every declared functional session assertion.
FreeBSD writes remain ephemeral. The earlier tasks and receipts below explain
the acceptance requirements; their historical ledger state does not override
the published release's evidence. [DESIGN.md](../DESIGN.md) describes the
current implementation; release receipts establish its tested scope.

The September 2026 dual-guest receipt checked authenticated remote execution
of `uname -s`. It did not qualify PTY allocation, login-shell startup, ordinary
filesystem/process operations, or package installation. Those historical
receipts must not be presented as evidence of a fully usable guest session.

| Order | Required outcome |
| --- | --- |
| 1 | Reproduce remote-exec versus interactive-login behavior; replace SSH-only acceptance with bounded sessions asserting identity, terminal, filesystem, process, network and package operations; retain transcripts and prove negative cases fail. |
| 2 | Repair Ubuntu live runtime mounts and shell startup; pass the functional session proof through agentOS devices. |
| 3 | Provide writable FreeBSD package state and installation destinations; prove install, execution and removal; explicitly distinguish ephemeral live storage from persistent installation. |

These are prerequisites for guest usability claims on every supported profile,
including Debian. A listening daemon, authentication, or a kernel-name command
alone is insufficient. The generic OS/device gate remains required in addition
to these guest-level checks.

Investigate intermittent
initial FreeBSD ICMP loss observed during qualification. The session requires
a successful three-probe ping and retains packet-loss output; its cause is
not yet established.

Integration requires restoring
macOS host-gate tool lookup and linker flags after the v0.4 merge, so this
machine can qualify the integrated guest fixes.

The implementation and cold Ubuntu/FreeBSD validation are recorded in the
[functional-session receipt](evidence/2026-09-25-guest-sessions/README.md).

## Qualification status on the platform branch, December 25

The [serial backend trials](qualification/dec25/trace-ringbuf/README.md)
missed at least one cost on each of six QEMU boots. Direct deadline
failures now distinguish expiry by IPC return from expiry after return.
Trace cost (#492) remains open.

The [management launcher](qualification/dec25/management-seal/README.md)
uses sealed boot files. A revoked key recovered a root shell during a
deliberate initrd substitution on the old version. The updated launcher
kept the replacement enrollment in that KVM test (#514).

The [cycle timing replay](qualification/dec25/trace-lifecycle/README.md)
found two pressure cycles lasting at least one second despite meeting
the traced drain deadline. The host now reports a per-generation lower
bound separately from the #492 acceptance metrics.

The [full-ring regression](qualification/dec25/trace-halfword/README.md)
catches a damaged retained byte despite matching loss and recovery
messages. None of three aligned-copy trials passed every cost in #492.

The [staggered period trials](qualification/dec25/trace-skew/README.md)
completed all nine ordinary boots. None met all six cost limits. The host
reader now checks partial collector output before diagnosing a timeout.
Trace performance (#492) still blocks qualification.

The [identical-work diagnostic](qualification/dec25/trace-equal/README.md)
found p99 differences above 10% between untraced calls on all three
integrated boots. The ordinary reboot missed direct and combined costs.
The tracing requirement remains open under #492.

[Paired trace validation](qualification/dec25/trace-loop/README.md) checks
every decision again when computing combined costs. A damaged QEMU
record failed at generation 32. Loop specialization did not qualify.

[Aligned IPC encoding](qualification/dec25/trace-aligned/README.md)
passed IRQ pressure but missed batch costs in three Arm pilots.
The host regression now checks both legal payload alignments.

[Limiting both IPC endpoints](qualification/dec25/trace-coupled/README.md)
left long waits in all six instrumented boots. Every candidate missed
at least one cost check in separate ordinary trials. Serial trace cost
remains open under #492.

[Batch timing](qualification/dec25/trace-reservations/README.md)
measures four groups of sixteen decisions in a separate diagnostic
image. Four of twelve uninstrumented schedule trials met all costs.
No replacement schedule qualified for #492.

[IRQ pressure](qualification/dec25/trace-reuse/README.md) detected a frozen
transmit counter and passed three unchanged-driver boots. Reusing the
last reply failed direct throughput targets.

[Full Arm serial timing](qualification/dec25/trace-intervals/README.md)
identified six deadline failures before collector notification. Seven
of 30 boots met all costs. Serial qualification remains open under #492.

[Arm serial output](qualification/dec25/trace-write/README.md) rejected five
malformed receipts and resumed delivery. Two of three ordinary boots met
all tracing costs. The direct staging experiment missed on all three.
The 30-boot cost qualification remains open under #492.

[Arm delivery timing](qualification/dec25/trace-cadence/README.md)
records the longest completed drain intervals and rejects truncated
records. No scheduling variant met every cost on three boots.

[Malformed STATUS under IRQ load](qualification/dec25/trace-irq-refills/README.md)
passed on two identical clean Arm images. Five disposable driver faults
were detected. The scheduling experiments leave #492 open.

[Four Arm IPC variants](qualification/dec25/trace-register-fields/README.md)
passed the serial protocol in twelve boots. Only two boots met every
cost limit. No variant passed three times.

The [early notification experiment](qualification/dec25/trace-early/README.md)
observed early collection in three Arm boots. All three missed at least
one latency limit. The ordinary publication policy remains unchanged.

The [full-width serial reply campaign](qualification/dec25/trace-status-reply/README.md)
rejected six malformed response variants. Of 30 ordinary boots, 29
completed and five met all six cost limits. One crossed the deadline
before signaling the collector. Trace cost remains open in #492.

The [migration storage regression](qualification/dec25/storage-identity/README.md)
rejected all 12 local gate and disk substitutions (#512). The controller
still needs exclusive control of the export directory. Trace cost (#492)
and physical acceptance (#468) remain open.

The [Arm collector test](qualification/dec25/trace-fair/README.md)
checks an already pending peer during a burst. The dispatch bound does
not establish the timing limits in #492.

[Arm PL011 diagnostics](qualification/dec24/serial-authority/README.md) now have per-caller staging pages. Only designated test callers get input or baud authority. [Slot limits](qualification/dec24/serial-quota/README.md) protect diagnostic capacity. Unauthenticated output and shared timing still constrain tenant use.

[Paired pressure](qualification/dec24/trace-fanout/README.md) passed all 30 protocol and authority checks but only 11 complete cost checks. [After the PL011 changes](qualification/dec24/serial-authority/README.md#paired-cost-on-the-combined-source), 30/30 passed function and authority again and 10/30 met every cost limit.
The [full-width header run](qualification/dec24/serial-header/README.md#standard-paired-cost) passed all 30 functional checks. Nine boots met every cost limit.
After [RX and quota changes](qualification/dec24/serial-quota/README.md#standard-pressure-on-the-combined-driver), all 30 boots again passed function and authority with 9 complete cost passes.
The [full-frame reply experiment](qualification/dec24/serial-reply/README.md) missed the individual rate target in all three boots. The original driver remains in use.
The [short-copy campaign](qualification/dec24/trace-icount/README.md) had three deadline failures and seven complete cost passes. The candidate was rejected.
With [deadline reporting](qualification/dec24/trace-deadline/README.md) the ordinary writer had three drain timeouts and 7/30 complete cost passes. Each timeout included an intervening plain batch.
[Arm floating-point ownership](qualification/dec24/trace-gpr/README.md) tests removed both endpoints’ owner calls in a private image. Direct cost still exceeded limits in all three ordinary dual-flag pilots. No production policy change.
[Refill capacity](qualification/dec24/trace-capacity/README.md) reached the standard limit on both endpoints. Larger contexts still showed long waits. Three of nine uninstrumented boots missed the deadline before signaling. None met all cost limits.
[Per-call timings](qualification/dec24/trace-calls/README.md) put 82% of batch time in calls lasting at least 25 ms across two complete marked boots. Six separate sporadic scheduling pilots met the deadline but missed the cost gate.
[Round-trip diagnostics](qualification/dec24/trace-roundtrip/README.md) measured 857 long calls across 38,400 requests. The middle service interval dominated 13. Fast kernel returns were observed with compact caller-funded IPC, but only one of three combined pilots met every cost limit.
[Handler observations](qualification/dec24/trace-syscalls/README.md) found long release waits even without repeated Call entries. A 4 ms requester reservation missed the cost limits on all three pilot boots.
[Release queue replay](qualification/dec24/trace-retry/README.md) matched a wait between every consecutive same-role handler entry. Two paired UART variants passed six functional boots and met all cost limits once.
[Direct UART slot staging](qualification/dec24/trace-slot/README.md) passed ring, client isolation and collector fault probes. All three paired boots missed individual p99. The 65,025 line-pair regression remains in test-host.
[Full-width register replies](qualification/dec24/trace-reply/README.md) met all costs twice in nine boots across three profiles. Ordinary serial tests now reject stale reply data after malformed frames and valid status calls.
[Direct IPC bounds](qualification/dec24/trace-bounds/README.md) identify five of six direct p99 misses that would persist with zero post-return cost at fixed IPC. Series qualification now rejects missing paired phase ranks. Register IPC with a short append missed all three pilots.
[Unequal serial periods](qualification/dec24/trace-periods/README.md) preserved the nominal 4% shares. Fifteen Arm boots passed protocol checks, three met every cost limit, and no profile qualified.
[Launcher summary replay](qualification/dec24/trace-summaries/README.md) matched 57 complete boots across two archives and rejected a substituted report. Cost limits remain open.
[Limited refill trials](qualification/dec24/trace-limited/README.md) passed all six paired boots but met every cost limit once. All three direct p99 misses were dominated by IPC.
[Full-frame codec tests](qualification/dec24/trace-codec/README.md) cover 12,800 vectors and 12 experimental Arm pressure boots. Four met every cost. A 212-byte caller helper still saw a 45.89 ms IPC interval at p99.
[Five millisecond reservations](qualification/dec24/trace-five-ms/README.md) retained 4% per endpoint and passed all six protocol boots. Every boot missed batch cost.
[Two-core TCG comparison](qualification/dec24/trace-tcg/README.md) passed the protocol on six identical-image boots. Only one met every cost. All three direct p99 misses already exceeded the limit in IPC.
[Static serial dispatch](qualification/dec24/trace-switch/README.md) reduced ELF size and passed three paired boots plus RX isolation. All three missed cost limits. Host tests now check cleared replies and client state across slot reuse for all five indexed operations.
[Transmit polling](qualification/dec24/trace-txfe/README.md) passed nine functional boots. One of three met all paired costs. Full-FIFO regression checks now cover every accepted payload length and oversized requests.
[Longer matched periods](qualification/dec24/trace-long-pair/README.md) missed cost limits on all six boots. Paired replay now reports the frequency of long waits on each side of the same generation.
[Two-span append](qualification/dec24/trace-wrap/README.md) improved forced wrap and shortage timings on the host. All three Arm pilots missed at least one cost. Use `make qualification-log-boundaries` to measure those paths separately.
[Child idle behavior](qualification/dec24/trace-park/README.md) affected overlap with serial work. Yield after signaling passed all cost limits on one of three boots. Two long direct waits in a separate diagnostic had no child park entry.
[Balanced relabeling](qualification/dec24/trace-controls/README.md#balanced-relabeling-of-identical-work) produced at least one p99 miss in 46–56% of assignments on three identical untraced control boots. These fractions describe the recordings only.
[Timer slack](qualification/dec24/trace-slack/README.md) was 1 ns at QEMU startup in six boots despite two different launcher values. Three met every cost limit. The paired gate excludes these diagnostic runs.
[Requester budget at IPC entry](qualification/dec24/trace-budget/README.md) showed that limiting only requester refills reduced calls with retries from 105 to 7 per 600 measured. Long calls fell from nine to seven. Three uninstrumented pilots passed batch and combined costs but missed direct p99.
[Matched reply transfers](qualification/dec24/trace-service-budget/README.md#matched-transfers-on-the-original-schedule) showed zero ReplyRecv retries in 600 direct calls. Nine of ten long calls spent at least 25 ms in Call retries and one stalled after returning to the requester.
[Longer requester windows without extra refills](qualification/dec24/trace-refill-burst/README.md) retained the 4% share. All six boots passed functional checks and missed direct costs. Long waits occurred more often in the second batch than the first.
[Empty-ring copies](qualification/dec24/trace-empty/README.md) met all cost limits in one of three boots per variant. The new concurrent host regression checks 16,384 records through the log drain and serial dispatcher after saturation.
[Ring recovery](qualification/dec24/trace-recovery/README.md) now checks every retained line in the Arm QEMU serial capture, including its producer tag and position. A console write exposed a split tag and payload. Collector lines now fit one mux request. Performance remains open.
[Collector campaign](qualification/dec25/trace-collector/README.md) passed 30/30 protocol checks and 8/30 complete cost checks. Eight of nine direct p99 misses persisted at the IPC lower bound. Both the live gate and offline replay failed on cost.
[Separate host cores](qualification/dec25/trace-split/README.md) met every cost limit once in three attempts. One untraced batch exceeded one second. The launcher defaults remain unchanged.
[Direct status encoding](qualification/dec25/trace-direct/README.md) cut observed allowed paths from 321 to 70 instructions and denials from 211 to 67. All three boots missed at least one cost limit. The generic dispatcher remains in use.
[In-place batches](qualification/dec25/trace-reserve/README.md) passed three protocol runs. All missed cost limits. Two missed direct p99 before publication. Replay rejects three forms of damage at the modeled page split.
[Batch budget measurements](qualification/dec25/trace-batch-budget/README.md) reconciled 76,800 transfers. Limiting requester refills reduced retries but left 424 of 600 batches with a long interval, compared with 425 originally.
[Final reply to drain](qualification/dec25/trace-batch-end/README.md) identified serial release entries during notification before all 53 long tail waits. Limiting serial refills missed cost limits in all three uninstrumented boots.
[Caller-funded serial replies](qualification/dec25/trace-donor/README.md) matched 38,400 status and 600 collector transfers. All three uninstrumented pilots met batch and combined limits but missed direct p99 inside IPC. The active service remains in use.
[Pool reservation order](qualification/dec25/trace-front/README.md) moved the 60 allocations before child setup. First-call retries persisted and one of three pilots passed all costs. Keep the current order.

The [paired cutoff campaign](qualification/dec24/trace-cutoff/README.md) verified the original pressure priorities on 27 complete boots. Seven met every cost. Three exceeded one second before the wake. [Priority trials](qualification/dec24/trace-priority/README.md) ruled out repeated drain yields as a necessary cause. #492 remains open.

The [image-bound campaign](qualification/dec24/trace-images/README.md) matched both inputs on all 30 boots. Two missed the one-second deadline and only 11 passed every cost limit. [Caller-funded status](qualification/dec24/trace-funded/README.md) remains experimental.

[Matched allocation pressure](qualification/dec24/trace-contiguous/README.md) gave 1/6 complete adjacent cost passes. [Host placement trials](qualification/dec24/trace-placement/README.md) gave 2/12 complete paired passes. Keep #492 open.

[Child scheduling tests](qualification/dec24/trace-join/README.md) left the serial cost target open. See the [response ownership tests](qualification/dec24/child-handoff/README.md) for the separate isolation check.

The current v0.8 release, later emulator work and 1.0 acceptance
have separate evidence. Completing the mixed ARM endurance run cannot
establish feature completeness.

|Requirement|Demonstrated scope|Remaining acceptance|
|---|---|---|
|Guest execution and storage|[Installed NixOS 26.05 and Rocky 9.9](qualification/dec23/guest-disk/README.md#package-upgrades-with-acknowledged-shutdown) retained package upgrades across cold boots on nested Intel VMX. Separate tests checked read-only and unassigned disks. Both [disk-only EFI guests](qualification/dec24/efi-transfer/README.md) retained package upgrades across authenticated local cold transfer. A separate [Rocky 9.9 kernel upgrade and rollback](qualification/dec24/rocky-kernel/README.md) passed on the same disk with fixed GRUB. [Offline GRUB upgrades and rollback](qualification/dec24/grub/README.md) passed on both guests. [NixOS kernel generation upgrade and rollback](qualification/dec24/nixos-kernel/README.md) passed with a fixed loader.|[Local EFI fencing](qualification/dec24/efi-fence/README.md) denied retained NBD connections before copy and after receiver use on both distributions. Independent-host fencing, AMD guest execution and [Windows qualification](qualification/arm-checkpoint.md) remain separate.|
|Cluster membership|[Installed QEMU admission](qualification/dec23/enrollment/README.md) uses an operator-managed local quorum. [Separate disk and network VMs](qualification/dec24/resource-fence/README.md) refused a live stale writer through transfer with the test supervisor stopped.|[Fresh launchers](qualification/dec23/cold/README.md) retain membership through voter restart. [A replacement fencing operator](qualification/dec23/cold/README.md#fencing-operator-restart) consumes a published proof after all voters restart. [Live operator loss](qualification/dec23/cold/README.md#operator-loss-with-live-boards) requires a surviving Linux subreaper. [Last witness loss](qualification/dec23/cold/README.md#last-witness-lost-before-publication) prevents release. An [independent local observer](qualification/dec23/cold/README.md#independent-live-observer) permits recovery when it holds all three process descriptors before the fault. [Monitoring client replacement](qualification/dec24/installed-service/README.md) preserves one live pair through voter restart. [Separate node workers](qualification/dec24/node-agents/README.md) survive peer loss on one Linux host. The [fifth VM](qualification/dec24/arbiter/README.md) arbitrated takeover after both controllers and an elected voter died. [The launcher SIGKILL trial](qualification/dec24/launcher-loss/README.md) tests a synthetic writer. [Two Buildroot boards](qualification/dec24/guest-fence/README.md) exercised cold takeover through worker VMs with the launcher paused or killed. The test host retains administrative authority. Physical fencing remains open.|
|Live migration|[Six ARM measurements](qualification/dec21/live-migration/README.md) cover one v7 EL0 profile under simultaneous load. [Three protected transfers](qualification/dec24/live-repair/README.md#protected-transfers-without-injection) also passed without injected damage.|[Three repaired transfers](qualification/dec24/live-repair/README.md#synchronous-startup-results) met both deadlines on seven-net20 with synchronous unpacking. Earlier trials missed deadlines and one failed during guest initialization. [Receiver loss after grant](qualification/dec24/grant/README.md) blocked frozen restart on both sides of dispatch intent. [Separate network and storage services](qualification/dec24/live-fence/README.md) enforced access during individual Arm transfers and withheld guest dispatch at three interruption points. The [two shorter source periods](qualification/dec24/source-period/README.md) met timing limits in six trials but missed pending-write coverage. [Forced pending writes](qualification/dec24/held-write/README.md) exercised the retry and durable completion path but missed the application deadline in repeated trials. [Retained network connections](qualification/dec24/stream/README.md) refused premature and withdrawn authority. Grouped writes alone missed the application limit. The [36% receiver profile](qualification/dec24/guest-period/README.md) met timing and retry limits on three consecutive transfers with three additional interruption tests. The 40% control missed once. Two [local dispatch regressions](qualification/dec24/dispatch-rewrite/README.md#ordinary-transfers) completed but missed the callback deadline. [Three subsequent local transfers](qualification/dec24/callback511/README.md#full-p-core-affinity-mask) passed with live-100, guest36, reserved journal, held writes and receiver CPU sampling on CPUs 0-15 (#511). Other masks missed and six ordinary runs lacked retry coverage. Other guests, devices, CPU contracts and independent physical hosts remain unqualified.|
|Cold recovery after committed ARM receiver loss|[Before grant](qualification/dec24/live-cold/README.md) and [after revoking an undispatched grant](qualification/dec24/grant-recovery/README.md), the surviving local controller restored durable sectors in a new guest. [Cancellation before first resume](qualification/dec24/intent-cancel/README.md) also recovered after intent under continuous supervisor control.|[Rewritten local grants](qualification/dec24/dispatch-rewrite/README.md) block dispatch and retirement. [Delegated writer decisions](qualification/dec24/delegated-grants/README.md) also check publication counts. An ambiguous resume or supervisor loss still blocks this path. No remote fence, RAM or connection continuity claim.|
|Provisioning and administration|[AAVMF regression tests](qualification/dec24/arm-poll/README.md) compare host event loops without startup monitor requests. [SSH through a management VM](qualification/dec21/management/README.md) observed both writers and two distinct runtime diagnostics. [Single-use enrollment](qualification/dec25/management-replay/README.md) protects against reuse of a revoked image through the launcher.|Installed operating cluster, verified physical console paths and [physical acceptance](https://github.com/jordanhubbard/agentos/issues/468). The [HP inventory](qualification/followup.md) does not qualify the Intel VMX path on AMD.|
|Serial trace cost|[Idle slot campaign](qualification/dec25/trace-idle/README.md) passed all costs on 6/30 with nine deadlines missed. [Ordinary requester timing](qualification/dec25/trace-ordinary/README.md) covers the child gate deadline. [Shared PL011 rate and pressure tests](qualification/dec25/serial-baud/README.md) cover STATUS after reconfiguration. [After collector framing](qualification/dec25/trace-collector/README.md) all 30 passed protocol checks and eight met every cost limit. [Framed requester campaign](qualification/dec24/trace-snapshot/README.md#ordinary-30-boot-campaign) passed 30/30 protocol checks and all cost limits in 9/30. [Earlier paired campaign](qualification/dec24/trace-rerun/README.md) passed protocol checks in 28 of 30 boots and every cost limit in 10. The packed trial passed all 30 protocol checks and every cost limit in 10. [Caller-funded compact requests](qualification/dec24/trace-donate/README.md) met limits twice in three boots. The separate PL011 input regression passed after correcting notification dispatch. [Selective wakeups](qualification/dec24/trace-badge/README.md) and [short record copies](qualification/dec24/trace-inline/README.md) preserved ordered output in six pilot boots. [Word copies with and without collector packets](qualification/dec24/trace-word/README.md) each met all cost limits once in three boots.|[Shorter collector scheduling](qualification/dec24/trace-drain/README.md) missed batch p99 on all three boots. [Shorter requester scheduling](qualification/dec24/trace-requester/README.md) missed it twice. [Quarter-length requester bursts](qualification/dec24/trace-burst/README.md) missed individual costs on every boot. The [in-place batch experiment](qualification/dec24/trace-span/README.md) missed twice. [Direct p99 reporting](qualification/dec24/trace-rank/README.md) located seven of nine latency misses within the IPC interval. Only nine of 30 boots met every cost limit. [Median diagnostics](qualification/dec24/trace-median/README.md) found shorter post-return times with an inline copy. Two of three copy-only pilots still missed direct p99. [Queue observations](qualification/dec24/trace-wait/README.md) found waits in both requester and serial service. Two sporadic requester boots missed latency. [Shortening both endpoint periods](qualification/dec24/trace-dual/README.md) missed batch rate in all six boots. [Deadline-limited cursor polling](qualification/dec24/trace-cursor/README.md) missed batch p99 in six further boots. [PL011 stall handling](qualification/dec24/trace-uart/README.md) passed partial write and recovery tests. The [shorter Arm serial reservation](qualification/dec24/trace-uart/README.md#ordinary-arm-service-reservation) passed the full gate after two deadline failures on the prior image. Near-second delays remain. [Short status requests](qualification/dec24/trace-register/README.md) still fell back at the active receiver check. [Contiguous 65-call trials](qualification/dec24/trace-adjacent/README.md) missed direct throughput in all three boots. [Serial scheduling and writer trials](qualification/dec24/trace-asym/README.md) missed cost limits. The paired and batch gates now require the root task to confirm all three scheduling bindings. [Register-only collector writes](qualification/dec24/trace-short/README.md) passed two of three paired cost pilots. [Direct notification captures](qualification/dec24/trace-signal/README.md) linked all six long waits to requester replenishment. Enlarging refill storage missed throughput limits in all three pilots. [Identical untraced calls](qualification/dec24/trace-controls/README.md) also exceeded latency limits. [Host scheduling diagnostics](qualification/dec24/trace-preempt/README.md) found long requester waits in all 19 direct calls lasting at least 25 ms. [Pressure report validation](qualification/dec24/trace-snapshot/README.md) now checks order across both kinds of record. [Direct and batch cost limits](https://github.com/jordanhubbard/agentos/issues/492) remain open after the repeated campaign.|
|Endurance and release|[91 Arm boot and handoff pairs](qualification/dec24/soak/README.md) passed in 24 h 13 min on pinned 6ec8036387 for [#460](https://github.com/jordanhubbard/agentos/issues/460).|Repeat on the actual release candidate and qualify the hardware matrix. Serial cost [#492](https://github.com/jordanhubbard/agentos/issues/492) remains open.|

Keep the official Omarchy, hardware attestation and planned RISC-V
guest criteria below distinct from a green native boot or guest test.
The historical release numbers alone grant no additional support.

## Release map

| Release | Theme | Required outcome |
| --- | --- | --- |
| **0.2** | Initial platform evidence and release discipline | Releases become exact-revision, evidence-bound transitions and the systems/security narrative is grounded in retained evidence. The originally planned Ubuntu network desktop proof was deferred to the pinned Debian path. |
| **0.3** | Trust baseline and virtualizer tier | The OS-claim gate proves guest I/O, the image boots only the PDs the root task spawns, `net_virt` and `blk_virt` are real protection domains so TCB invariant 2 holds for net and block, dead code is gone, and TCB.md describes what boots. |
| **T** *(release number unassigned; recommended as 0.4)* | Trust and delegation baseline | The control plane is bound to a build-defined authority envelope, protection-domain images are verified before spawn, the live authority graph is observable read-only, and authority can be delegated and lent as a strict subset by the domain that already holds it. See the ranked corrective actions below. |
| **0.4** | Reproducible Linux, guest graphics, and x86 guest foundation | A pinned Debian guest replaces Ubuntu as the cross-architecture integration baseline, the canonical framebuffer is live on target, generic virtio-gpu plus virtio-input virtualizers drive an AArch64 guest without host-device passthrough, the official Omarchy compatibility ledger is kept current, and a real VMX-backed x86_64 VMM boots Linux reusing canonical net, block, and console services with isolated GPA translation. |
| **0.5** | Persistent x86 desktop platform | A pinned Arch Linux x86_64 guest installs through UEFI, reboots from writable storage, reaches key-only SSH, and runs a Hyprland-class compositor through canonical graphics and input. |
| **0.6** | Official Omarchy qualification | A reproducible official Omarchy artifact installs to encrypted persistent storage, reaches its normal Hyprland desktop, and survives evidence-bound update and recovery gates. |
| **0.7** | Native RISC-V baseline and honest guest startup acceptance | Retain the dedicated RISC-V build/boot paths, require normal FreeBSD multi-user startup and Debian's active multi-user target in functional guest sessions, and publish clean-revision OS/dual-guest evidence with the refreshed systems/security narrative. RISC-V guests and official Omarchy remain outside this release's claims. |
| **0.8** | Durable VNET routing independent of guest NICs — released | V2 VRF/subnet/RIF/port/source/neighbor/route graph, operator-authorized durable C controller, managed-boot quarantine and restart reconciliation. Two Linux fixture VMs qualify routed TTL, live route CRUD with unchanged NICs, isolation and reconstruction with fresh queues. Separate Debian/FreeBSD sessions qualify multi-user behavior. See [VNET](VNET.md) and [v0.8.0](https://github.com/jordanhubbard/agentos/releases/tag/v0.8.0). DHCP/DNS, ACLs, physical uplinks, NAT, IPv6 and HA remain follow-on scope. |
| **1.0** | Dual-architecture qualification | AArch64 and x86_64 claims, contracts, isolation, lifecycle, guest I/O, release evidence, and maintained technical narrative agree on one immutable revision. |

Dependency order:

```text
dual-guest SSH
      |
      v
0.2 network desktop proof -----> 0.2 systems/security narrative
      |                                  ^
      +---- 0.2 release workflow --------+

0.4 declarative guest profiles -> 0.4 Debian integration baseline
              |                              |
              |                    0.4 framebuffer target proof
              |                              |
              +------------------------------+-- 0.4 Omarchy compatibility ledger
      |
      v
0.4 virtio-gpu + virtio-input -------------------+
                                                   |
one data-driven VMM                               |
      |                                            |
      v                                            |
0.4 VMX/x86 VMM -> UEFI/ACPI -> x86 canonical devices
                         |              |
              resources + writable storage
                         |
                         v
                0.5 persistent Arch SSH
                         |
                         v
             0.5 x86 DRM/input/compositor <-------+
                         |
                         v
       0.6 official artifact -> encrypted install
                         |
                         v
            Omarchy desktop -> update/recovery
                         |
                         v
                  1.0 qualification
```

## Trust and delegation baseline — corrective actions from the 2026-10-03 audit

**Release assignment is an open decision.** The recommendation is that this
track becomes 0.4 and the current 0.4 guest-graphics and x86 work shifts to
0.5, because T1 and T3 are prerequisites for any truthful security claim about
work layered on top of them. The alternative — running this track beside the
guest-OS line — is viable but risks the two lines diverging on the CC and
spawn contracts they share. No renumbering has been applied; the release map
above is unchanged pending that decision.

### Threat model

The vendor is trusted; the local operator is not. The build produces
cryptographically signed units and the signing key never exists on the board.
Operators run the hardware, may read anything it holds, and are not assumed to
act in the platform's interest.

Two consequences shape the track. A secret shipped in the image is not a
secret from the operator, so authority must derive from the build rather than
from the confidentiality of a shipped credential. And absent a hardware root
of trust, an operator with physical access can replace the whole bundle
including the key that validates it — so image verification and attestation
have board-dependent scope, recorded per item below rather than assumed.

### Architectural decision: hierarchical delegation, not a central broker

The audit evaluated a proposal for a centralized trust broker that would mint
and cryptographically sign capabilities on request, maintain a check-in
registry, and arbitrate discovery. That design is **rejected** for this
platform, for two reasons recorded here so the decision is not relitigated
without new argument:

1. A broker able to mint arbitrary authority for any requester is by
   construction an ambient authority. Its compromise is total, and hardening
   it does not change that; it only raises the cost of the single event that
   ends the system's isolation guarantees.
2. seL4's integrity argument rests on the authority graph being analyzable.
   Microkit and CAmkES compute that graph offline, which is why
   `system_desc_aarch64.c` is a compile-time table. A runtime minting
   authority converts a statically analyzable graph into a runtime-mutable
   one, discarding the property the platform pays for.

The adopted model is **hierarchical, recursive delegation** (the model Genode
demonstrates on seL4; the model is adopted, not the codebase). Every
protection domain is created by a parent, and a parent may delegate only a
subset of authority it already holds. Authority flows down a tree. There is no
broker, because every delegation is performed by a domain that already held
the thing delegated. The graph stays analyzable as an invariant rather than as
a table: *no domain ever holds authority its parent did not hold.*

Consequences for the original proposal:

| Original requirement | Disposition |
| --- | --- |
| Capabilities at every boundary | Native to seL4; the work is closing the boundaries that currently have none (T1) and making the rest observable (T4) |
| Capability lending for the duration of an operation | Adopted as T5. Implemented as the caretaker pattern: mint a badged, rights-reduced derived capability, revoke on completion. seL4's derivation tree supplies cascading revocation; the platform supplies the bound |
| Cryptographically signed capabilities | Rejected *inside* a node. seL4 capabilities are unforgeable by kernel construction; a signed bearer token is weaker, because it can be stolen and replayed. Signing is retained only at node edges: image verification (T3), attestation (T8), federation (T9) |
| Centralized trust broker | Rejected; see above |
| Check-in registry and discovery with provenance | Replaced by introduction. A domain holding capabilities to two parties introduces them by passing a capability. The capability's existence is the provenance. Within a node this removes the registry rather than securing it |
| Global view of who holds what | Retained as T4, read-only. An observer that can enumerate authority but mint none is not an ambient authority |

The agentic workload requirement that motivated the proposal is accepted and
is the reason T6 exists: the static descriptor cannot express agents created
in response to a task, and that is a genuine limitation of the current design
rather than a conservative virtue.

### Ranked corrective actions

Ranked by risk retired per unit of work, which is not the same as dependency
order. T1 through T4 are mutually independent and may proceed in parallel;
T1 through T3 are ranked first because they retire more risk per unit of work,
not because T4 waits on them. T5 onward are ordered by dependency. T10 was
added after T3 shipped: it does not extend the design, it corrects an
assumption T3 made — that a single compiled-in vendor key is the only trust
anchor — which no board in hand can satisfy without blocking development.

| Order | Release status | Corrective action | Proof |
| --- | --- | --- | --- |
| T1 | shipped v0.6.0 | Bound the `cc_pd` control plane to a build-defined operator authority envelope. `handle_connect` currently records a caller-supplied `client_badge` (`cc_pd.c`) with no check, so socket possession is total authority. Because the operator is untrusted and a build-supplied credential is readable by them, the credential selects an envelope rather than authenticating a principal; operations outside it require vendor-signed authorization. Fix `reap_oldest_session`, which lets an unauthenticated peer evict an established session by exhausting the table | A target test in which an in-envelope operation succeeds, an out-of-envelope one is refused even with a valid credential, and a session-exhaustion attempt fails to evict a live session |
| T2 | shipped v0.6.0 | Replace the `entropy_svc.c` stub with a real entropy PD. No nonce, key, or challenge can be generated on target today | A target test drawing from the service and asserting the driver's source, not a statistical randomness claim |
| T3 | shipped v0.6.0 | Verify protection-domain images before spawn. The root task currently hashes and checks nothing; trust in the PD set is trust in the boot medium. Verification needs only a build-time public key and the existing `libs/pd-support/ed25519_verify.c`, so it does not depend on T2 | A boot that refuses a tampered PD image and names the rejected image, plus an unmodified-image boot through `make gate` |
| T4 | shipped v0.6.0 | Read-only authority observer. Enumerate the live capability derivation state and expose it through a mapping that grants no minting authority. Required before T5 and T6 so that delegation can be checked against an observed graph rather than an asserted one | A target test comparing observed authority against the descriptor for the default image, and a fault probe proving the observer cannot mint or write |
| T5 | shipped v0.6.0 | Capability lending primitive (caretaker). A library, not a service: the holder mints a badged, rights-reduced derived capability and revokes it on operation completion. Useful within the current static PD set, independent of T6 | A target test in which a borrower exercises lent authority, then faults on the same access after revocation |
| T6 | shipped v0.6.0 | Hierarchical delegation and dynamic domain creation. A parent creates a child and endows it from its own authority, with the subsetting invariant enforced and observable via T4. This is the agentic-workload requirement | A target test creating a child that exercises delegated authority and faults on authority the parent withheld, with the observer showing no superset |
| T7 | shipped (gui#17) | `agentos_gui` hardening and a real authority view. Set a restrictive CSP (currently `null`), scope `capabilities/default.json` beyond `core:default`, remove the unused `@tauri-apps/plugin-shell` dependency, and validate the socket path in Rust rather than accepting an arbitrary frontend string. Replace the hardcoded topology graph with the T4 observer feed | GUI tests asserting the command surface is unreachable without the capability grant, and a topology view sourced from observed authority |
| T8 | to file | Measured boot and remote attestation, built on T2 and T3. Supersedes `boot_integrity.c`, whose Ed25519 key is derived from the data it signs and whose signature is discarded. **Gated on hardware:** without a key store the operator cannot extract, an untrusted operator can attest any state, so this must not ship as a claim until a per-board hardware anchor is confirmed | An attestation a host verifier accepts, and rejects after image substitution — admissible only once the signing key is hardware-anchored |
| T9 | deferred | Perimeter signing for cross-node authority. Only required if agentOS federates; capabilities do not traverse a network | Deferred — no proof obligation until federation is scoped |
| T10 | shipped v0.6.0 | Trust anchor tiers (MOK model), extending T3. T3 verifies PD images against a single compiled-in vendor key, which blocks iteration on hardware that has no key store. Introduce three live tiers — `AOS_ANCHOR_NONE` (development: verifies and reports, does not gate), `AOS_ANCHOR_VENDOR` (today's behaviour), `AOS_ANCHOR_MOK` (a machine-owner key that **stands alone**: it does not require the vendor key, and on a MOK-only machine vendor-signed images do not verify) — plus `AOS_ANCHOR_HARDWARE` as a real enum arm whose key source reports unavailable, so later TPM/OTP work is a new key source rather than a redesign. MOK does not defend against the machine owner, who can sign anything; `docs/TCB.md` must say so and must drop its claim that verification is unconditional | Host tests pinning the tier/gating policy, a boot under each tier showing the anchor named in boot output, and a development-tier boot that still reports a digest mismatch without stopping |

Museum constraint: `docs/TCB.md` forbids extending `cap_broker`, CapStore, and
the other quarantined components. None of T1 through T9 may be implemented by
reviving them. `contracts/cap-broker/README.md` additionally describes CNode
operations its implementation never contained, so it is not a specification
either.

Explicitly out of scope for this track: the USB, PCI, and timer service stubs,
and promoting the framebuffer, input, and GPU paths out of their opt-in build
variants. Those are device-class work on the guest-OS line.

Design: [`trust-delegation-design`](superpowers/specs/2026-10-03-trust-delegation-design.md).

## Trust baseline — corrective actions from the 2026-09-10 audit

These make existing claims truthful. Items 1 through 10 ship as release 0.3
("Trust baseline and virtualizer tier"); items 11 and 12 follow. This list records ordering only.

| Order | Corrective action | Proof |
| --- | --- | --- |
| 1 | CI hygiene: drop the vestigial Python setup from `validate-topology`; decide whether cargo-test jobs install `qemu-utils` | ci.yml has no `setup-python`; `cargo test --workspace` green |
| 2 | Move the two-hour Casper live proof to a scheduled workflow; keep the 30-minute initramfs proof per push | `ubuntu-live-nightly.yml` runs it; `ci.yml` does not |
| 3 | `make gate` includes `test-guest-net`, `test-guest-blk`, `test-guest-console`; CI has one `os-claim-summary` job that needs boot + all guest proofs | `make gate` output names guest I/O; CI job graph |
| 4 | ubuntu-live overlay replaces casper-bottom `ORDER` so the agentOS console hook runs before the stalling stock scripts (depends on PR #117) | nightly `test-ubuntu-live` passes well inside 7200 s |
| 5 | PR #118 removed unused trees; PR #144 moved 57 PD implementation/support sources out of `kernel/agentos-root-task/src` and removed the obsolete passthrough examples. The compiled SMC adapter and active SDK/simulator workspace crates remain. | PR #144 records the full gate after relocation; final release qualification must still run on the release revision |
| 6 | Trim `agentos.toml` to TCB PDs plus what `demo-test` needs; rewrite `docs/TCB.md` to name `cc_pd` and describe the real I/O path (virtualizer library in `guest_vmm`, IPC to driver PDs) with the PD split marked as target | booted PD list matches TCB.md; `make gate` and `make demo-test` green |
| 7 | Replace source-grep assertions in `tests/platform` with behavioral tests or delete them | no `grep`-style source assertions remain |
| 8 | PR #117 review items: remove `guest_vmm\|DIAG` printfs, `read_only` follows `media.writable`, reconcile `fault.c` per-tick reads with its comment, FreeBSD boot evidence for the vgic change | PR #117 checks green plus FreeBSD console log |
| 9 | Build `net_virt` and `blk_virt` as real PDs owning the sDDF queue regions; remove per-frame IPC to `net_pd`/`block_pd` | `test-guest-net`/`blk` pass through the new PD boundary; TCB.md diagram and manifest agree |
| 10 | The default descriptor boots the TCB services and native operator client; CC emits `agentOS boot complete`. PR #144 retired `linux_vmm_test.system` and passthrough `ubuntu-overlay.dts`, and relocated non-root-task PD sources. | `make gate` and `make demo-test` must qualify the final release descriptor |
| 11 | `serial_virt` as a real PD following the `net_virt`/`blk_virt` pattern; `cc_pd` becomes its client for guest consoles | `test-guest-console` and `test-ubuntu-virtio` pass through the new PD boundary; TCB.md invariant 2 held for console |
| 12 | PR #149 provisioned isolated generic log rings, read-only identity/configuration pages and persistent notification wakeups; configuration no longer overlaps `0x10005000`. | Recorded full gate, real UART output, three access-fault probes, native runtime/NIC proof and host byte-level tests; requalify at release |

PR #144 merged as
`3f08ed106e13d90ee49d9815f4e7ed87c94e2ac7`; PR #149 merged as
`915afd6356cb01aca1bf78d75cc268c67c456cd9`.

## 0.2 — Network desktop proof and release discipline

**Historical scope change:** Desktop qualification was deferred on 2026-09-09 because Ubuntu systemd stalled before
login under QEMU TCG. The published v0.2 release excludes desktop qualification;
that work moves to the pinned Debian guest path. The release workflow and
systems/security narrative tasks are completed. The desktop acceptance design
below is retained for that follow-on work, not as evidence of a shipped desktop.

The fastest desktop proof deliberately does not wait for a virtual display
device. It starts a graphical session inside the existing Ubuntu ARM64 guest
and carries its remote-display protocol through key-only SSH. This proves that
a desktop workload runs above agentOS networking; it does **not** prove
framebuffer, GPU, keyboard, or pointer virtualization.

Acceptance evidence:

- `make demo-test` proves the underlying concurrent authenticated SSH path.
- `make demo-desktop-test` must authenticate, start the desktop and
  remote-display service, complete a protocol handshake, and verify a non-empty
  frame or screenshot checksum.
- `make demo-desktop` must retain the QEMU instance and print one copyable
  tunnel/viewer command. The viewer remains external to this repository.
- The guest package set, RAM requirement, writable-state requirement, ports,
  credentials policy, and cleanup path are documented.

### Work in scope

- finish the dual-guest authenticated
  SSH prerequisite.
- sustain bidirectional virtio-net
  traffic beyond one host RX descriptor cycle and shared-ring window.
- verify a bounded raw RFB frame
  without adding a viewer.
- prove the network desktop session.
- implement the release workflow.
- publish the original,
  evidence-backed systems/security narrative after the proof and release gate
  are true.

## 0.3 — Trust baseline and virtualizer tier

Release 0.3 is the trust-baseline table above: an OS-claim gate that proves
guest I/O, an image that boots only the 13 PDs the root task spawns, `net_virt`
and `blk_virt` as real protection domains (TCB invariant 2 held for net and
block), the never-compiled code removed, and a TCB page that describes what
boots. Remaining virtualizer work (`serial_virt`) is item 11. The former 0.3
outcomes below moved to 0.4 when this release was scoped.

## 0.4 — Reproducible Linux and guest graphics

Ubuntu was the v0.2 proof-of-life guest. Its retained evidence remains valid,
but it is not the long-term Linux acceptance baseline. The distribution roles
from v0.4 onward are deliberately separate:

- Buildroot remains the smallest deterministic per-device and boot proof.
- A pinned Debian stable generic image is the cross-architecture integration
  guest for net, block, console, lifecycle, provisioning, and release gates.
- FreeBSD remains the second-kernel compatibility guest.
- Official Arch Linux x86_64 is the desktop-platform precursor in v0.5.
- Official Omarchy is qualified only after that reusable platform passes.

Debian replaces Ubuntu in required gates only after it reaches parity on the
same agentOS-owned VirtIO paths. No v0.2 receipt or historical claim is
rewritten. The initial artifact decision and checksums are recorded in
`docs/linux-guest-baseline.md`.

Guest identity must also stop selecting target implementations. Versioned
TOML source profiles are validated and compiled by the Rust host tooling into
a compact, bounded runtime manifest. The target selects generic boot protocols
and device capabilities from that manifest; artifact acquisition, console
matchers, provisioning, and test recipes remain host-only profile data.
Console interaction uses bounded `expect` rules: conjunctions of observed
markers and optional elapsed-time thresholds trigger bounded byte strings with
explicit retry ceilings. This finite declarative state machine is interpreted
only by Rust host tooling, never by a VMM or device-service PD. Debian and
Omarchy extend reusable Linux/Arch profiles rather than introducing new VMM
implementations.

Linux baseline acceptance evidence:

- the dated Debian image, checksum manifest, provisioning input, extracted
  boot artifacts, and conversion to agentOS block media are reproducible;
- AArch64 reaches key-only SSH through agentOS VirtIO net, block, and console
  without QEMU device passthrough or a guest-specific backend;
- the boot contract is documented and tested rather than assuming that the
  image's firmware environment exists in the current AArch64 VMM;
- cold-boot time and failure diagnostics are retained beside the Ubuntu v0.2
  measurement before Ubuntu leaves required gates;
- the same Debian release and provisioning contract extend to amd64 when the
  v0.4 x86 VMM is ready.

### Work in scope

- collapse Linux and FreeBSD onto
  one flavor-driven VMM implementation.
- compile declarative guest source
  profiles into a guest-neutral runtime manifest and host-side test recipes.
- replace Ubuntu live media with the
  pinned Debian integration guest after parity is proven.

### Guest graphics foundation

This release turns display claims into an agentOS-owned path:

1. A host display driver PD owns the QEMU or hardware display resource.
2. `framebuffer_pd` owns surfaces and bounded frame transfer.
3. Generic virtio-gpu and virtio-input virtualizers translate guest queues to
   canonical service operations.
4. Guest descriptors are always translated and bounds-checked as GPA, never
   treated as trusted host pointers.
5. External consumers may observe exported frames through the API; no viewer
   is added to agentOS.

Acceptance evidence is a target-tested create/write/flip/read cycle followed
by Linux DRM/KMS, keyboard, and pointer enumeration and a captured non-empty
guest frame.

The [Spark guest-frame checkpoint](evidence/2026-09-16-spark/guest-frame.json)
records a 1024x768 frame captured from Debian at `9769cefb` on the pending
graphics branch (PR #166). Two exact guest-written pixels survived the
virtio-gpu, framebuffer and CC observer path. This is a revision-specific
frame-transfer result; SSH qualification subsequently failed during banner
exchange. PR #172 addresses the configuration-byte regression in this source.
Input delivery, physical scanout, interactive latency and release integration
remain outside that result.

The [Spark input qualification](evidence/2026-09-16-spark/guest-input.json)
passed at `b0e232f` after the MMIO configuration-byte correction: authenticated
Debian SSH, exact keyboard/pointer events through the public CLI and Linux
evdev, and the full OS gate. This is a separate input-only guest run.

The subsequent [combined qualification](evidence/2026-09-16-spark/graphics-input.json)
passed at `4f45ea1`: the same Debian guest exported a 1024x768 frame with two
exact profile-declared pixels, authenticated SSH, and delivered all four
keyboard/pointer batches with exact Linux evdev packet boundaries. The full
local OS gate passed on that revision. With the shorter CC scheduling period,
the 3 MiB frame transfer completed in 59 seconds. This is bulk capture
throughput, not an interactive display latency result. Physical device
ownership, target peer input isolation, guest resource reclamation/recreation,
and final release integration remain unproven.

### Work in scope

- target-test the canonical
  framebuffer.
- implement guest virtio-gpu and
  virtio-input.
- maintain an evidence ledger for
  official Omarchy architecture, artifacts, repositories, and requirements;
  the maintained snapshot is `docs/omarchy-compatibility.md`.

## 0.4 — x86 guest foundation (same release as the Linux and graphics work above)

x86 support means guest execution, not merely compiling or booting the reduced
root-task topology. The architecture-neutral VMM runtime and guest-flavor
description come first. The x86 implementation then supplies VMX/vCPU state,
EPT-backed guest isolation, interrupt virtualization, boot protocol, and
architecture-specific fault handling while reusing common lifecycle and
device backends.

The initial VMX/EPT entry-and-exit qualification passed on the Intel Linux
host `madmax` at commit `2efbe1e`: `make gate-x86_64-vtx` entered the isolated
HLT guest and checked its exit reason, RIP and instruction length. The
[retained receipt](evidence/2026-09-16-madmax/vmx-hlt.json) records the host,
nested-KVM setting and artifact hashes. This resolves access to a usable Intel
test host. Subsequent Linux execution, canonical I/O, firmware, persistence,
resource and teardown evidence is indexed in
[the September 22 release qualification](evidence/2026-09-22-release/README.md).
The acceptance requirements below remain the contract for final release checks.

Acceptance evidence:

- `make gate` remains green for both root-task architectures.
- A minimal x86_64 Linux guest executes userspace under the seL4 VMM.
- The guest boots through UEFI with generated ACPI and a virtual interrupt
  topology owned by the VMM.
- Net, block, and console requests traverse the same canonical service
  contracts used by AArch64 guests.
- Desktop-class RAM, vCPU, and CPU-feature profiles fail closed when resources
  are unavailable and reclaim all capabilities at teardown.
- Writable guest disks preserve flushed data across reboot and remain isolated
  between concurrent guests.
- Negative tests prove invalid GPA and capability use cannot escape the guest
  domain.

### Work in scope

- implement VMX guest execution.
- implement UEFI and ACPI guest
  boot.
- port canonical guest devices.
- add desktop-class resource
  profiles.
- provide persistent writable guest
  storage.

## 0.5 — Persistent x86 desktop platform

A pinned vanilla Arch Linux x86_64 image is the distribution gate. It
separates reusable platform work from Omarchy's installer, package repository,
and release cadence. Passing this milestone proves an Omarchy-class machine,
not Omarchy itself.

Acceptance evidence:

- installation to writable block storage and successful reboot;
- key-only SSH after reboot;
- UEFI, ACPI, RAM, vCPU, and CPU-feature evidence;
- DRM/KMS and Hyprland-class compositor session startup;
- keyboard and pointer delivery through canonical services;
- a non-empty frame captured through `framebuffer_pd`;
- explicit artifact and package-set provenance records.

### Work in scope

- boot persistent Arch Linux to
  authenticated SSH.
- qualify x86 DRM, input, and a
  Hyprland-class compositor.

## 0.6 — Official Omarchy qualification

Omarchy support begins only when upstream provides a reproducible official
artifact and architecture-compatible package repository. Community AArch64
ports may inform the compatibility ledger, but they do not satisfy this
milestone and must not be presented as agentOS Omarchy support.

Acceptance evidence:

- checksummed official installation media, package repositories, installer
  revision, and complete resource requirements;
- installation through the canonical UEFI, network, and writable block paths;
- Btrfs and LUKS behavior that does not bypass agentOS capability boundaries;
- reboot to key-only SSH from the installed disk;
- the normal Omarchy Hyprland session on canonical DRM/KMS and input devices;
- injected keyboard and pointer input plus a non-uniform captured frame;
- successful pinned update and reboot;
- snapshot-backed rollback or recovery from an injected failed update;
- retained cold-boot timing from vCPU start to key-only SSH and to the first
  non-uniform compositor frame, compared with the pinned Ubuntu desktop proof;
- exact guest release identity recorded in release evidence.

### Work in scope

- qualify an official reproducible
  Omarchy artifact.
- install to encrypted persistent
  storage and reboot to SSH.
- prove the official Hyprland desktop.
- qualify update, rollback, and
  recovery.

## 1.0 — Dual-architecture qualification

Maintainers own the stable release decision. The
release must bind its version, source revision, contracts, gate results,
artifact checksums, limitations, release notes, and presentation edition. A
missing proof is a stated limitation or a release blocker; it is never inferred
from a host test or roadmap entry.

## riscv64 guest port — plan

**Status: planned, not started. Not scheduled against a release.** This section
records what the work is, what it costs, and the gates at which it should be
abandoned. It does not commit anyone to doing it.

### What is already true

riscv64 **platform parity is shipped** (PR #298, `41e6305a`). The architecture
builds, boots through its own loader and `start_riscv64.S`, loads protection
domains from an embedded Ed25519-signed bundle, runs a 9-PD topology with
drivers and virtualizers, and is proven by `make test-riscv64`, which asserts an
exact PD count and zero fault reports and is non-vacuous. The T10 trust anchor
probes and the T3 image-verification probes both run on riscv64 alongside
aarch64 and x86_64 (PRs #306, #307).

What riscv64 **cannot** do is run a guest operating system, and no work in this
repository changes that. Upstream seL4 has no RISC-V hypervisor extension: no
`seL4_RISCV_VCPUObject`, no `src/arch/riscv/object/vcpu.c`, no Kconfig, in any
release 13.0.0-16.0.0 or on master. The H-extension work exists only on a fork
stack.

### What the spike established

`docs/superpowers/specs/2026-10-08-riscv-he-spike-findings.md` reproduced the
fork authors' claim in roughly 70 minutes of work:

- Linux boots to a shell prompt on riscv64 under seL4/Microkit on QEMU.
- `examples/virtio` enumerates virtio-console, -blk and -net and passes real
  traffic through them.
- **Zero patches to seL4. Zero to Microkit.** `build_sdk.py` at the pinned SHAs
  exits 0 in 52 seconds.

So the feasibility question is answered: this is engineering, not research. The
spike also found that the fork's sddf pin no longer exists upstream, which is
what prompted the vendoring decision now implemented in PR #309 — so the
mechanical blocker that made this impossible is gone.

### What the spike did not establish, and why the estimate is large

The spike touched **none** of the work below. Every boot was single-hart. It
exercised no VMID reuse, no TLB shootdown, no FPU state across preemption, no
`sel4test`. It used the fork's **pre-capDL** Microkit, so the capDL
re-implementation and `rust-sel4` — the two largest unknowns — remain entirely
unvalidated. A Linux guest booting is a smoke test.

The fork is also unfinished in ways that are visible by reading it. 167 of its
added lines sit **outside** the `CONFIG_RISCV_HYPERVISOR_SUPPORT` flag, including
`src/arch/riscv/object/objecttype.c:199`, which makes every RISC-V page table
16 KiB whether or not the hypervisor is enabled. `vmid_pool_cap` and
`s2_root_page_table_cap` are declared in the `.bf` and referenced by **zero** C:
VMID management is ASID aliasing. A commented-out kernel-abort check from a
commit named `temp:` is still on the tip.

### Phases

Each phase has an exit criterion and a stop condition. **A phase that misses its
exit criterion ends the port; it does not get an extension by default.**

**R1 — Vendor the stack.** Mirror and submodule `Ivan-Velickovic/seL4@microkit_riscv_he`,
`Ivan-Velickovic/microkit@riscv_he`, `au-ts/libvmm@riscv` and sddf, using the
mechanism in `tools/sdk/vendor.manifest` and `make sdk-provenance`. Add riscv64
hypervisor boards to `tools/sdk/candidate.mk` and `cr2-kernels.sha256`.
*Exit:* `make sdk-provenance` reports every dependency bound to a named commit
with a reviewable delta, and `sdk-candidate` builds a hash-verified SDK carrying
the hypervisor board. *Estimate: 1-2 weeks.*
*Note:* the provenance diffstat stops being review at this delta size. R1 must
state what replaces reading the patch, or the provenance claim weakens silently.

**R2 — Settle the rebase question. This is the real go/no-go.** The spike
rebased the hypervisor delta onto current master: 7 conflict hunks in 6 files,
all build-config or small headers, and `vcpu.c`/`machine.h`/`vspace.c`/
`hardware.c`/every `.bf`/all of libsel4 applied clean. But the rebased kernel
then **failed** — it boots to `dropped to user space` and dies on a boot-info
versus untyped-info mismatch between the fork's Microkit and upstream. Until
that is resolved, "the recurring rebase cost is low" is an inference from
conflict counts, not an observation.
*Exit:* a kernel rebased onto an upstream release boots Linux on QEMU.
*Stop:* if this takes more than 4 weeks, the maintenance model in §R7 is not
affordable and the port should end here. *Estimate: 2-4 weeks.*

**R3 — De-contaminate.** Bring the 167 unguarded lines inside the config flag,
starting with the unconditional 16 KiB page table. Replace VMID aliasing with
real VMID pool management, or document precisely what the aliasing costs and why
it is acceptable. Remove the `temp:` remnants. Rebase libvmm's riscv arm onto
`main` — it is **424 commits behind** and ships a stale copy of
`src/virtio/{net,block,console}.c`, the arch-independent files agentOS depends
on, including a null deref in `virtio_console_handle_rx` already fixed upstream.
*Exit:* a non-hypervisor riscv64 build is byte-identical to one from unmodified
upstream at the same commit; `sel4test` passes on riscv64 in both configurations.
*Estimate: 4-6 weeks.* This is the phase most likely to overrun, because it is
where "attempt to fix guest FPU access" actually gets finished.

**R4 — capDL and rust-sel4.** The fork's Microkit predates capDL; upstream
Microkit now pins `sel4-capdl-initializer` from `seL4/rust-sel4`, whose VCPU bind
is gated `any(all(ARCH_ARM, ARM_HYPERVISOR_SUPPORT), all(ARCH_X86_64, VTX))` and
whose `crates/sel4/src/arch/riscv/object.rs` has no VCPU type. A fourth
dependency, ~300-500 lines, and the Microkit side needs **re-doing on capDL, not
rebasing**.
*Exit:* a current-Microkit SDK with riscv64 hypervisor support builds and boots
the libvmm examples. *Estimate: 3-5 weeks.*

**R5 — agentOS integration.** A riscv64 VMM protection domain, a guest entry in
`system_desc_riscv64.c`, and the sDDF plumbing. `guest_vmm.c`'s current `__riscv`
arm is a same-privilege `jalr` with `_guest_kernel_image` permanently NULL — it
is **not** guest support and must be replaced, not extended. The riscv64 PD count
(currently 9) will change; `make test-riscv64` asserts it exactly and the new
count must be justified, not loosened.
*Exit:* a guest boots under agentOS on riscv64, not merely under libvmm's own
examples. *Estimate: 3-5 weeks.*

**R6 — Proofs and CI.** riscv64 equivalents of `test-guest-net`, `test-guest-blk`
and `test-guest-console`, joined to `gate` **and** to `os-claim-gate` as explicit
steps, since no CI job invokes `make gate`. Each proof must be demonstrated to
fail before it is trusted: this repository found **five** checks in a single week
that looked like coverage and proved nothing.
*Exit:* the guest I/O proofs run on riscv64 in CI and have each been seen to fail.
*Estimate: 2-3 weeks.*

**R7 — Hardware, and the standing cost.** Everything above is QEMU. The fork
author's own status reports serial IRQ passthrough broken on HiFive P550, so
nothing here predicts the silicon being built. Steady-state maintenance is
**45-65 person-days per year** (~0.25 FTE), rising in year one, against a
roughly quarterly seL4 release cadence.

### Total and the decision it implies

**16-30 person-weeks**, plus ~0.25 FTE forever. The feasibility study's 16-26
range is credible as a floor; the spike's author widened the top to ~30 after
first-hand contact, on the grounds that static reading systematically
understates this kind of work.

The line from the study that survived contact best: the fork is **cheap to carry
and expensive to be answerable for**. Resolving `include/machine/fpu.h` during
the rebase meant keeping both sides with no way to know whether that is correct
— no test, no upstream to check against. That is the shape of the whole
commitment.

**Do not start R1 without a named engineer owning riscv64 virtualisation for a
year.** The failure mode is not that the port fails; it is that it half-succeeds,
becomes demonstrable, never gets R3, and quietly becomes load-bearing.

### Verification: what is and is not given up

An earlier version of this analysis claimed that enabling the H-extension would
forfeit the RV64 binary-verification result. **That was wrong**, and it was the
strongest argument raised against the port:

- `configs/include/AARCH64_verified_include.cmake` sets
  `KernelArmHypervisorSupport ON`. **AArch64 EL2 is verified**, with
  `VCPU_A.thy`, `VCPUAcc_A.thy` and `ArchVCPU_AI.thy` in l4v. The correct
  analogy for RISC-V H is x86 VT-x, which has no proofs at all.
- The RV64 verified configuration pins platform `hifive`,
  `KernelRootCNodeSizeBits 19`, `ExtF`/`ExtD` off and non-MCS.
  `qemu-riscv-virt` is not among its platforms.
- Microkit's `build_sdk.py` sets `KernelIsMCS: True` globally, and seL4's own
  `config.cmake` describes MCS as "not verified". **No Microkit build on any
  architecture is a verified configuration.**

agentOS therefore never held the RV64 proof. What a port costs is the *option*
of pursuing it later, not a property the project has today. Verifying RISC-V H
would be a separate effort of **two or more person-years of Isabelle** —
`spec/abstract/RISCV64/Hypervisor_A.thy` is a one-line no-op stub and no RISC-V
`VCPU_A.thy` exists — and should be treated as out of scope rather than deferred.

### Upstreaming

Not a viable primary path on this timeline. Yanyan Shen and Ivan Velickovic,
who wrote all the RISC-V H code that exists, are **both on the seL4 technical
steering committee**, and in four years no RFC has been filed. Acceptance is not
the blocker; capacity is. Comparable RFCs have run 195 and 271 days; the closest
analogue, RFC-15 (CHERI), has been open more than two years. Upstream explicitly
accepts unverified platforms in `CONTRIBUTING.md`, so verification is not what
keeps this out either. Contributing the work upstream after R3 is worth doing on
its own merits; it should not be on the critical path for any agentOS release.

## Roadmap maintenance

- Review and update the authoritative `DESIGN.md` for every release, including
  patches, and reconcile overview and implementation guidance with it.
- Human maintainers choose when a minor or major release is scheduled.
- GitHub Issues and Projects track execution. This file records ordering and product boundaries,
  not live completion state.
- Every release outcome names the command and retained artifact that prove it.
- Current behavior, current limitation, near-term investment, and long-term
  direction remain distinct in documentation and presentations.
- Significant scope discovered during a release is assigned to a later
  milestone unless it is required to make an existing claim truthful.

### Status after v0.6.0 (2026-10-06)

T1–T7 and T10 shipped. T1–T6 and T10 are in the `v0.6.0` tag (receipt bound to
`6991227b`, 258 target proofs); T7 is `agentos_gui` PR #17.

Also fixed after the release, in `fff9ab12` (PR #300): `fault_handler` declared
`fault_ring_vaddr` and never assigned it, so the PD stored through NULL and had
been **dead on arrival on every architecture** since it was written. Nothing
noticed because no test asserted a TCB PD was alive — with the fix removed, the
boot gate still passes green while the new `make test-fault-handler` fails.
That test is now in `gate` and in `os-claim-gate`.

**Not shipped, and why:**

- **T8** (measured boot and remote attestation) remains gated on hardware. An
  untrusted operator can attest any state without a key store they cannot
  extract, so this must not ship as a claim until a per-board hardware anchor
  is confirmed. Nothing in the T10 tier work changes that: `AOS_ANCHOR_HARDWARE`
  is a defined key source that reports unavailable and claims nothing.
- **T9** stays deferred; no proof obligation until federation is scoped.
- **riscv64 architecture parity** (PR #298) is open and deferred by decision. It
  builds, boots, verifies a signed PD bundle and starts 9 of 9 PDs, but cannot
  run guests: upstream seL4 has no RISC-V hypervisor extension in any release or
  on master. See
  `docs/superpowers/specs/2026-10-06-riscv-hypervisor-fork-feasibility.md` for
  the measured cost of forking.

**Correction to an earlier claim in this document's surrounding work.** It was
repeatedly stated that enabling the RISC-V H-extension would forfeit the RV64
binary-verification result. That is wrong, and the error ran the other way too:
`configs/include/AARCH64_verified_include.cmake` sets
`KernelArmHypervisorSupport ON`, so AArch64 EL2 **is** verified. Meanwhile
Microkit's `build_sdk.py` sets `KernelIsMCS: True` globally and seL4's own
`config.cmake` describes MCS as "not verified" — so **no Microkit build on any
architecture is a verified configuration**, and agentOS never held the RV64
proof to lose. What a fork would cost is the option of ever pursuing it, not a
property the project currently has.
