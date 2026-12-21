# Workload authority in the local quorum lab

The [role experiment](../../xtask/src/qualification/quorum/roles.rs) uses
etcd and etcdctl 3.5.16 on Linux. It relies on the [etcd 3.5 role and
certificate model](https://etcd.io/docs/v3.5/op-guide/authentication/rbac/)
and [separate client and peer TLS settings](https://etcd.io/docs/v3.5/op-guide/security/).
Each run generates disposable one-day certificates with OpenSSL. The test
trusts explicit client certificates, authenticates their common names and
uses passwordless accounts. The three members share a separate lab peer
identity. The native client API is on loopback and the gRPC gateway is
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
| member | Peer traffic, rejected by the client listener |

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
