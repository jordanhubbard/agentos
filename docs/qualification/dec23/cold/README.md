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

One external operator keeps the reviewed files, mTLS credentials and
etcd data directories across launches. The recurring process starts
from a fresh executable, its delegated files and a request on stdin.
No board or launcher remains alive across the three-voter restart.
The operator and OS stay alive. The test does not restore an operator
after host loss or transfer a running workload. See the
[authority inventory](../../../TCB.md#cold-installed-launchers).

If an attempt ends without an authenticated release, stop dispatch.
Read the durable owner and consumed nonce after quorum returns. A grant
timeout is insufficient to clear ownership. The only automatic recovery
here checks the exact pre-boot exit and absence of either emulator launch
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
This procedure cannot fence a different host, recover the operator
from persisted evidence, protect external writable storage, or resume
guest execution. If the operator dies, keep the reservation and follow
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
