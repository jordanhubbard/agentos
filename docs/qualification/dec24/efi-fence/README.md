# Installed EFI disk fencing on one Linux host

[Issue 498](https://github.com/jordanhubbard/agentos/issues/498) ·
[Criteria](../../acceptance.md#installed-efi-disk-fencing-498) ·
[Cold transfer](../efi-transfer/README.md)

The existing cold handoff checks shutdown, pathname retirement and
content equality. Removing write permissions leaves existing writable
descriptors usable. The new test gives each supervised QEMU an NBD
connection for its writable session. An independent client keeps an old
connection across the entire transfer. The initial provisioning boot
still uses the builder's private file and must exit before export.

```mermaid
flowchart LR
    A[VMX board A] -->|NBD| S[Source provider]
    C[Retained client] -->|Old connection| S
    S -->|Lock and grant check| D[Source disk]
    D -->|Only after withdrawal| T[Pinned TLS copy]
    T --> R[Verified destination disk]
    B[VMX board B] -->|NBD| P[Receiver provider]
    P -->|Separate lock and grant| R
```

## Boundary and ordering

1. The [controller](../../../../xtask/src/qualification/efi_fence.rs)
   moves the private image into a new 0700 directory. A second private
   directory holds a short socket path. Only the two approved byte
   lengths are allowed. The normal Arm provider still expects 64 MiB.
2. The [provider](../../../../tests/platform/epoch_provider.c) checks
   the local UID, regular file, link count, declared capacity and grant.
   Its stable lock covers each grant check and entire operation,
   including fdatasync on writes. The grant identifier is visible to
   the operator. Directory permissions and a trusted local account are
   essential. The controller checks the logged peer PID against each
   QEMU instance and requires durable writes.
3. After the authenticated upgrade, guest poweroff, S5 and process exit,
   the [probe](../../../../tests/platform/epoch_probe.c) reads a sector,
   writes back the same bytes and flushes. The controller takes the
   same lock, removes the owner record and syncs the directory before
   releasing the lock. An earlier write must have completed before
   withdrawal. A later operation cannot find an owner.
4. Before moving the backing path, require EPERM for a poison write,
   flush and read on the admitted connection. Refuse a fresh connection.
   Keep the source provider and probe alive during the negative copy
   tests, clean copy, destination boot and package verification.
5. Withdraw destination access on shutdown. Repeat the stale checks
   using the same source connection. Verify the retired disk digest.
   The first reconnect test runs with the backing path present. After
   transfer the original pathname is also absent.

Both providers, nbdkit, libnbd, the Linux host, local account, filesystem,
launcher and QEMU are trusted. An administrator with raw file access can
bypass this boundary. The test covers a supervised cold transfer. It
does not establish physical fencing, consensus after a partition,
post-crash owner recovery, guest RAM continuity or AMD virtualization.

## Run

Use the [installed guest setup](../../runbook.md#intel-installed-distribution-tests)
and [storage dependencies](../../volume.md) with qemu-io. Set both
firmware variables before installation. Use private, separate checkouts
for concurrent runs. Keep the raw disk, SSH material and complete logs
private. Allow 60 GiB free per build.

```sh
export TMPDIR=/var/tmp
export X86_FIRMWARE_IMAGE=/absolute/path/to/pinned/OVMF.fd
export X86_FIRMWARE_SHA256=101afad5f520753224b60b9555df60add435cf50c7a82b781d7d7d8c60db7eb5
make test-efi-fence
timeout -k 20 4200 make qualification-rocky-efi-fence
timeout -k 20 4200 make qualification-nixos-efi-fence
```

The component test uses sparse images. It rejects a length one sector
short for each profile and verifies writes to the final sector above
4 GiB, two withdrawals, two rounds of denial and unchanged poison
locations. The first development invocation filtered out every test.
The corrected Make target requires exactly one passing test.
[Arm storage regression](arm.json) used the generation-two fixture
from trial other in [volume.jsonl](../../dec20/volume.jsonl).
A scratch copy initially lacked Git metadata and then the volume pin.
After restoring both, the pinned Arm regression passed.

If a run fails, inspect the guardian result and last completed event.
Keep the source and receiver offline. A failed withdrawal can leave
work.raw in the private evidence directory. Preserve it for diagnostics
and start a fresh isolated fixture. Never recreate the owner grant or
attempt to boot both copies. Initial installation trials omitted the
firmware environment and failed before the first VMX boot. The new
preflight rejects missing firmware before running the installer.

## December 24 measurements

Each receiver ran the guest's installed kernel and EFI loader from
the copy. These nested Intel VMX runs use one Linux host. Transfer
time includes the successful TLS copy, sync, digest verification and
publication. It excludes shutdown, rejected transfers and boot.

|Guest and events|Durable requests, source / receiver|Verified copy|Both withdrawals and both rounds of denial|Cleanup|
|---|---:|---:|---|---|
|[Rocky 9.9](rocky.jsonl)|2,089 / 1,685|10.195 s|[Passed](rocky.txt)|[No children](rocky-result.json)|
|[NixOS 26.05](nixos.jsonl)|1,367 / 1,125|10.333 s|[Passed](nixos.txt)|[No children](nixos-result.json)|

The excerpts include SSH package, persistence and S5 markers. The
probe PID in both provider denials was 2171963 on Rocky and 1836856
on NixOS. Both received a fresh guest boot ID with unchanged machine
and root identities. The public event selection omits those identity
values, raw console text, operator commands and socket names.

Compare [Rocky inputs](rocky.inputs) and [NixOS inputs](nixos.inputs).
NixOS ran before the early firmware check was added. The later Rocky
run exercised it. The transfer, session, probe and provider logic was
the same. Both used the firmware pin above. The Make test selector and
unrelated trace replay rule also changed during the trials. The initial
clean copies needed the workspace Cargo.lock to resolve the cached
dependencies offline.

Run `cargo test --locked -p xtask --test efi_fence` to check the
[ordered public records](../../../../xtask/tests/efi_fence.rs).
The test removes every event in turn, swaps transfer and refusal,
and alters write counts, receiver PID and denial sequence. The real
VMs and provider are required for a fresh claim.
