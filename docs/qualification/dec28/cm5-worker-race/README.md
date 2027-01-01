# Two independent Linux kernels contend for one worker start

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Base and inputs](versions.txt) ·
[Worker enrollment](../../../../tools/cm5-pool/README.md#one-worker-start-per-certificate-and-issuer-epoch)

The previous [quorum run](../cm5-worker-permit/) checked replay after
process exit. Within one network namespace the local abstract socket
can exclude a duplicate before either client reaches the store. This
test gives the contenders separate kernels and separate copies of the
same enrollment, then makes both clients reach the network before the
host forwards either TLS handshake.

## Run

Use an x86-64 Linux host with KVM access, QEMU with user networking,
a trusted readable x86-64 kernel with built-in virtio PCI and network
drivers, devtmpfs, procfs, IPv4 and 8250 console support, GNU cpio,
ldd, static glibc development files and the [quorum prerequisites](../cm5-worker-permit/).
The harness packages libraries using the Debian x86-64 layout.
Set CM5_RACE_KERNEL to the kernel path matching versions.txt.
The kernel came from the existing [management media dependencies](../../dec24/remote-fence/).
To extract it without installation on a matching Ubuntu amd64 host
with the pinned package available, run from the repository root.

```sh
dep=$(mktemp -d)
(cd "$dep" && apt-get download linux-image-7.0.0-48-generic=7.0.0-48.48 &&
    dpkg-deb -x linux-image-7.0.0-48-generic_7.0.0-48.48_amd64.deb .)
export CM5_RACE_KERNEL="$dep/boot/vmlinuz-7.0.0-48-generic"
echo "f913bd9c704ac8a5fc7f06603d8edc5f93714e9ebadade2a846c4cb0beb410a3  $CM5_RACE_KERNEL" | sha256sum -c -
```

Adjust the CPU masks and software Vulkan ICD path for the host.

```sh
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 350 taskset -c 0-17 make GUEST_OS=none qualification-cm5-worker-race CM5_LAB="$(mktemp -d)"
```

Use a fresh private lab for every invocation. The target creates a
disposable issuer, client keys and an initramfs containing the worker
and etcd client credentials. The private image tree lives inside the
temporary key directory. The Make exit trap removes it on normal exit.
Protect temporary storage against inspection and check for leftovers
after abrupt host failure. Keep only the transcripts, hashes and logs.

## Observations

The [test](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)
boots two QEMU q35 machines, each with four host-model KVM vCPUs,
512 MiB RAM and the same Linux initramfs. [PID 1](../../../../tools/cm5-pool/race_init.c)
starts the real CPU worker for slot zero. Each machine uses restricted
user networking with two TCP forwards. The guest loopback relay preserves
the original etcd server certificate address. The host waits for a TLS
handshake record from each VM and verifies an empty start key before
forwarding to one of three authenticated voters. This establishes
overlapping attempts. The store decides the order of transactions.

The [client](../../../../tools/cm5-pool/permit.h) identifies a consumed
start only if a clean, complete failed transaction returned the expected
current grant. In that case the unused-key comparison failed. All other
failure responses still deny startup. The harness independently checks
that the start key has version one, that the losing VM transmitted no
coordinator data and that only the winning VM joined the six-worker job.
The other five workers and coordinator run as local Linux processes.

| Trial | Winning VM | Losing VM | Verified steps | Slot zero tiles | Retries |
|---|---|---|---:|---:|---:|
| [First](first/observations.jsonl) | [B](first/b.log.gz) | [A](first/a.log.gz) | 6 | 6 | 0 |
| [Second](second/observations.jsonl) | [A](second/a.log.gz) | [B](second/b.log.gz) | 6 | 6 | 0 |
| [Third](third/observations.jsonl) | [A](third/a.log.gz) | [B](third/b.log.gz) | 6 | 6 | 0 |

The [first](first/coordinator.log.gz), [second](second/coordinator.log.gz)
and [third](third/coordinator.log.gz) coordinators each verified six
32,771-point stencil steps of 24 tiles each, with final sum 4,031,247.
The guest supplied one tile on every step. Both executable hashes were
identical across runs. The pilot and verdict transcripts are earlier
development runs excluded from the table.

## Regression scope

The [quorum regression](qualification-cm5-quorum.gz) distinguished
[replay](worker-replay.log) from a [future epoch](worker-future.log),
[minority](worker-minority.log) and [stopped client](worker-stopped.log).
It still completed nine new and nine restored maps. All [89 revocation cases](test-cm5-revoke.gz)
and [seven expiry cases](test-cm5-expiry.gz) passed. The [host and Rust
checks](host.gz) include formatting and policy. The default xtask suite
passed 685 tests with 76 ignored. The named integration targets below
and the race above ran separately.

```sh
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 26-31 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 26-31 cargo test --locked --offline -p xtask
for target in qualification-cm5-quorum test-cm5-revoke
do
    timeout -k 10 350 taskset -c 18-25 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)" || exit 1
done
timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none test-cm5-expiry CM5_LAB="$(mktemp -d)"
```

All participants share one physical host. These are ordinary Linux VMs
under QEMU/KVM. The result covers cooperative one-use admission with
trusted clients and issuer. It does not establish seL4 isolation, native
CM5 or VideoCore support, fairness, physical fencing, automatic takeover
or protection from a compromised supervisor. Preserve the independent
fence before regrant described in the [trust model](../../../TCB.md).
