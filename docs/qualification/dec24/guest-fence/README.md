# Guest I/O through the ownership change

[Criteria](../../acceptance.md#buildroot-guest-resource-fencing-495) ·
[Issue 495](https://github.com/jordanhubbard/agentos/issues/495) ·
[Runner](../../../../xtask/src/qualification/quorum/remote/resources/guest.rs) ·
[Adapters](../../../../tools/management/guest_io.h)

## Topology and decision

Extend the [live-source lab](../resource-fence/README.md) with two
separate QEMU AArch64 boards, each one Cortex-A57 vCPU under TCG with
2 GiB, seL4 and one 512 MiB managed Buildroot guest. The Linux workers
remain x86-64 KVM VMs. Their four isolated Ethernet links to storage
and publication still use distinct pinned TLS identities. The diagnostic
shell runs inside a private guest. It receives no service credentials.

```mermaid
flowchart LR
    A[Alpha Buildroot] --> AV[Alpha agentOS VMM and driver PDs]
    B[Beta Buildroot] --> BV[Beta agentOS VMM and driver PDs]
    AV -->|Board block and net| AW[Alpha worker]
    BV -->|Board block and net| BW[Beta worker]
    AW -->|TLS| S[Storage]
    BW -->|TLS| S
    AW -->|TLS| N[Publication]
    BW -->|TLS| N
    S --> D[One private disk]
    S --> Q[Grant and withdrawal proofs]
    N --> Q
```

Use [QEMU's NBD client](https://github.com/qemu/qemu/blob/v10.2.1/nbd/client.c)
at the emulated board boundary. The guest sees agentOS-emulated
virtio-blk and virtio-net. No physical disk, new device PD, shared
directory or LAN connection is required. The worker owns two named
virtio serial ports. The first offers a single [oldstyle NBD export](https://github.com/NetworkBlockDevice/nbd/blob/master/doc/proto.md#oldstyle-negotiation)
over a private Unix socket. The second answers GET /proof from the
isolated user network at 10.0.2.100 through a private stream. Each
successful body comes from the publication VM. A stale request receives
HTTP 403. The separate public sequence listener still uses new TCP
connections. This lab does not preserve established connections.

## Protocol and failure limits

The guest test creates a new 68 MiB sparse zero volume. The first
4 MiB remain the worker journal. The remaining 64 MiB hold the guest
volume. Only the storage VM sees this whole device. The bridges forward
aligned requests through the appropriate worker's existing pinned TLS
lane. Requests are big-endian operation and sector numbers, followed
by 512 bytes for a write. Reads (3) and writes (4) check sector bounds
before adding the guest offset. Fetch (5) requires sector zero on the
network server. The server returns its active epoch and, for reads and
fetches, exactly one 512-byte payload. Refusal is UINT32_MAX with no
payload. No guest supplies the epoch. The same serialized event loop
enforces both worker and guest revocation.

An NBD request is limited to 1 MiB. Each sector requires a new TLS
connection. Writes sync before their acknowledgments. An operation
interrupted by withdrawal may have a committed prefix. There is no
transaction across sectors. Flush checks active authority and all
prior writes are already synchronous. This narrow adapter assumes a
trusted board emulator. It cannot reconnect or serve multiple clients.
Saturation, slow clients, storage failure, snapshots and recovery of
the serving VM are outside the qualified case.

Alpha downloads a per-instance body and writes it at sector 16392.
Beta boots with a new kernel instance, reads the old body, downloads
the next body and writes at sector 16400. Alpha drops its page cache,
then attempts to read and overwrite Beta's sector. Both failures must
match distinct server denials. Beta drops its cache and reads the
record again. A byte-for-byte offline comparison covers both records
and the zero suffix and gaps. The synthetic writer remains active
for the full trial, with a separate journal scan and stale counters.

## Reproduce

Use the [resource lab prerequisites](../resource-fence/README.md#reproduce)
and qemu-system-aarch64 10.2.1. Use the pinned loader.elf and agentos.img
from [managed ARM media](../../dec23/enrollment/README.md). Set
AOS_MANAGED_DIR to their absolute parent directory. Only the two
regular files are copied. Their lengths and digests must match
[the managed image pins](../../../../xtask/src/qualification/provision/installed.rs).
No image is written to physical media.

```sh
set -eu
export AOS_MANAGED_DIR MGMT_DEPS
cargo test --locked --offline -p xtask
make test-host policy-check
for first in storage network
do
  export AOS_FENCE_FIRST=$first
  timeout -k 10 720 make qualification-guest-fence
  timeout -k 10 720 make qualification-guest-fence-loss
done
```

The first target stops the supervisor during promotion, checks replay
and later kills the arbiter and surviving voters before booting Beta.
The second target places the ARM boards and console clients under
the outer test process. The service launcher waits for Alpha to finish
its first readback, partitions the worker, obtains both proofs and
dies by SIGKILL. The outer process retains Alpha's console and checks
the exact adopted process set plus Alpha's original QEMU PID before
releasing the pending arbiter request. That process cannot be inferred
to have lost authority from PID disappearance alone. The server
denials and volume comparison check actual effects.

## Results

The four final trials used the same [runner inputs](inputs.sha256).
Check with `sha256sum -c docs/qualification/dec24/guest-fence/inputs.sha256`
at this revision. Times include startup, fault injection and verification.

|Launcher|First withdrawal|Result|Elapsed ms|Filtered events|
|---|---|---|---:|---|
|Paused|Storage|[Pass](storage.json)|143964|[Events](storage.jsonl)|
|Paused|Network|[Pass](network.json)|151721|[Events](network.jsonl)|
|Killed|Storage|[Pass](kill-storage.json)|145347|[Events](kill-storage.jsonl)|
|Killed|Network|[Pass](kill-network.json)|143353|[Events](kill-network.jsonl)|

Each prefix includes the two console transcripts (1 and 2) and board
excerpts (alpha and beta). Events are in append order with local clocks.
In each case Alpha's two reads and one write failed at the block
device and one HTTP request received 403. Beta read back the updated
data after the denials. Both VMMs reported queue teardown. The serial
binding TODO remains visible in the board logs. The guest uses the
managed console. Replay and negative tests run with
`cargo test --locked --offline -p xtask --test guest_fence`.

[Regression results](regressions.jsonl) include the first failed
console match (the echoed command matched the terminator, corrected
before guestB), a deliberately modified loader rejected by digest,
two earlier paused trials and both orders of the original worker
crash and synthetic launcher death scenarios on the final runner.
Reproduce the latter with `make qualification-remote-fence` and
`make qualification-resource-loss` for each withdrawal order.

This establishes cold takeover of one raw volume and publication
endpoint for buildroot-proof-aarch64. One Linux host still controls
all the emulators, credentials, fault injection and observation.
Host failure, arbitrary clients, autonomous restart, established TCP
connections, live VM state transfer and physical fencing remain outside
this result. No kernel proof extends to the adapters or harness.

[Host checks](host.txt) include 398 passing main-suite tests with one
ignored, the two archive tests and the host regression output.

[Board verdicts](gate.txt) from `make gate` cover 25 AArch64, 10 x86
and 10 RISC-V checks on 88938137ae with the listed runner inputs.
The archive-only integration tests ran separately. Local evidence
paths are omitted. [Live transfer with both services](https://github.com/jordanhubbard/agentos/issues/497)
remains a separate qualification.
