# Excluding concurrent persistent workers on one Linux host

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Base and versions](versions.txt) ·
[Operator recovery](../../../../tools/cm5-pool/README.md#preserve-worker-policy-across-restarts)

A directory lock cannot detect two copies of worker policy. A restored
snapshot in another directory can let a second supervisor act as the
same worker while the original is suspended. The coordinators have
separate rosters and cannot see each other's admissions.

## Reproduction and correction

Use the [Linux pool prerequisites](../../../../tools/cm5-pool/README.md)
including software Vulkan, SPIR-V Tools and OpenSSL. In a disposable
checkout at the commit in versions.txt, apply the decompressed
[test patch](probe.patch.gz) with git apply and run the first Make
command. Repeat on this branch without applying the patch. Give every
test a fresh private lab. Adjust affinity to available CPUs.

```sh
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none test-cm5-revoke CM5_LAB="$(mktemp -d)"
```

The [test](../../../../tools/cm5-pool/test_revocation.h) launches the
ordinary pool executable over loopback mutual TLS. It provisions two
directories with the same signed lists on independent inodes. After the
first coordinator admits worker 0, the harness stops the supervisor
and confirms the stop with waitpid. A second worker presents the same
credentials to an independent coordinator using the other directory.

* Before the change, [both](before-crl-sync-state-claim-first.log)
  [coordinators](before-crl-sync-state-claim-root.log) admitted slot 0
  on distinct ports. The [copy](before-crl-sync-state-claim-copy.log)
  restored revision 17. The [negative test](before-test-cm5-revoke.gz)
  failed. This demonstrates overlapping admission, without asserting
  simultaneous tile execution.
* With the [worker claim](../../../../tools/cm5-pool/network.c),
  the [copy](crl-sync-state-claim-copy.log) exited 2 before restoring
  state or joining. The harness killed the stopped supervisor and first
  coordinator, reaped both, then restarted from the original directory.
  The [replacement](crl-sync-state-claim-0.log) applied nine policies.
  The [second coordinator](crl-sync-state-claim-root.log) admitted six
  workers and verified all nine maps. All [89 revocation cases](test-cm5-revoke.gz)
  passed.

The abstract socket binds the certificate fingerprint independently of
slot, coordinator, policy directory or job. It is held for supervisor
lifetime and marked close-on-exec. Directory locks still protect the
files. The claim covers cooperating persistent workers in one Linux
network namespace. It cannot stop a different namespace, another host,
a reissued certificate or an older or volatile worker. It does not
determine which snapshot is fresh, cancel device work or provide a
cluster lease. See the [trust boundary](../../../TCB.md).

## Regressions

The [quorum run](qualification-cm5-quorum.gz) denied the minority,
selected one coordinator, verified nine maps and restored nine maps.
This tests the existing coordinator protocol with persistent workers
on a single host. The [host suite](host.gz) includes policy checks and
the two default cm5_six tests. The remaining 16 were ignored by that
command. The disk scenario below runs separately.

```sh
timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"
for target in test-cm5-jobs test-cm5-members test-cm5-expiry
do
    timeout -k 10 350 taskset -c 26-31 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)" || exit 1
done
taskset -c 26-31 make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
cargo test --locked --offline -p xtask --test cm5_six
```

Use the [disk test prerequisites](../../dec26/cm5-arm-disk/) for
six emulated seL4 Arm boards running Linux workers and one separate
Linux coordinator on QEMU. Each worker has a private disposable ext4
image. No physical disks are used.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export CM5_LAB="$(mktemp -d)"
timeout -k 20 1100 taskset -c 0-15 make -j6 qualification-cm5-six-disk
make GUEST_OS=none qualification-cm5-six-disk-replay CM5_LAB="$(mktemp -d)" \
    CM5_DISK_PROOF="$PWD/docs/qualification/dec28/cm5-worker-claim/six-disk"
```

[Job ownership](test-cm5-jobs.gz), [membership](test-cm5-members.gz)
and [expiry](test-cm5-expiry.gz) passed. The [live disk run](live.gz)
and [archived replay](replay.gz) passed. Across [21 boots](six-disk/result.json)
the initial and recovery rounds each verified six maps of 32,771 points
with final sum 4,031,247. All six workers retained delivered revision
18 and rejected revision 17 in the intermediate round. No maps completed
in that round. This regression exercises orderly guest restart across
separate kernels. Duplicate admission and supervisor crash tests ran
on host Linux. Physical CM5, VideoCore, DMA containment and power loss
remain unqualified.
