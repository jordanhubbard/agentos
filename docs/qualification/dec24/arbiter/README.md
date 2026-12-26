# Ownership after controller and voter loss

[Criteria](../../acceptance.md#remote-ownership-arbiter-495) ·
[Issue 495](https://github.com/jordanhubbard/agentos/issues/495) ·
[Lab](../../../../xtask/src/qualification/quorum/remote.rs) ·
[Admission and arbitration](../../../../tools/management/owner.c)

The [previous experiment](../remote-fence/README.md) gave both
controllers direct write access to owner. This lab moves that right to a
fifth disposable management VM. All five are Linux x86-64 under KVM,
one vCPU each, 1 GiB each. The three etcd voters, storage and network
witnesses, SSH clients, CA material and QEMU monitors stay on one trusted
Linux host. The VMs need not all run simultaneously.

|Principal|Sole writable application key|Meaning|
|---|---|---|
|Controller|intent/1|Request initial placement|
|Successor|intent/2|Request cold takeover|
|Arbiter|owner|Commit a fixed workload epoch|
|Storage|storage|Paused replacement holds the private disk|
|Network|network|Paused replacement holds the TCP listener|
|Alpha|start/1|Consume the source start|
|Beta|start/2|Consume the replacement start|

Each principal can read the table. Quorum root retains administration.
The [etcd transaction](https://etcd.io/docs/v3.5/learning/api/#transaction)
compares the requested workload, epoch and port, and requires the new
start key to be absent. For initial placement it requires no owner.
Takeover additionally needs the old owner, consumed source start and
both matching custody proofs. The replacement independently checks
ownership and both proofs when consuming its own start. These conditions
live in trusted code. A stolen key can overwrite its own key without
performing compares. There is no claim of malicious administrator tolerance.

## Failure sequence

1. Reject direct owner and cross-role writes, missing intent and incorrect
   port. Read epoch one through each of the three voter tunnels separately.
2. Partition the source management link. Kill and revoke the controller.
   Propose epoch two, reject duplicates and refuse takeover while the
   old writer advances over its other interface.
3. Kill the source VM. Still refuse release. Reserve the same volume
   and port in a paused replacement. Check disk exclusion and failed
   rebinding. Reject partial custody and duplicate proofs.
4. Kill and revoke the successor. Its previously committed intent is
   durable. Revocation stops new proposals and does not cancel that intent.
   Kill the elected voter and check a higher term, a surviving leader
   and a linearizable read of the old owner.
5. The host starts one bounded SSH command in the arbiter VM. Observe
   a rejected compare before publishing the last witness. The same
   command retries only explicit comparison failures. Transport or
   result uncertainty stops it. Check the commit, reject replay and
   read epoch two through both surviving voters separately.
6. Unpause beta, reject stale and duplicate starts, observe synced
   progress and verify the entire disk, including the zero suffix.

The host still launches the arbiter command and supplies both proofs.
This is cold replacement of a sector writer. It cannot recover an
ambiguous consumed start, fence a physical host or keep a connection
alive across failure. Never reuse the lab disk, keys or epochs.

## Forwarding scope and failed runs

[Development results](development.jsonl) include two single-endpoint
runs before voter loss was added. Trial B rejected the second address.
Trial C passed once but failed to wait after a subsequent leader loss.
Trial D isolated the failure to a refused connection on 127.0.0.2.
A multi-endpoint request can succeed using just one live tunnel.

[Dropbear 2025.89](https://github.com/mkj/dropbear/blob/DROPBEAR_2025.89/src/svr-tcpfwd.c#L200-L219)
normally binds reverse forwards to localhost even if an address is
requested. Only the private fence-lab image enables explicit bind
addresses via -a. This expands what a trusted root operator can bind.
Use isolated QEMU user networks only. The runner requests three loopback
addresses matching the TLS certificates. It checks the actual arbiter
listeners in both epochs, including rejection of wildcard and duplicate
binds. The check observes these diagnostic sessions and does not confine
a malicious root. Installer and runtime images retain -k.

Use the [original prerequisites and two Make invocations](../remote-fence/README.md#reproduce)
on this revision with fresh private scratch. Run
`cargo test --locked --offline -p xtask quorum::remote` for host checks.

## Results on the final fence code

Both runs used the [same sources](sources.sha256) on the same host.
The removed voter happened to be index one in each election. Both
advanced from term two to term three. Leader IDs are unsigned 64-bit
integers in the [storage-first events](storage.jsonl) and
[network-first events](network.jsonl). Only selected events are published.
The [host checks](host.txt) include a listener test with wrong addresses,
an extra wildcard IPv4 listener and an extra wildcard IPv6 listener.

|First proof|Entire trial|Synced source sectors|Synced replacement sectors|Epoch and listener extracts|
|---|---:|---:|---:|---|
|[Storage](storage.json)|63.382 s|91|3|[Both epochs](storage-listeners.txt)|
|[Network](network.json)|61.779 s|90|3|[Both epochs](network-listeners.txt)|

Both trials ended with zero remaining children and removed private
scratch. Times include provisioning, partition injection, administrative
SSH and cleanup. They do not measure live migration downtime.

The [management regression](management.json) used the [four-role
management procedure](../../dec21/management/README.md). Both installer
readbacks and both runtime roles passed in 128.27 seconds overall.
All rejected the wrong server and client keys and revoked access.
The ARM installer completed without QMP intervention. This regression
does not test the absence of reverse forwarding on an installed machine.

A [second run](reverse.json) added an explicit attempt to request a
dynamic reverse listener after successful administrative login. All
four roles rejected forwarding with SSH exit 255 and a specific
forwarding failure diagnostic. The complete run passed in 125.08 s.
A root shell can still run its own relays. This check covers only the
SSH forwarding option.
