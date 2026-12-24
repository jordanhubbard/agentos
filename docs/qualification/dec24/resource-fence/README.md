# Withdrawal with a live, partitioned writer

[Criteria](../../acceptance.md#live-source-resource-fencing-495) ·
[Issue 495](https://github.com/jordanhubbard/agentos/issues/495) ·
[Harness](../../../../xtask/src/qualification/quorum/remote/resources.rs) ·
[Trust model](../../../TCB.md#live-source-resource-fencing-lab)

## Topology and state

Seven disposable Linux VMs run under x86-64 QEMU KVM with one vCPU
and 1 GiB per VM. Controllers run sequentially. Three dedicated etcd
processes run on the same host. The [original crash trial](../arbiter/README.md)
uses a paused receiver, a disk lock and a port reservation. This
additional protocol keeps both workers running through takeover.

```mermaid
flowchart LR
    Controller -->|intent 1| Q[Three etcd voters]
    Successor -->|intent 2| Q
    Arbiter <-->|ownership| Q
    Alpha <-->|start 1| Q
    Beta <-->|start 2| Q
    Alpha -->|mTLS| S[Storage VM]
    Beta -->|mTLS| S
    Alpha -->|mTLS| N[Network VM]
    Beta -->|mTLS| N
    S <-->|grant and proof| Q
    N <-->|grant and proof| Q
    S --> Disk
    N --> Reader
```

Each worker has a private point-to-point Ethernet link to each server.
The four [QEMU stream backends](https://www.qemu.org/docs/master/system/invocation.html)
use Unix sockets inside a temporary private directory. No worker has
a disk or host-forwarded publication port. Each VM has its own isolated
management NIC with a loopback SSH forward. The network VM also has a
user-mode NIC forwarding one loopback TCP port to its listener.

[The service](../../../../tools/management/custody.c) uses TLS 1.3
with [mutual verification](https://docs.openssl.org/3.5/man3/SSL_CTX_set_verify/)
and the exact certificate provisioned for each link. Each run issues
distinct data identities separate from the quorum certificates. The
server derives the epoch from the authenticated link. The two big-endian
32-bit request words are operation (1 for query or 2 for update) and
sequence. A four-byte reply gives the next sequence or UINT32_MAX on
refusal. An authenticated wrong-epoch update cannot select another disk
or service. Failed handshakes and explicit refusals are counted separately.

The only writable volume is a new, zeroed, serial-checked 8,192-sector
virtio disk. Storage accepts only the next sector, writes a deterministic
512-byte record and syncs before acknowledgment. The worker then
publishes that sequence to the network server. A publication may skip
a sequence after a fence. New TCP connections read one line each.
There is no guarantee of continuity for established connections or
recall of bytes already sent.

## Decision and failure model

A disk lock and port reservation establish exclusion when the previous
VM has exited. A management partition can leave that VM running. For
this case move enforcement to the owners of the two resources. Each
server serializes its control loop with data requests. It clears its
active epoch and flushes the disk or clears the published record before
writing its own withdrawal proof. Loss of a response leaves the resource
unavailable. No timeout authorizes a grant.

The arbiter compares both proofs and the new intent before changing
ownership. Beta must consume its start once. Each server independently
compares that start, both proofs and ownership to issue its one-use
grant. A retry requires an explicit failed comparison. A lost transaction
outcome stops the caller. An interrupted switch may leave zero writers.
This two-epoch experiment has no protocol for restarting a custodian,
replaying a restored quorum snapshot or assigning epoch three.

The scenario starts four SSH commands and waits for the arbiter to arm
and the other three to report refusals. It then stops itself. After
checking Linux process state, a [helper](../../../../tools/management/observe.c)
sends one byte over a private socket to release the pending arbiter
command. It reads epoch-two receipts while checking the parent remains
stopped and resumes the parent through a pidfd. A second observation
uses no trigger after the arbiter and all voters have exited.

The launcher, SSH tunnels, QEMU and host scheduler remain trusted and
alive. Killing the launcher invokes test cleanup. Neither observation
proves survival of launcher death. The workers run a synthetic sector
writer in Linux. These measurements give no guest migration downtime,
seL4 isolation assurance or evidence of physical fencing.

## Reproduce

Start with the [crash trial prerequisites](../remote-fence/README.md#reproduce)
through the export of MGMT_DEPS. Use Linux pidfds and procfs. The lab
also uses Ubuntu libssl-dev 3.5.5-1ubuntu3.8 and libzstd1
1.5.7+dfsg-3ubuntu0.1. The static link attempt lacked libjitterentropy.a.
The disposable resource images use dynamic OpenSSL 3 (Apache-2.0)
and zstd (BSD-3-Clause option). Record library updates and repeat both
orders before changing this profile.

```sh
set -eu
cargo test --locked --offline -p xtask
make test-host policy-check
for first in storage network; do
  export AOS_FENCE_FIRST=$first
  timeout -k 10 500 make qualification-remote-fence
  timeout -k 10 500 make qualification-resource-fence
done
```

Keep the printed evidence directories private. Check result.json for a
passing verdict and zero remaining children. On failure retain events,
SSH diagnostics, observer output and serial logs. Discard the disposable
cluster and retry from new media and credentials. Never reuse its grants.

## Receipts on madmax, December 24

[Input hashes](inputs.sha256) cover the changed build and harness sources
over 6fe2421918. The [host checks](host.log) passed including repository
policy. The Rust unit run reported 396 passed and one ignored. Some
integration tests are also ignored by default. This lab changes no seL4
image and makes no new OS gate claim.

[Development and regression runs](regressions.jsonl) distinguish the
first live-source trials (resA495), the trials with staging removal and
a stopped supervisor only after takeover (resB495), and the five-VM
crash regression with the final sources (resregC495). Both orders
passed in each pair. During the second pilot the independent reader
observed 65–71 with storage first and 74–80 with network first.

The final runs below stopped the supervisor twice. Sequence numbers
start at zero. Record counts come from scanning all 8,192 sectors
after QEMU exit. The first count must match the sealed storage cursor.
Elapsed time includes setup and teardown. The event logs retain the
protocol observations and omit host commands. SSH forwarding to the
intentionally killed voter can report connection failures. The two
surviving voters must both report the new owner before their shutdown.

|First withdrawal|Scenario seconds|Source and replacement records|Promotion receipts|After quorum loss|Evidence|
|---|---:|---:|---:|---:|---|
|Storage|88.779|60 and 23|60–66|74–80|[Result](storage.json) · [Events](storage.jsonl) · [Process output](storage.log)|
|Network|87.742|72 and 22|72–78|85–91|[Result](network.json) · [Events](network.jsonl) · [Process output](network.log)|

Between the overlap and continued samples each server rejected eight
more old-worker requests in the storage-first case and seven more in
the reverse order. Both workers were running. Each volume contained
one contiguous transition and a clean suffix. Neither trial left child
processes or scratch. These two samples are functional checks only.
