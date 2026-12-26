# Independent installed launchers

[Issue 470](https://github.com/jordanhubbard/agentos/issues/470) uses
the [installed PC99 and ARM virt inputs](../enrollment/README.md) with
the empty ARM profile. Use the same Linux toolchain and a kernel with
Landlock ABI 6 and seccomp. In the initialized Linux checkout, prepare
the ordinary files as in that procedure, stopping before the first
nodes command. Run the source-built harness.

```sh
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-zpq2Mm"
TMPDIR=/var/tmp timeout -k 20 660 make qualification-installed-cold
```

Use the printed cluster-cold directory. Each attempt has its own
reservation input, result, diagnostics and events. Successful attempts
also have pc99 and armvirt directories with serial capture. Check
result.json for cleanup. Keep all inputs private. A new invocation
provisions an independent disposable lab.

## Recovery boundary

The Linux test harness keeps the reviewed files, mTLS credentials and
etcd data directories across launches. The recurring process starts
from a fresh executable, its delegated files and a request on stdin.
No board or launcher remains alive across the three-voter restart.
The harness and OS stay alive. The test does not restore an operator
after host loss or transfer a running workload. See the
[authority inventory](../../../TCB.md#cold-installed-launchers).

If an attempt ends without an authenticated release, stop dispatch.
Read the durable owner and consumed nonce after quorum returns. A grant
timeout is insufficient to clear ownership. The first recovery test
checks the exact pre-boot exit and absence of either emulator launch
before a conditional operator release. Later cuts need separate process
or hardware fencing. Do not delete the voter data to force a restart.

## December 23 results

The [final source overlay](overlay.sha256) on 2827e882fa ran with
Linux x86_64, QEMU 10.2.1, Rust 1.98.0 and etcd 3.5.16. The
[dedicated suite](cold5.json) passed in 118.199 seconds with zero tracked
children and scratch removed. [Operator events](operator.jsonl) record
13 distinct reaped launchers, three preserved voter identities and the
conditional release after the interrupted acquisition. Compare the
[reservation inputs](reservations.jsonl), [selected child events](launchers.jsonl)
and [serial hashes](serial.sha256). Full logs remain in the private
cluster-cold-PXO0g1 run directory.

|Attempts|Observation|
|---|---|
|unpublished, first, replay|A staged grant alone failed. The published grant booted both installed images. Its replay failed.|
|expired, minority|The two-second grant disappeared. Two voters were then killed. The transaction client hit the nine-second deadline. After quorum returned the operator verified no owner or consumed nonce.|
|retired-controller, stale-request|The previous principal lost access. The new principal could not publish a grant or use the stale request.|
|copied, rewritten, stale-media|Rejected a PC record copied over ARM, a byte-identical ARM record at a different revision and a one-byte change to private ARM U-Boot.|
|interrupted, unfenced, second|The launcher exited with status 86 immediately after reservation. A fresh grant failed until explicit fencing. Both replacement boards booted, answered probes and retired.|

Before the client deadline, [two](cold2.json) [runs](cold3.json)
timed out at the 150-second launcher bound during minority operation.
The etcdctl transaction process remained live well past its requested
five seconds. Its replacement is killed and reaped locally on timeout.
The post-quorum check is required even if local cancellation succeeds.
The earlier runs used the cluster-nodes entry point during development.

## Active launcher loss

[Issue 472](https://github.com/jordanhubbard/agentos/issues/472) extends
the same Make scenario. The earlier result above covers a pre-boot cut.
The [Linux operator](../../../../xtask/src/qualification/quorum/membership/cold/loss.rs)
now exercises a separate interruption after the launcher has probed
both running boards and checked their identities against etcd.

The trusted local test operator registers as a child subreaper. It
requires two distinct direct children of the fresh launcher, checks
their executable names in procfs and compares both reported tokens with
the current quorum values and certificate identities. It kills only
the launcher it started. Linux delivers SIGKILL to the two QEMU
processes through their existing parent-death bindings. A missing
wait status, another exit cause, a changed token, a timeout or lack
of quorum aborts the handoff. A numeric PID or a saved report by itself
has no fencing authority.

The test attempts a new reservation while both old memberships and
their owner remain in etcd. After refusal the operator tests a stale
pair, compares both active records and the exact owner, checks for an
absent fence, then writes both retirements and the fence and removes
the owner in one transaction. A replay and an obsolete predecessor
request must fail before fresh admission. The interrupted pair uses
the empty ARM profile and the PC99 diagnostic disk.

The operator and QEMU binaries are trusted and share one Linux kernel.
The original active-loss test could not fence a different host, recover the operator
from persisted evidence, protect external writable storage, or resume
guest execution. Without the quorum proof below, keep the reservation and follow
the recovery boundary above. Never clear ownership based on a lease
timeout or a missing PID.

The expanded [run](active-loss.json) took 168.891 s using [these
sources](active-overlay.sha256) and the same installed input profiles.
The first attempt failed at 113.955 s when the operator tried to
read node state using the already revoked controller certificate.
The rerun selected the replacement controller for those reads.

The [operator events](active-operator.jsonl) record 17 distinct
launcher PIDs. The operator killed launcher 3290597 and reaped its
two QEMU children, 3306441 and 3323001, both terminated by SIGKILL.
The [transactions](active-transactions.jsonl) show rejection of a
stale ARM token, atomic release of the exact pair and rejection of
the replay. The [board events](active-boards.jsonl) show refusal while
owned, refusal of stale predecessors after fencing and admission of
the replacements. [Serial hashes](active-serial.sha256) cover all
eight launches. The suite checked the original media, reaped the
launchers and removed scratch. Local evidence remains under
cluster-cold-3lKV90. Run the same Make command above to reproduce.

## Fencing operator restart

[Issue 473](https://github.com/jordanhubbard/agentos/issues/473)
extends the same Make target. The first run stopped at 117.327 s.
The publisher pointed the launcher at a partial key directory. A
missing file did not satisfy the required permission denial. The
launcher now checks the original authority tree. The publisher uses
temporary links to the existing credentials, avoiding another copy
of the root key. The harness removes the private directory after
waiting for SIGKILL.

The [source overlay](operator-overlay.sha256) on 5394ddb863 passed
in [159.803 s](operator-restart.json) with eight board launches and no
remaining tracked children. [Selected events](operator-restart.jsonl)
are grouped by process. Each process has its own elapsed clock.
Full local evidence is in cluster-cold-Mmbv1H.

1. Operator 1640837 waited for both Linux child exits. Release with no
   published proof failed. The operator compared the owner and both
   active tokens and created a single-use record in fences/cold/
   under the owner nonce. Delegated PC, ARM and controller identities
   were denied writes and deletes there.
2. The harness killed that operator before release. It stopped all
   three voters and restarted them from disk. The complete key and
   revision snapshot matched. Competing dispatch and a stale conditional
   retirement failed.
3. Operator 1683096 started with no prior nonce or predecessor tokens.
   It read the current owner and both certificate-bound tokens from
   quorum. One transaction compared the owner, active pair, exact proof
   and absence of an earlier retirement. It consumed the proof, retired
   both tokens, recorded the fence and released ownership together.
   A replay and an old pair failed. Fresh authenticated boots succeeded.

For an interrupted release, read the quorum state before retrying.
A consumed record requires matching retirement history. A pending proof
permits only the guarded transaction against the same active pair. A
missing or inconsistent proof requires independent fencing. Never
reconstruct a proof from logs. The trusted harness still holds the
credentials and storage. This experiment covers death after proof
publication on one Linux host. It cannot recover a lost host or
authorize reuse of remote writable storage.

## Operator loss with live boards

[Issue 474](https://github.com/jordanhubbard/agentos/issues/474)
adds a second cut to `make qualification-installed-cold`. Acceptance
requires the previous restart case, a live operator death before
publication, independently witnessed descendant exits, failed release
without proof, continuing exclusion across voter restart and new
authenticated boots after conditional retirement.

The Linux harness becomes a subreaper before starting the second
operator. It checks that its child has exactly one launcher running
the expected executable. It matches the launcher's two children to
the two running tokens and board executables. The harness signals
only its own operator. It requires the operator's SIGKILL status and
collects individual waitpid results for the adopted launcher and each
emulator. All three must also have died by SIGKILL. It checks that
the same owner and pair remain and that the proof is absent. A
conditional release must fail before the harness publishes its proof.
The same quorum restart, replacement, stale and replay checks follow.

The [tested files](live-operator-overlay.sha256) on 5ba18dbae8 passed
in [207.238 s](live-operator.json). The [process records](live-operator.jsonl)
show operator 2267577, launcher 2267578 and QEMU children 2282814
and 2298925. Replacement 2314394 consumed the proof. [Board records](live-operator-boards.jsonl)
cover six PC99 and six ARM virt launches across both cuts. Local
evidence is in cluster-cold-AZ3b4n. Scratch was removed and no tracked
children remained. The same files passed `make test-host policy-check`
and the locked xtask unit run with 377 passes and one ignored test.

Both cuts rely on the same Linux kernel and the trusted harness. If
the last witness dies before publication or any exit cannot be proved,
leave ownership in place and stop dispatch pending independent fencing.
Neither test transfers guest CPU state or grants storage ownership.

The [operator restart regression](operator-gate.txt) passed 45 board
checks on the first operator overlay. The later live operator cut was
tested separately with the installed suite and host checks above.

## Last witness lost before publication

[Issue 476](https://github.com/jordanhubbard/agentos/issues/476) adds
a third cut to the same installed suite. The operator alone receives
the launcher and both emulator exit statuses. After those waits, a
private marker synchronizes the fault. The harness kills the operator
before it publishes the seal. Diagnostic logs confer no authority.

Restart all three voters and compare the durable inventory. Execute
the normal replacement with no original request identity. Require exit
1 and a single failed root transaction from the precise owner to
reaped-pair. An executable error or timeout fails this check. A newly
issued grant with the previous retirement inputs must receive a refusal
without starting either board. Both the active owner and unretired
member states prevent reservation. Check both running tokens and owner
before and after restart, after release refusal and after the new
attempt. The proof and fence record must remain absent.

The [run](last-witness.json) on eb358d6b22 with [these source files](last-witness.sha256)
took 229.319 seconds. Reproduce with the installed inputs above.

```sh
TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-cold
```

[Selected process events](last-witness.jsonl) are grouped by source
directory with local elapsed times. The full local run is cluster-cold-o0zN28.
It contains seven PC99 and seven ARM virt starts. Operator 2969268
reaped launcher 2969269 and boards 2983584 and 2996874. Replacement
3004378 failed to release the reservation. Launcher 3005662 refused
the fresh grant. Both earlier recovery paths succeeded. Scratch was
removed and zero tracked children remained. The same source passed
make test-host policy-check and the locked xtask tests (383 main
tests passed, one ignored).

Keep the pair unavailable until independent fencing establishes
exclusion. The test ends by disposing of the isolated lab. It demonstrates
refusal under one trusted Linux host, without a physical fence,
automatic recovery or any surviving right to write guest storage.

## Independent live observer

[Issue 477](https://github.com/jordanhubbard/agentos/issues/477)
adds a separate cut before the no-witness control. Run the same
`TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-cold`
with the installed inputs above. Linux must support
[process descriptors and hangup after reaping](https://man7.org/linux/man-pages/man2/pidfd_open.2.html).

The trusted Linux harness separately observes the operator's single
launcher and its two QEMU children. It checks process ancestry, executable
names and both quorum identities around opening three process descriptors.
The launcher's active marker and observer acknowledgement only order
the fault. The observer reads no PID or exit status from logs. It holds
the descriptors until the reaping operator dies before publication.
All three must report POLLIN and POLLHUP. A live process, missing
reap or unexpected poll event prevents publication. The existing
transaction still compares the owner and both member tokens.
The normal replacement must consume the proof once after voter restart.

[Installed run](observer.json) cluster-cold-iEQaNP on 34e5194044
with [these inputs](observer.sha256) took 272.698 seconds. The
[selected events](observer.jsonl) group local timestamps by source.
Launcher 64279, PC99 78138 and ARM virt 90269 changed from poll
flags [0,0,0] to [17,17,17]. Operator 64260 died before publication.
Replacement 105357 consumed the proof, stale reuse failed and both
new incarnations booted. The full suite recorded nine launches of
each architecture, including the unchanged last-witness refusal.
Cleanup removed scratch and left zero children.

The same files passed make test-host policy-check, locked xtask tests
(384 main tests passed, one ignored), and
[make qualification-cleanup](observer-cleanup.json) with four faults.
The unrelated sentinel survived. The trusted launcher must keep the
exact pair quiescent while observed and spawn no replacements.
The host kernel, controller, observer, executable paths and voters
remain trusted. This cannot attest to physical power loss, exclude
remote storage access or recover after all local witnesses die.
