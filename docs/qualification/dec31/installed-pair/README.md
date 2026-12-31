# Two installed diagnostic targets under independent SSH management

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [Parent](base) ·
[Scenario](../../../../xtask/tests/management/installed_pair.rs) ·
[Restart checks](../../../../xtask/tests/management/reboot.rs)

## Reproduction

On an isolated Linux host use the [compact diagnostic kit](../compact-media/),
[GNU EFI archive and Arm inputs](../arm-installed/) and
[management dependencies](../../dec21/management/). Set MGMT_DEPS,
MGMT_ARM, GNU_EFI_SOURCE and MGMT_WRITER as there. Use only the pinned
compact PC99 writer. The test reads inputs, creates its own private
regular files under /var/tmp and takes no device argument. Allow space
for the 8 GB PC disk, Arm images and build intermediates. KVM and isolated
loopback SSH are required. Use fresh output paths. The paired Make target
bounds the VM test at 900 seconds. If killed externally, inspect for
abandoned private VM files and credentials before reusing the lab.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
MGMT_RESULT="$out/pair" make GUEST_OS=none qualification-installed-pair
make GUEST_OS=none qualification-installed-pair-replay
MGMT_RESULT="$out/installed" make GUEST_OS=none qualification-arm-installed
MGMT_RESULT="$out/management" make GUEST_OS=none qualification-management
make GUEST_OS=none qualification-management-reboot-replay
cargo test --locked --offline -p xtask --test management
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## What crosses the boundary

The harness first rejects a foreign Pi tag on a separate disk. It uses
the Arm virt writer with AAVMF and the compact PC writer with OVMF in
sequence, each with a fresh management VM. The PC writer sees only
the enrolled PC disk. Both writer images are removed before runtime.
Open file handles bind disk identities across stages. Full hashes are
checked after installation and again after both runtime tests. The
private directory and host are trusted. The checks cannot exclude
transient substitution by another process with the same privileges.

PC99 boots under q35 TCG with an EPYC-Milan-v2 model, snapshot IDE disk
and diagnostic tap at 0x3f8. The second target boots under Arm virt
TCG with Cortex-A57, external U-Boot and a read-only virtio disk.
Each has its own Linux KVM management VM, SSH keys and private links.
The PC boot must have completed its survivor calls before Arm starts.
At the Arm ready marker the test checks that both processes are live.
Each manager must refuse the other runtime key. Binding the peer's
actual SSH host key to the local port must also fail in both directions.

The harness stops only the owned PC target process. It checks the stopped
state using procfs, samples the PC management boot and console, runs
the existing Arm worker lifecycle and cold restart, checks the PC again
and resumes it. PC99 then completes its independent restart test.
The PC manager remains available for both snapshot probes. This does
not measure continuous availability or PC workload progress while stopped.

These are diagnostic targets on one host. PC99 parks after its survivor
exercise. The harness controls the Arm workers directly. Neither target
joins a distributed scheduler here. There is no migration, physical
fencing, DMA test, HP firmware or Pi firmware boot in this scenario.

## Observations

The [paired test](first.gz) passed in 139.42 s. Both disks retained their
original identities and [full digests](result.json). The [role summaries](roles.json)
keep the root-shell check in place of identity text and omit local ports.
Both runtime roles denied the peer key and substituted host independently.

The [overlap log](overlap.jsonl) records host elapsed microseconds starting
just before Arm runtime setup. Both targets were observed at 7.191249 s.
The two stopped observations at 7.621474 and 27.136011 s bracket the Arm
work and its restart. Both PC snapshots had the same 10,253 bytes as
before the stop. A separate [procfs sample](pc-observation) observed that
PC PID stopped after the initial [worker sequence](node.jsonl). The
[second sequence](arm-runtime-restart/node.jsonl) ran on the fresh Arm
boot. Both reached epoch 3 with the two workers retired. After the final
injected control timeout the helper [refused reuse](arm-runtime-restart/control-loss.json).

The [Arm](arm-runtime-restart/events.jsonl) and [PC](runtime-restart/events.jsonl)
restart tests observed their markers 1.504276 and 5.349847 seconds after
the respective kill requests, including administrative probes. Each
restart retained its SSH session, shell and management boot ID. These are
single observations. No downtime target or continuous liveness follows.

[Offline replay](replay.gz) checks the two four-frame archives, overlap
ordering, initial target PIDs, manager identities and PC prefix lengths.
It rejects swapped sessions, missing and altered rows, a one-bit frame
change and reuse of the first frame as the last. Timestamps and process
state remain trusted live observations. Replaying the files cannot prove
that a process was stopped. Keep the original archive pins separately.

[Versions](versions) and [launch source hashes](live.sha256) identify
the experiment. While the VMs ran, the offline reader and its Make rule
were added and the previous restart replay loop was extracted for reuse.
The live path was unchanged. The launch revision of installed_pair.rs ends
before fn records, the Make file ends before the paired replay rule, and
reboot.rs was the parent revision. The [prior replay](prior.gz), [nine
management tests](component.gz), [independent Arm install](installed.gz)
and [host suite](host.gz) passed. The host suite reported 682 focused
tests passed and 171 ignored. No production OS files changed or new OS
gate was run.
The [independent four-role suite](management.gz) passed both tests in 155.04 s.
