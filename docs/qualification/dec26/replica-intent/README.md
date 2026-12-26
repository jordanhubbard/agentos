# Interrupted mirrored writes on a running Linux host

[Issue 545](https://github.com/jordanhubbard/agentos/issues/545) ·
[Acceptance](criteria.txt) · [Inputs](sources.sha256) · [Tools](versions.txt)

On 096360c2 a remote sector changed before the local write failed.
A second connection could read the old local data, flush and change
another remote sector despite receiving a write error. Fresh clients
and both kinds of restart succeeded. The [control](control.log)
exited 1 after the local and remote error cases, before the kill test.
The first [setup failure](path-limit.log) exceeded the Unix socket path
limit. The Make target uses a short private directory in /var/tmp.

Under the export gate, the [provider](../../../../tests/platform/epoch_provider.c)
creates replica.pending exclusively after authorization and before
sending a mirrored write. It removes it only after a remote success,
local write and data sync, and a resource identity check. All provider
modes reject access while the marker exists. The
[controller](../../../../xtask/src/qualification/handoff/checkpoint/volume/epoch.rs)
also refuses an owner change under that gate, even for a dangling link.

The gate assumes a trusted host and cooperating clients of one private
directory. It cannot fence another root or direct backend access.
Directory changes are not synced for power loss. A missing marker cannot
prove a client received its reply. Stop both writers, preserve both
histories and restore a verified generation to a fresh root. Never clear
the marker to resume service. There is no automatic reconciliation.

## Reproduce

Install nbdkit with the file plugin and delay filter, libnbd and OpenSSL
development files. NBD_FILE_PLUGIN and NBD_DELAY_FILTER can specify
absolute paths for an unpacked installation. Run from the repository root.

```sh
sha256sum -c docs/qualification/dec26/replica-intent/sources.sha256
make GUEST_OS=none test-epoch-replica test-epoch-identity test-efi-fence
cargo test --locked --offline -p xtask owner_compare_exchange_survives_local_reopen
cargo test --locked --offline -p xtask
make test-host
```

[Real Unix NBD tests](final.log) passed with a read-only local file,
a read-only remote service and provider SIGKILL during a pending request.
The first two check retained clients, fresh opens and backend bytes.
All three check mirrored and local-only restart denial. The kill case
first checks pre-grant denial followed by a successful authorized write,
flush and read on both copies. The same log covers 12 identity cases and
the EFI fence. [Owner test](controller.log), [xtask](unit.log.gz) and
[host tests](host.log.gz) exited 0. Ignored tests remain unqualified.

## Live regression

Follow the [live lab setup](../../dec24/live-fence/README.md)
with Microkit 2.3.1 agentOS e60776ac-cr2 four-board SDK, MGMT_DEPS
pointing at the prepared management dependencies and etcd 3.5.16 in PATH.
Use one private checkout on a host allowing CPUs 0 through 15.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
```

One [storage-first run](result.json) passed in 253.771 s including
setup and cleanup. The [nested Arm transfer](guest.json) also passed.
Both reported zero remaining children and scratch removal. Separate
storage and network VMs [refused duplicate grants](duplicates.jsonl).
The [selected transfer events](transfer.jsonl) record dispatch at
3.827 s and the application reply at 4.864123 s from cut-loop entry,
including retries. These measure different endpoints from a vCPU pause.
The workload digest matched and 13,198 guest clock samples recorded
zero backward steps with a largest gap of 821,333,792 ns. This single
QEMU TCG trial provides no repeated timing or physical cluster guarantee.
