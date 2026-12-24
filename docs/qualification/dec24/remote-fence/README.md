# Writer takeover across disposable management VMs

Historical four-VM trial. The [current five-VM test](../arbiter/README.md) separates proposals from ownership and injects voter loss.

[Acceptance](../../acceptance.md#remote-management-fencing-495) ·
[Issue 495](https://github.com/jordanhubbard/agentos/issues/495) ·
[Runner](../../../../xtask/src/qualification/quorum/remote.rs) ·
[Writer](../../../../tools/management/owner.c)

## What ran

Four x86-64 Linux management VMs ran on one trusted QEMU 10.2.1 KVM
host with a 1 GiB allocation per VM and host CPU model. Only two had
access to the same private 4 MiB virtio disk, at different times.
The initial coordinator placed the first writer. Removing the management
link caused an SSH banner timeout. After killing the coordinator and
revoking its role, a fresh coordinator failed to transfer ownership.
The first writer still returned a higher synced sector number over
its second NIC. A second QEMU disk writer could not acquire the lock
and the runner could not bind the same loopback port.

Even after killing the first writer VM, takeover failed. The runner
started its replacement paused and repeated both exclusion checks.
It inspected the writable volume through QMP and the exact TCP
forward through the QEMU user network monitor. Two credentials could
each write only their own evidence key. Each duplicate submission
failed. With one proof outstanding the successor's transaction failed
in both orders. With both present the transfer succeeded once.

The replacement booted only after commit. The in-VM worker consumed
a one-use start in etcd before opening the block device. Stale,
duplicate and misaddressed replacement requests failed. On disk it
checked the device serial, size, entire prefix and unused tail before
appending. The runner compared the final sector history with both
TCP acknowledgements and required one transition and a zero suffix.

|First proof|Total wall time|Source sectors|Replacement sectors|Result and selected evidence|
|---|---:|---:|---:|---|
|Storage|50.089 s|88|3|[Result](storage.json), [events](storage.jsonl), [monitor and transfer](storage.txt)|
|Network|67.817 s|88|3|[Result](network.json), [events](network.jsonl), [monitor and transfer](network.txt)|

Times include setup and failure injection. Neither measures migration
downtime. Each TCP probe used a new connection. Event times are
microseconds relative to each run. The first [512 MiB trial](pilot.json)
failed [during initramfs unpack](pilot.txt). Both successful runs used
1 GiB and rootfstype=ramfs. Cleanup reported zero remaining children.
The only subsequent Rust change before the regression suite reordered
module declarations for rustfmt.

## Trust boundary

    trusted Linux runner, private CA, admin SSH, QMP, witness roles
       |                     |                      |
    controller VM       writer VM               three etcd voters
    successor VM        replacement VM          on host loopback
       |                     |                      |
       +------ role-specific mTLS over SSH ---------+

The runner orchestrates all operations, including revocation. The
clients use one voter endpoint via per-command reverse forwards with
pinned SSH keys. Only the fence-lab ramdisk enables reverse forwarding.
The two controller identities can write owner directly. The protocol
trusts their transaction code, the runner, management root, the quorum,
the host kernel, storage locks and QEMU. A malicious administrator can
bypass this policy. A lost response after consuming a start can strand
an epoch. There is no timeout-based reuse. Retire the private run and
start fresh. Never reuse its keys or attach a real volume.

This demonstrates cold replacement of a test service after virtual
power loss. A single trusted host still controls both fences. Independent
storage and network authorities across hosts, surviving loss of that
host, seL4 workload handoff and hardware isolation remain unqualified.

## Reproduce

Use Linux x86-64 with KVM, QEMU and qemu-io 10.2.1, etcd and static
etcdctl 3.5.16 on PATH, OpenSSH, Rust, a static C toolchain, cpio and
[management image dependencies](../../dec21/management/README.md).
Use the [qualification lock](../../dec23/guest-disk/qualification.lock)
in a fresh checkout with cached dependencies. Keep scratch private.

```sh
set -eu
repo=$PWD
cp docs/qualification/dec23/guest-disk/qualification.lock Cargo.lock
work=$(mktemp -d /var/tmp/aos-fence.XXXXXXXX)
(
  cd "$work"
  apt-get download linux-image-7.0.0-48-generic=7.0.0-48.48 dropbear-bin=2025.89-1 libtomcrypt1=1.18.2+dfsg-7build2 libtommath1=1.3.0-1build1
  sha256sum --strict -c "$repo/docs/qualification/dec21/management/deps.sha256"
  for file in ./*.deb; do dpkg-deb -x "$file" dep; done
)
export TMPDIR=/var/tmp MGMT_DEPS="$work/dep" CARGO_NET_OFFLINE=true
cargo test --locked --offline -p xtask
make test-host policy-check
for first in storage network; do
  AOS_FENCE_FIRST="$first" timeout -k 10 480 make qualification-remote-fence
done
```

Check result.json and events.jsonl in each printed directory. Keep
raw command, console and credential material private.

## Installer and runtime regression

Reproduce with the separate [management procedure](../../dec21/management/README.md)
and `make qualification-management`. The first run [refused](admin495.json)
a different compressed installer before boot. With the pinned writer
one [ARM UEFI boot](mgmt495.json) stopped emitting output before
readback and timed out after 431 s. The cause is unresolved. The
[next attempt](retry495.json) passed readback but sampled
[1,915 then 3,701](short.jsonl) before reaching the required 4,096.

The management test now waits 500 ms between the two status probes
and checks the sequence in each response. This retains the progress
threshold without relying solely on SSH handshake time. It makes no
rate guarantee. The [four-role regression](fixed495.json) passed in
125.43 s, including [wrong host and operator keys and revocation](roles.json).
The [ARM worker](node.jsonl) advanced from 2,033 to 8,618, stopped at
10,416 and stayed there. Sequence 6 replay returned no counters.
These are disposable QEMU tests. The two storage readbacks do not
establish persistence on physical devices.

## Regression scope

From 1e8d7670724426c07e5e7928dfd6269cf39d3c72 plus the
[listed source changes](gate-input.sha256), `timeout -k 30 3600 make gate`
returned zero with [25 ARM, 10 generic x86 and 10 RISC-V passes](gate.txt).
The separate management integration test changed during that run.
With the final test source, `cargo test --locked --offline -p xtask`
passed (394 passed and one ignored in the main unit binary), followed
by `make test-host policy-check`. The board gate does not exercise
the separate management or fencing scenarios.
