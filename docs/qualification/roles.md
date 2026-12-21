# Workload authority in the local quorum lab

The [role experiment](../../xtask/src/qualification/quorum/roles.rs) uses
etcd and etcdctl 3.5.16 on Linux. It relies on the [etcd 3.5 role and
certificate model](https://etcd.io/docs/v3.5/op-guide/authentication/rbac/)
and [separate client and peer TLS settings](https://etcd.io/docs/v3.5/op-guide/security/).
Each run generates disposable one-day certificates with OpenSSL. The test
trusts explicit client certificates, authenticates their common names and
uses passwordless accounts. Each voter has a peer identity and a separate
server identity. The native client API is on loopback and the gRPC gateway is
disabled. The lab clears inherited etcdctl and proxy settings.

## Reproduce

Use the [qualification toolchain](runbook.md), including OpenSSL, etcd and
etcdctl on PATH. Run the isolated store experiment first.

```sh
export TMPDIR=/var/tmp
make qualification-cluster-roles
```

Then run the [custody matrix](custody.md#run-the-matrix) in the same
environment. Only the cases with AOS_CUSTODY_LOSS set use the new
scoped roles. The two-slot control retains the earlier administrator
model. Use [the acceptance conditions](role-acceptance.md) when
interpreting result.json, events.jsonl and active-watch.log. These
tests provision their own data directories. Never use production keys.

## Two workloads in one disposable store

| Certificate | Granted operations |
|---|---|
| root | Bootstrap, configure permissions, inject canaries and verify results |
| alpha and beta | Read their own version-1 prefix and change only their own proposal |
| controller | Read alpha version 1 and write its takeover decision |
| prior-writer | Write only the old inventory until the publisher role is withdrawn |
| next-writer | Write only the new inventory |
| next-reader | Read only the new inventory |
| peer-0 through peer-2 | Peer mutual TLS. The client listener rejects peer-0 in the admission probe. |
| api-0 through api-2 | Server authentication for the client API. No client grant. |

Only the controller in this test submits a successful decision. Its
transaction checks the owner, proposed epoch and absent takeover key.
Key permissions alone cannot require a specific comparison, prevent a
privileged writer from overwriting its decision, or authenticate the
contents of a proposal. The broker is trusted to follow the protocol.

## Revoking a reader

The old watch first has to deliver a known authorized value. Removing
the reader role blocks fresh reads, but the **existing watch still
received a synthetic update**. Never continue publishing sensitive
data to a namespace on the assumption that removing a role terminates
existing streams.

In the rotation test the administrator removes the old writer role,
confirms the old certificate can no longer update the old key, then
removes the consumer role. A separate publisher writes to a new
prefix. Only the new reader and administrators should see it. A final
synthetic canary from root demonstrates the old watch's residual reach.
No real payload is published to the retired key. The test does not
establish recall of previously issued data, immediate cancellation of
a remote connection or a bound on in-flight operations.

The test kills all three etcd processes and starts them from the
original data directories. It repeats the access probes at every
endpoint, checks the unaffected tenant, and attempts replay of the
durable decision. This is a process restart on a surviving disk.

## QEMU recovery with a dedicated certificate

The [custody worker](../../xtask/src/qualification/quorum/supervisor/linux/takeover.rs)
uses a separate disposable store for each workload. Initially the
harness configures the cluster and admits the workload. It enables
roles before launching the first custodian. The controller can change
the one owner, the spare when present, the instance audit and fence
prefixes and its cooldown. The recovery identity has no grant yet.

After publication the harness moves the controller to read-only
monitoring. It verifies a stale owner write fails before granting
the replacement. The recovery certificate can read the inventory,
supervisor audit and target fence. It can change only the owner,
applicable spare and three instance audit keys for takeover, recovery
and release. It cannot rewrite the inventory or disk fence, administer
roles or access a different workload's audit. A process receives a
directory with one client key, its certificate and the server trust
anchor. Revoke the replacement role after verified release and check
fresh reads and writes are denied.

All callers share one trusted Linux UID. A malicious process with that
UID could reach other key files. The role checks establish server
behavior for the presented identities. The QEMU owner and spare keys
are global within their dedicated store. Do not colocate multiple
tenants there or extrapolate the two-workload prefix experiment to
that deployment. No authority here is a transferable seL4 capability.

## Voter transport separation

The [transport implementation](../../xtask/src/qualification/quorum/transport.rs)
replaces the common member private key. It uses OpenSSL and the
[etcd 3.5 TLS options](https://etcd.io/docs/v3.5/op-guide/security/).
The two public bundles pin independent, disposable, non-CA leaves.
The file member.crt still has the name used by delegated clients.
It contains three API certificates. No member private key is copied
to the supervisor worker. The peer bundle peers.pem contains three
other leaves, with both client and server usage for Raft. The API
server leaves have only server usage. The configured client trust
set is separate from both bundles.

|Listener|Linux addresses|Check at startup|
|---|---|---|
|API|127.0.0.1, 127.0.0.2, 127.0.0.3|Compare the presented leaf with that voter's pin. Require the next voter's IP to fail with an address mismatch. Peer-0 must fail a write at API 0 with an issuer rejection.|
|Peer|127.0.0.1 and separate ephemeral ports|Compare each leaf and read the HTTP status from /members with a peer credential. Present the controller credential, require no HTTP response and match the server's issuer rejection to that connection's source address and port.|

All six observed public keys must differ. Only the three API addresses
are admitted in delegated endpoint validation on Linux. The peer IP
remains localhost because etcd also checks the source address. Peer
credentials still confer membership trust across the peer set. This
probe checks exact leaves at observation time. It does not impose a
per-port certificate constraint inside Raft. On other platforms the
original localhost binding remains. Listener probes and the offline
rotation test are Linux-only.

In the roles experiment the harness waits for all three processes to
exit, retains the previous material in the private temporary directory,
generates six replacements and restarts the same data directories.
No new key may match any retired key. Each replacement peer must reject
its own retired credential. The same workload permissions and ownership
decision must remain in force. In the independent restart experiment
the same on-disk pins remain in force. Public key fingerprints and
denials appear in events.jsonl. Do not archive private keys.

All credentials and the controller still share one host account.
A compromised host can replace them all. There is no independent CA,
production enrollment, rolling rotation, physical fence or partitioned
key custody. The lab does not revoke an established TLS session by
replacing a file. All members are stopped first. Read the
[acceptance conditions](role-acceptance.md) and the
[transport results](results.md#voter-transport-regression) together.

## Membership across PC99 and ARM virt restarts

The [membership trial](../../xtask/src/qualification/quorum/membership.rs)
uses the supervisor as a local machine manager. It keeps one temporary
certificate per node across emulator restarts. The fingerprint covers
the PEM file. For each new process the supervisor combines that identity
with an epoch and a fresh 128-bit nonce. The Linux guardian owns cleanup.
The two processors have different instruction sets and pinned boot paths.
No RAM, kernel capability or device state moves between them.

|Actor|Allowed in this experiment|Boundary|
|---|---|---|
|pc99 or armvirt client|Write its proposal and read its state only|Own state mutation and peer proposal writes or reads of peer state must fail|
|Controller|Read and write nodes/ and read owner for the transaction failure branch|Checks the registered process before retirement and binds QMP commands to the admitted incarnation|
|Bootstrap root and host supervisor|Provision users, certificates and voters, access all files and emulator monitors|Fully trusted, including the mapping from credentials to process handles|
|Emulated systems|Boot and perform their platform checks|Do not receive credential files or issue enrollment traffic|

A candidate requires an absent state or the exact retired predecessor,
a matching proposal and an unused incarnation. A single transaction
installs the new state, records the consumed token and removes the
proposal. Retirement requires local process exit and a compare against
the incumbent. A paused process, lost link or missing response cannot
authorize retirement. The test retains the last tombstone through
shutdown of the temporary store.

A pause decision compares the current incarnation, proposal and absence
of an issued record in one transaction. Only a positive reply for the
target's registered incarnation permits QMP stop. Check paused status
before continuing, running status afterward and the linearizable member
read. An issued record prevents replay even if the supervisor fails
between issuance and execution. A timeout can leave the audit key
present. Replace the proposal before checking the key so a delayed
transaction cannot newly match. Never redispatch from that key.

The supervisor serializes requests. It can impersonate either client.
A copied credential alone cannot overwrite active state but can disrupt
its proposal slot. Neither a nonce nor a disk hash proves machine
identity. This does not address cloned keys on hostile hosts, durable
identity across loss of the supervisor, trusted boot or independent
remote fencing. QMP running status establishes emulator state only.

## Confined per-board gateways

[The gateway trial](../../xtask/src/qualification/quorum/membership/gateway.rs)
adds a Linux process per active board to the emulator membership lab.
The supervisor owns boot, stable identities, membership and retirement.
The supervisor keeps the QMP and ARM operator sockets and removes
their listeners. Each child must see only the guardian socket on
standard input and its duplicate. At readiness the supervisor checks
every child descriptor against the live control socket identities.
QEMU and the supervisor remain trusted.

|Principal|Authority and lifetime|
|---|---|
|pc99, armvirt|Membership proposals only as in the original lab, retained by the trusted supervisor|
|pc-1, pc-2, arm-1, arm-2|Generation-specific mTLS identity, write own gateway request, read own permit, no direct decision writes|
|Controller|Compare active state, request and unused issue record. Atomically publish permit, consume request and record issue. Claim each pause or guest lifecycle once before execution|
|Bootstrap root|Issue credentials, grant and revoke each generation. Holds copies for denial probes|
|Supervisor|One ARM CC connection using the image's development operator handshake. Trusted with that operator authority|

The worker verifies inherited sockets before starting etcdctl. Its
[Landlock policy](../../xtask/src/qualification/quorum/supervisor/linux/storage/isolate.rs)
permits reads of its own credential directory, runtime libraries and
task directory, execution of etcdctl, and access to /dev/null. It
denies opening six keys under the bootstrap directory. Signal and
namespace probes use the existing worker filter. The API permission
is scoped by TCP port. It cannot restrict destination IP on its own.
See the [Linux Landlock documentation](https://docs.kernel.org/userspace-api/landlock.html).
The [additional socket filter](../../xtask/src/qualification/quorum/membership/gateway/network.rs)
limits new socket calls to IPv4 TCP streams and blocks several descriptor
and process inspection paths. Anonymous socket pairs remain available
for child startup. This is a targeted filter, with no general egress,
resource quota or hostile-host guarantee.

A private socket pair carries a bounded bootstrap record followed by
single-byte commands. P submits the fixed incarnation. S or X asks
the gateway to check the permit and acknowledge it with A. The
supervisor compares active membership, permit and issued operation
and creates nodes/consumed/TOKEN only if absent. Only after that
transaction succeeds does it stop the board, check paused status and
send T. For S the gateway replies S. The supervisor resumes the board,
checks running status and sends C. A question mark asks for gateway
progress. The supervisor checks QMP and the ARM CC guest list
independently. Q exits the gateway before supervisor shutdown of QEMU.
X injects death on T before sending a receipt. The supervisor must
see EOF, SIGKILL and a still-paused emulator. The local log corroborates the
fault location. It cannot authorize a retry. Terminate the original
board, reap it, revoke the role and retire the exact active token
before admitting a fresh board. A committed permit may remain unused.
Never attach a new gateway to an old monitor on an ambiguous outcome.

## Managed Buildroot admission

The [guest placement test](../../xtask/src/qualification/quorum/membership/gateway/guest.rs)
uses a fixed inventory with one PC99 IPC node and one ARM virt
Buildroot slot. The supervisor and local build are trusted. The image
digests prevent drift between boots in one trial. They do not attest
to a remote host. The manager maps the [whole provisioned slot](../../services/vm-manager/vm_manager.c)
before guest startup. The admission charge is the 512 MiB mapping
even if Linux reports less usable memory. There is no CPU or physical
device reservation here.

Two etcdctl clients independently compare node incarnation, model
and slot vacancy. The winner reserves one slot. Before issue an
exact reservation can be cancelled. To issue, compare membership,
the ARM model, reservation and authenticated gateway request and
require no cancellation, prior issue or permit. Record issue and
consume the request atomically. The local gateway accepts one exact
create permit per boot. After A, the supervisor compares the current
board, model, reservation, issue, permit and absence of cancellation.
For recovery it checks the exact parent attachment, release and digest.
The same transaction claims nodes/consumed/ID once. The supervisor
checks replay denial before calling CC with its own parameters.
It sends H after the guest challenge (and suspension on the normal
path). F kills the gateway at H. B echoes H and waits for C after
verified teardown before returning D. The permit
covers the fixed test lifecycle only. Workload IDs are 32 hexadecimal
characters. Never use a shell PID or CC handle alone for identity.

The first worker dies after a successful guest challenge before
returning a creation response. The supervisor records its own evidence in job-USER.jsonl.
The remaining board can still run. Deny overlapping claims and
cancellation, fence the original QEMU process, revoke the worker
and retire membership before releasing capacity. The second boot
receives a deliberately stale permit before a fresh admission. It
must still have an empty registry. A successful second launch
requires guest suspend and resume through CC, console integrity
checks and acknowledged destroy. This is a different workload and
a cold start. See the [reproduction procedure](runbook.md#place-a-managed-arm-guest).

### Managed guest I/O

The separate aarch64-buildroot-512-http-disk-v1 permit binds the boot
token and job to the I/O profile. QEMU has a private, writable 64 MiB
file and restricted user networking with a single forwarded HTTP peer
on a Unix socket. The controller unlinks the socket after connecting.
It serves one request, checks EOF and validates every disk byte after
reaping QEMU. It commits the digest and slot release together. An
unexpected byte leaves the slot held until the disposable quorum is
removed. The controller and local UID remain trusted. A diagnostic
console can act as guest root. The HTTP path tests continuity through
suspension on one board, without external routing or client retries.

### Managed cold replacement

The controller copies a retired guest's disk using the same pinned
regular-file snapshot routine as the boot images. It verifies the
destination before starting QEMU. The local controller is trusted
to select the parent. No gateway receives a host file path or a
storage credential. A restore permit includes both the prior job
and a new execution ID. Its transaction checks the prior release
token and disk hash, records one attachment and issues the new
permit atomically. Failure after issue requires reconciliation.
There is no automatic replay. Keeping the retired source private
and unwritable by gateways depends on controller custody and process
exit. The trusted host UID could still change either file.

The Buildroot shell independently reads sector 16384 and checks
for absence of the prior temporary file before writing. The gateway
compares the reported sector digest to a locally constructed record.
The replacement writes two subsequent sectors and uses a new TCP
connection. This is cold recovery of application data only. A
machine failure would also lose this lab's private storage and voters.

### Managed supervisor loss

The [observer](../../xtask/src/qualification/quorum/membership/gateway/guest/loss.rs)
runs inside the disposable guardian. Only the nested supervisor runs
the first placement. The observer waits for its death, drains adopted
children using waitpid and requires the exact seven recorded children
before touching the voter data. Its scratch marker describes a trusted
test injection. No PID read from that marker is a signal target.

```text
outer guardian  ->  observer  ->  supervisor  ->  PC99 and ARM virt
  cleanup          subreaper       SIGKILL       two confined gateways
                                                  three etcd voters
                       |
                       +-- reap all seven, reopen original voter data
                       +-- verify election and revoke both gateway roles
                       +-- retire both generations and quarantine the slot
                       +-- restore trial only
                           verify disk -> publish digest and release slot
                           new PC99 and ARM -> fresh job on a copy
```

The supervisor dies either after consuming the grant before CC create
or after the first HTTP prefix, synchronized sector and guest challenge.
The observer checks the original cluster ID and each endpoint's member
ID plus a higher term. It rejects an overlapping reservation and a
second consumption. Retirement requires the original board tokens,
model, job, permit, slot and claim. It removes that permit and records
quarantine atomically. Repeating retirement must fail.

The optional cold restart validates every byte against the single
expected sector and zeros elsewhere. Publishing the digest compares
the entire quarantined state and releases capacity once. The existing
fresh admission and attachment protocol then pins the source digest.
Only a private copy becomes writable. The replacement has a new
workload ID and sees the old sector with no old RAM file. Its own
connection crosses its own suspend and resume. The first connection
is lost. There is no RAM, timer, TCP or vCPU continuity between boots.
See the [test procedure](runbook.md#kill-the-managed-supervisor).

### Authority after a managed supervisor crash

The [recovery observer](../../xtask/src/qualification/quorum/membership/gateway/guest/loss/authority.rs)
waits for the local process fence before issuing fresh credentials.
It retains the old data directories and member addresses. It moves
the old trust bundles, credentials and keys aside, then builds new
bundles from the named leaves. The old and new sets must have 30
distinct public keys in total. A new key for a user with the same
etcd name carries that user's persisted roles until the observer
revokes them. Only the observer holds these new credentials initially.

Before reconciliation the observer checks each live API and peer
identity, probes retired peers and presents every retired client
certificate at each API endpoint using the new server trust. A failed
connection alone is insufficient. Require a new issuer rejection in
the expected listener log with the probe's exact source address and
port. The observer then removes the retired files from scratch and
revokes both first-generation gateway roles. Removing files does
not imply secure erasure.

|Temporary mTLS principal|Exact write permission|Authority withheld|
|---|---|---|
|job-retire|PC99 and ARM state, ARM permit, this job's quarantine|Slot, disk and release|
|job-publish|ARM slot, this job's quarantine, disk and release|Board states and permit|

Both principals can read the twelve comparison and transaction keys
including the fallback owner. Neither can edit the consume record.
The observer grants one role at a time, runs the guarded transaction,
attempts replay after success and revokes the role before continuing.
A fresh client must lose read and write access. The normal controller
still runs admission and consistency checks. The observer also holds
root and can override these roles. This experiment limits credentials
used on the wire and does not isolate a malicious observer.

### Confined recovery clients

The [temporary client launcher](../../xtask/src/qualification/quorum/membership/gateway/recovery.rs)
uses a separate process for each read, denial probe and transaction.
The observer prepares one private directory per role, verifies the
three regular single-link files against the intended client certificate,
key and voter trust bundle, and retains that copy through revocation.
The credential name inside this directory is controller for compatibility
with the existing client helper. The certificate subject selects the
temporary etcd principal.

Only standard streams may survive exec. The observer supplies the
transaction file on stdin and captures stdout and stderr separately.
Before executing etcdctl, the child installs the gateway filesystem,
network and process filters. It checks denied opens for all sixteen
original key paths, including the observer's copy of its own key.
It cannot open its private copy for writing, open a new Unix or UDP
socket or reach the alternate voter port. The permitted TCP port
is still reachable at other IPv4 addresses. Only the configured
endpoint is requested. Runtime libraries and tool selection remain
trusted. The child's stderr marker records the checks and cannot by
itself authorize an admission.

After retirement the observer confirms quarantine. After publication
and role revocation it executes a separate controller transaction
checking both retired generations, the original issue and consumption,
the expected disk digest and release, and absence of a quarantine,
attachment, cancellation, permit or slot owner. A failed comparison
prevents replacement boot. The new admission also rechecks the disk
and release before dispatch. Failure here can leave an already
published release in the store. Do not treat it as a rollback.

### Boot custody during disk recovery

The outer guardian clears AOS_OBSERVER_BOOT and AOS_GUEST_CUT. Only
the observer supplies these to the nested supervisor. It stages the
private files under its scratch directory before launch. The child
checks the directory and reports image identities. The observer retains
its own paths and digests through SIGKILL. The crash report cannot
select a different boot set.

    trusted PC pin + ARM profile -> observer -> private boot files
                                      |             |
                                      v             v
                                supervisor -> original gateways
                                      |
                                  SIGKILL
                                      v
    observer -> reap -> renew and reopen -> quarantine -> check boot files
                                                            |
                                 check guest volume -> publish -> fresh boots

The observer compares the reported pins and rehashes the PC disk,
FAT disk and firmware before promotion. Boot file failure requires a
successful held-slot comparison. The restore path checks again after
replacement and retirement. This last check detects a change after the
fact. It cannot undo a published transition or protect against a hostile
Linux administrator.

### Release of an already consumed activation

For [consumed custody](custody.md#consumed-slot-after-custodian-loss)
the initial writer may create the activation record. Its monitor role
can read it. The replacement receives read access to activation, source
fence, inventory and promotion audit, plus write access to the takeover,
activation-fenced and supervisor-fenced audits, owner and any reserved
third slot. No cooldown or cold-boot grant is required. Tests attempt
forbidden mutations with both certificates and check fresh requests
after revocation. A process with write access can still violate the
protocol on those keys. The implementation trusts the release agent,
the credential administrator and local file and process custody.

### Independent observation of a stopped process tree

In the consumed-slot lab, the controller, monitor and recovery roles
can read the instance witness key. The observer alone among these
application roles may write that key. Its short-lived grant permits
reads of the owner, spare slot, activation, source fence, promotion
and cleanup audits and original inventory. It cannot change owner or
delete activation. The test removes the grant immediately after the
publication attempt. The root test principal administers credentials
and remains trusted. Only fresh requests are used to verify revocation.

### Temporary cold recovery principal

| Principal | Read | Write | Lifetime |
| --- | --- | --- | --- |
| cold | owner, slots/3, witness, committed source fence, original activation, supervisor-fenced, activation-fenced, takeover, cold-start and cold-stop | owner, cold-start and cold-stop | After verified terminal release until the cold attempt returns |

The two audit keys are per workload. The other paths are scoped to the
observed workload except the singleton owner and spare slot. The store
administrator grants the role after revoking the replacement worker and
checks fresh owner writes are denied after revocation. Keys reside on
the trusted lab host. [Ordering and residual authority](custody.md#cold-service-after-a-witnessed-release)
matter even when all ACL probes pass.
