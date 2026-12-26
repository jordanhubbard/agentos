# Closing notification streams across a change of authority

The [role trials](roles.md) showed that an existing etcd watch could
receive a retired-key canary after its reader grant was removed. The
[notification broker](../../xtask/src/qualification/quorum/notifications.rs)
keeps clients off the store listener. This experiment covers a single
workload, one serialized broker, two generations and one subscriber at a
time. It has no effect on the ordinary boot descriptor.

## Reproduce

Use the [Linux qualification toolchain](runbook.md), etcd and etcdctl
3.5.16, OpenSSL headers and CLI, and separate private checkouts for any
concurrent runs. The four custody commands also require the
[Buildroot setup](supervisor.md#repeat-the-experiment). The test starts
only disposable services on loopback. A typical run uses

```sh
export TMPDIR=/var/tmp
cargo test -p xtask
make test-host
make qualification-cluster-roles
make qualification-cluster-notifications AOS_NOTIFY_FIRST=publish
make qualification-cluster-notifications AOS_NOTIFY_FIRST=rotate
make qualification-custody-notifications AOS_SUPERVISOR_SLOTS=2 AOS_NOTIFY_MODE=live
make qualification-custody-notifications AOS_SUPERVISOR_SLOTS=3 AOS_NOTIFY_MODE=live
make qualification-custody-notifications AOS_SUPERVISOR_SLOTS=2 AOS_NOTIFY_MODE=loss
make qualification-custody-notifications AOS_SUPERVISOR_SLOTS=3 AOS_NOTIFY_MODE=loss
```

Keep the printed evidence directory private. It contains broker logs,
process diagnostics and raw command paths. A custody run has a separate
notifications directory. Check both the placement receipt and its
notifications field. The harness waits for the observer result after
quorum release. A failed observer verdict fails qualification even if
the placement transaction succeeded. A notice never grants authority
to run a workload.

## Trust and data flow

```text
Custody controller → two-slot nonblocking channel → observation thread
                                                      ↓ writer mTLS
Admin mTLS → one broker process ← reader mTLS → one subscribed socket
                  ↓ controller mTLS
       dedicated three-member etcd → notify/head and notify/audit/*
```

The [test clients](../../xtask/src/qualification/quorum/notifications/scenario.rs)
use the Linux openssl crate. The lab pins the server certificate, verifies
the loopback address and checks each client certificate against the exact
DER allowlist after TLS authentication. The peer, broker-store and
downstream credentials have distinct trust sets. The broker receives its
server key, the client public certificates and credentials with access
only to the notification prefix in a separate store. A raw reader
connection to that store must fail with server-side issuer evidence.
The harness holds the administrative and client keys and must remain
trusted. All processes share one host UID. Malicious access to the file
system or an extra privileged broker invalidates these assumptions.

The [etcd transaction API](https://etcd.io/docs/v3.5/learning/api/)
compares the current head and absence of the next audit key before
writing both in one revision. Authorization uses the
[etcd role model](https://etcd.io/docs/v3.5/op-guide/authentication/rbac/).
The broker owns decision policy. Its credential can bypass that policy.
The payload is absent from the journal. The writer identity and SHA-256
digest allow equality tests and dictionary guesses, so restrict audit
access even when data is omitted. No audit pruning is implemented.

## Contract

Each TLS request starts with a two-byte big-endian length and at most
512 bytes of JSON. Reject unknown fields. Each connection carries one
request. A subscription keeps its socket open for server events. Transport
operations share a two-second request deadline. A delivery gets 250 ms.
Quorum calls use a separate five-second etcdctl deadline. A stalled client
can still delay admin requests until a deadline. There is no fleet-wide
fairness or availability guarantee.

| Request | Authority and effect |
|---|---|
| subscribe | Current reader supplies generation and last sequence processed. Receive a fresh session identifier and the exact missing interval through the durable head. A future cursor is denied. A new subscription replaces the previous one. |
| publish | Current writer supplies the exact next generation and sequence pair plus 1–192 printable non-space ASCII bytes. Commit before attempting the push. |
| ack | Current reader returns the outstanding head and session identifier on a separate connection. A stale identifier releases no credit. |
| rotate | The admin changes generation 1 to 2, records the old high-water mark, closes the old socket and only then replies. Retried rotation is denied. |

There is one outstanding delivery credit. On overflow the broker
disconnects the subscriber and keeps the committed sequence. Reconnect
reports a gap. Missing payloads cannot be replayed. Applications must
resynchronize from an independently authorized snapshot. A client can
lie about its own cursor. No exactly-once processing claim follows.

A rotation reply establishes the old generation's final sequence. A
previously queued event can still be read after the reply. No subsequent
publication is sent on that stream. A subscription and a publisher from
generation 1 must fail even after restart. This assumes a single live
broker. There is no automatic takeover or independent process fencing.
A lost commit reply requires a quorum read before retry. The lab kills
a broker after committing and before delivering, and separately pauses
two members during a subscription read. The latter failure exits the
broker and closes its streams. Resume only after quorum returns.

## Custody experiment

The outer controller exposes the workload instance and two lifecycle
values, admitted and released. A separate observer handles TLS, rotation,
delivery checks and its own quorum. The controller posts a
rotation signal after removing the earlier controller's write authority
and a release signal after verifying both capacity keys are absent and
revoking the replacement. The observer cut is asynchronous. Its time
does not establish an atomic boundary across the two stores.

The live case requires old-stream closure and a new subscription before
the final release signal. In loss mode the observer kills its broker
after the first delivery, witnesses the closed stream before the change
of authority and records two undelivered transitions. Placement must
still verify guest disk contents, admission, replay denial, final audit
and release. These checks concern host-side lifecycle reporting. They
do not export seL4 IPC or guest trace buffers to subscribers.

## Build and evidence notes

The Linux-only direct dependency uses the same openssl crate already
resolved by the HTTP stack on this machine. The test resolved 0.10.81
with OpenSSL 3.5.5. Both report Apache-2.0 in their local package
metadata. The workspace ignores Cargo.lock. Record the resolved versions
again on rebuild and retest TLS close behavior on any library upgrade.
See [acceptance conditions](notification-acceptance.md).

The first pilot gZDZGD failed on the final count query. etcdctl 3.5.16
rejected count-only with JSON output. The corrected test checks the
returned array and count and verifies every value and revision. VrPppu
and CYSCbr passed before the lifecycle integration. The final series
uses the [source changes](dec20/notification-source.sha256) over
813b9fc82a. Inspect private pilot logs under _build/evidence/notifications-1220.

## Replacing a broker on one Linux host

Run `make qualification-notification-failover` with the same Linux tools.
The [scenario](../../xtask/src/qualification/quorum/notifications/scenario/failover.rs)
runs two processes against three loopback members. They share the pinned
TLS server identity. Their separate store identities can read the owner
key. Only the trusted parent has authority to advance it. Each broker
transaction compares the epoch, head and absence of its audit key.
The standby waits for a linearizable read of epoch 2 before binding.

The harness stops epoch 1 inside rotation after committing 2-0 and before
replying. It checks that promotion fails while the process lives, pauses
two members until the standby records a failed read, restores them,
kills and reaps the old broker and checks EOF on both client connections.
It revokes the first store writer and tests a denied write, grants the
replacement role and advances the epoch with a compare-and-swap against
the confirmed rotation, recording the transition in the same transaction.
Replaying that transaction must fail. A separate delayed commit uses the
current store credentials and correct head with epoch 1 to isolate the
epoch check. The subscriber reconnects after an offline event and must
see the exact missing range. No event payload can be reconstructed from
the digest.

The parent is the fence. The store cannot establish process death.
The parent, host UID and brokers remain trusted. The writer role allows
direct prefix writes outside this protocol. A paused process, failed read
or unacknowledged rotation alone cannot authorize takeover. If the parent
fails halfway, keep service offline until process death, grants, epoch,
head and audit have been reconciled. This test provides no remote node
fence, automated parent recovery or guest storage authority.
