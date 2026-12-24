# Independent installed board processes

[Issue 479](https://github.com/jordanhubbard/agentos/issues/479).
This Linux experiment separates QEMU custody by node. The earlier
[monitor rotation](../installed-service/README.md) uses one launcher
and a different protocol. Neither experiment installs a host daemon.

## Reproduce

Prepare the [cold suite inputs](../../dec23/cold/README.md) on Linux
with the pinned SDK, QEMU, etcd and etcdctl. Use the December 23
[Cargo lock](../../dec23/guest-disk/qualification.lock). Set the
installed PC99 disk path and digest as in the enrollment procedure.
Supply the ARM virt boot archive, firmware and empty registry profile.
Keep private scratch on a filesystem supporting hard links and use
a kernel with Landlock ABI 6, seccomp and process descriptors.

```sh
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-zpq2Mm"
TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-agents
```

Use the printed cluster-agents directory. Preserve the main and worker
event logs separately. Each process has its own monotonic time origin.
The guardian cleans up lab processes and disposable disk copies. These
tests never operate on physical boot media.

## Authority

```text
trusted Linux harness and subreaper
    |  root and controller credentials
    v
three private etcd voters over mTLS
    |                                  |
    | PC99 control and reply           | ARM control and reply
    v                                  v
confined PC99 worker               confined ARM virt worker
    | QMP                              | QMP and command UART
    v                                  v
PC99 QEMU                          ARM virt QEMU
```

Each worker receives one node key and its own read-only staged
media. The Linux process restrictions are applied before opening
the node key or starting QEMU. Direct opens of the peer's key and
disk must fail with permission denied. The harness and all node
processes remain trusted. The worker and its emulator share a host
confinement boundary. In particular this does not isolate the
node's credential from a compromised local emulator.

|Authority|Read|Write|
|---|---|---|
|Node|Own enrollment, state, command and proposal|Own proposal only|
|Controller|Enrollment and nodes|Nodes, including commands, retirement and instance history|
|Lab administrator|All voter state and staged inputs|Roles, certificates, enrollment and lab lifetime|

A controller transaction reserves an empty or exactly retired slot
with a never-used nonce. Before starting a board the node transaction
checks enrollment bytes and revision, reserved state and empty proposal.
The node proposes the certificate-bound incarnation. The controller
compares the proposal, enrollment and reservation, records the instance
once and activates it. The worker accepts ordered probe and drain
requests for that token. Each acknowledgement compares command and
state together. Drain requires a successful comparison before QMP quit
and a second comparison afterwards. Polling uses a 200 ms interval,
a 300 second service deadline plus in-flight operations, and at most
128 commands per process.

For injected loss the parent pins its sole QEMU descendant under the
selected worker, kills the worker, waits for that specific adopted
emulator and requires SIGKILL. Only then does it retire the matching
state and receipt. Normal drain requires the worker to exit cleanly.
Absent a confirmed outcome, preserve the reservation and require an
independent fence. A missed reply cannot authorize another launch.

## Results

Base 92b5cc5ff8 with [these inputs](overlay.sha256). The
[initial run](node479.json) failed before boot with an
[etcd permission error](admission.stderr). Granting read alone
on a proposal key replaced its previous write permission. The
[correction](node479b.json) granted read/write on precisely that
key and added explicit peer-write and own-state denial checks.
That single-loss run passed in 52.038 seconds.

The [two-loss run](result.json) cluster-agents-P5hkE8 took 71.995 s.
[Selected events](events.jsonl) retain process-local timestamps and
the controller's ordered acknowledgements.

|Fault|Retired worker and emulator|Survivor|New worker and emulator|
|---|---|---|---|
|ARM loss|132422 and 132845|PC99 worker 91113|140542 and 141060|
|PC99 loss|91113 and 106846|ARM worker 140542|149831 and 165476|

The original PC99 worker acknowledged three probes with the same
incarnation. PC99 checks demonstrate process survival and QMP running
status only. The replacement ARM worker acknowledged four probes
and drain. Each checked the seL4 command channel for an empty guest
registry. Both duplicate and stale ARM attempts failed before QEMU
creation. Final images matched the original hashes. The final workers
drained, scratch was removed and no child remained.

The two workers still share the host kernel, harness lifetime, private
quorum and administrator. They assume trusted workers and controller.
There is no remote power or writable storage fence, independent physical
host, guest migration, or application continuity guarantee here.

### Regression checks

The final inputs passed `cargo test --locked --offline -p xtask`
(385 main tests passed, one ignored), `make test-host policy-check`,
[make qualification-installed-service](service.json) in 48.854 s and
[make qualification-installed-cold](cold.json) in 269.593 s with
18 boots. The latter two directories are cluster-service-SpcISR
and cluster-cold-fyk2sG. This change affects the Linux qualification
harness, with no target image or kernel changes.

## Credential replacement

[Issue 480](https://github.com/jordanhubbard/agentos/issues/480).
Earlier workers received the same private key on replacement.
A stale launch request failed, but anyone retaining the old credential
still had the node role. That role includes writing the proposal used
for acknowledgements. The installed-agents suite now stages a distinct
mTLS identity for each replacement. Run the same Make command above.

The trusted lab administrator creates the successor with no role.
After local process loss, remove the node role from the old identity
and test denial. The controller retires the fenced incarnation. A root
transaction compares the previous certificate and media registration,
its exact revision, the retired token, its reaped marker and an empty
proposal key. Only then change enrollment. Read back the new record
and revision before granting the existing narrow role to the successor.
The child receives one staged certificate and key under its local alias.

The [run](rotation.json) on 7ac05e8239 plus [these files](rotation.sha256)
took 77.873 seconds. The [selected process records](rotation.jsonl)
are grouped by source with local clocks. Full local evidence is in
cluster-agents-uUZ8SE. For each node the pre-retirement attempt, wrong
revision and replay failed. ARM enrollment moved from revision 3 to 19
and PC99 from 2 to 33. Each old identity attempted to write a correctly
formatted acknowledgement for the live replacement's next request
before and after restarting all three voters. All four writes and the
old command reads were denied. The new identities retained no peer
write authority. Both answered new challenges and drained. Scratch
was removed and no tracked child remained. The same files passed
`cargo test --locked --offline -p xtask` (385 main tests passed,
one ignored) and `make test-host policy-check`.

The issuer and harness retain the old test keys. Denials exercise new
etcdctl calls with the old credentials. They do not establish TLS
session eviction or certificate revocation outside this quorum.
Enrollment and role administration are separate operations. In a gap,
keep the node unavailable and reconcile the exact enrollment and role
assignments before any retry. This run tests one replacement per node
with the administrator alive throughout.

## Recovery after issuer loss

[Issue 481](https://github.com/jordanhubbard/agentos/issues/481)
extends the installed-agents command above. One trusted administrator
serializes changes and retains its private credentials, the voter data
and immutable boot inputs. The harness kills only disposable issuer
children. A replacement executable gets the node name, endpoint,
media and evidence locations, public certificates and privileged
quorum credentials. It gets no previous issuer memory, stage, grant
decision, revision or incarnation token.

The publisher checks the retired token, exit fence, absent proposal
and control, old enrollment and revision. One root transaction records
the new enrollment and a pending authorization in rotation/NODE.
A fresh issuer reads the retirement, recomputes certificate and media
identities and requires the authorization and enrollment to share a
modification revision. It compares both values and revisions with the
fence and retirement before acting. The lost principal must have no
role. Read the successor's role set, grant only if absent, and verify
both sets again before conditionally recording completion. Refuse a
missing, independently written or consumed authorization.

|Node|Injected loss|Fresh issuer decision|Enrollment revision|
|---|---|---|---:|
|ARM virt|After publishing, before granting|Granted the missing role|21|
|PC99|After granting, before completion|Confirmed the existing role|38|

[Run cluster-agents-GYAHnq](issuer.json) used 8db51a76a8 with
[these inputs](issuer.sha256) and took 102.078 seconds. The
[selected records](issuer.jsonl) are grouped by source. Each issuer
death was followed by all three voters restarting before reconciliation.
A third quorum restart repeated the credential denials after both
replacements. Each node rejected all three invalid authorization
controls. Both new workers answered and drained. Scratch was removed
with zero children left. Locked xtask tests (385 main tests passed,
one ignored) and make test-host policy-check passed on the same inputs.

Role assignment is a separate RPC from the data transaction. This
requires one trusted administrator and excludes concurrent administrative
writers. The PC99 fault follows a successful grant reply. No claim is
made about a lost in-flight RPC, automatic authority failover, continuous
availability, simultaneous physical failure or exactly-once operation.
If there is no matching pending decision, keep the node unavailable
and verify the old fence, actual roles and enrollment independently.

## Competing rotation issuers

[Issue 482](https://github.com/jordanhubbard/agentos/issues/482).
The installed-agents command above now races two executable instances
per node. They use one trusted administrator and one private quorum.
The issuer must claim rotation-claims/NODE in a transaction comparing
the pending record, enrollment, both revisions, retirement and fence.
A claim contains the rotation revision and a random nonce. It has no
lease. Completion records consumption and removes the matching claim in
one transaction. A failed or ambiguous acquisition cannot issue a grant.

The harness holds the original issuer at a known point with no
outstanding grant RPC. It checks that the recorded claim matches the
quorum, tries another issuer, kills and waits for the exact original
child, restarts the voters and tries another issuer again. Both attempts
must fail. Only then may the harness conditionally release the original
claim. Timing out cannot establish process death. When the exit status
or RPC outcome cannot be established, leave the claim in place.

Both replacements finish validation before the harness releases their
start barriers. They compete in etcd. The winner waits while the
harness checks the loser's refusal and attempts a delayed release using
the dead issuer's nonce. The delayed release must fail. The winner
then rechecks its authority and reconciles the actual role assignment.

|Node|Winner PID|Refused PID|Grant attempts by winner|
|---|---:|---:|---:|
|ARM virt|2300545|2300547|1|
|PC99|2358776|2358805|0|

[Run cluster-agents-oGTlE8](claims.json) used 0cb0c76f8f with
[these inputs](claims.sha256). The [selected events](claims.jsonl)
are grouped by source and use process-local times. The PC99 original
issuer had already granted the role. All controls, replacement probes
and drain passed in 105.473 s. No children or scratch remained.
The same inputs passed the locked xtask tests (385 main tests passed,
one ignored) and make test-host policy-check. This covers cooperating
issuers under one administrator. An independent root writer can bypass
the protocol. That run covered quiescent cuts only.

## Grant interrupted in flight

[Issue 483](https://github.com/jordanhubbard/agentos/issues/483) covers
the same local Linux lab with two QEMU boards and three disposable etcd
voters. Use the inputs above, base 45dfb2cefe and the
[qualification source hashes](inflight.sha256).

```sh
sha256sum -c docs/qualification/dec24/node-agents/inflight.sha256
cargo test --locked --offline -p xtask
make test-host policy-check
TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-agents
TMPDIR=/var/tmp AOS_TEST_GRANT_LOSS=1 timeout -k 20 720 make qualification-installed-agents
```

The fault mode stops both followers and submits one real ARM grant to
the leader. Its authenticated metrics must show one more started call
and no additional handled call. The harness then stops the leader too,
waits for a group stop with waitid, kills the issuer and verifies SIGKILL
on both issuer and adopted etcdctl child with empty client stdout.
The leader stays stopped through reap. All pauses target child processes
of this run and have cleanup guards.

The [first trial](inflight-first.jsonl) showed why a sample after client
death alone cannot identify the interruption. The handled count had
already caught up. The [next trial](inflight-status.jsonl) recorded
gRPC Unknown, yet the role survived voter restart. The later tests
also hold the leader. There is a sampling interval between the pending
counter observation and the stop. Neither the counters nor silence on
stdout establishes the transaction outcome.

The harness resumes the leader, samples again, resumes the followers,
waits for the handled counter and checks actual role state. It keeps
the original claim through restart of all voters and checks each endpoint
for the old and new role assignments. Only then can the competing
issuers reconcile. This tests one supervised failure with cooperating
writers. It does not fence remote hosts or provide exactly-once RPCs.

|Final run|Duration|ARM winner grants|PC99 winner grants|
|---|---:|---:|---:|
|[Injected QOAuAl](inflight.json) · [selected events](inflight.jsonl)|119.903 s|0|0|
|[Ordinary EU4WyP](inflight-control.json) · [decisions](inflight-control.jsonl)|114.506 s|1|0|

In QOAuAl the leader showed 4 started and 4 handled, then 5 and 4
before its stop, then 5 and 5 on resumption with one new Unknown.
All three endpoints reported the replacement role and old role removal.
Both runs rejected stale releases, drained and left no children or
scratch. The main xtask test binary passed 386 with one ignored.
The host and policy checks passed. Earlier snapshots with distinct
source hashes (first, status and [process pause](inflight-pause.jsonl))
are diagnostic evidence only. Only the final pair used group stop checks.
