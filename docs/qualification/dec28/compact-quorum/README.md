# Compact kit membership on one Linux host

[Issue 715](https://github.com/jordanhubbard/agentos/issues/715) requires
both archives to match the reviewed kit before desktop expansion, independent
ARM virt pins, rejection of mixed inputs and the existing membership tests.

Use a source checkout with the [installed suite tools](../../runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery).
This run used Linux x86_64, Rust 1.98.0, QEMU 10.2.1, mtools 4.0.49 and
etcd/etcdctl 3.5.16. Supply private kit ClAkw9 and the zpq2Mm empty
worker directory from the local lab. The pinned manifest digest is
`18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0`.
These inputs are not included in the release.

```sh
unset PC99_INSTALLED PC99_INSTALLED_SHA256 PAIR_INPUT AOS_PORTABLE_LAB
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export BOOT_KIT="$PWD/_build/evidence/boot-kit-ClAkw9/boot-kit"
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-zpq2Mm"
timeout -k 20 660 make GUEST_OS=none qualification-installed-compact
```

[Acquisition](../../../../xtask/src/qualification/provision/kit.rs)
snapshots the two compressed disks, receipt and reader in private scratch.
Only the PC99 disk expands. The [installed path](../../../../xtask/src/qualification/provision/installed.rs)
checks all 8,000,000,000 bytes against the authenticated receipt and
inspects the partitions. The ARM worker uses its own U-Boot and disk.
The packaged runner and standalone source disk lists have no new profiles.

The [first attempt](missing-tool.json) lacked mdel. Adding mtools to PATH
allowed the [expanded baseline](expanded.json) on dd4e8b46 to pass in
71.626 s. To repeat the [expanded regression](expanded-after.json)
(73.105 s), use the same environment and run

```sh
work=$(mktemp -d)
export PC99_INSTALLED="$work/pc99.raw"
export PC99_INSTALLED_SHA256=96cf2c8abd6a48794d6fd4d7f0b8e431dead5a8825a3f7b14339cfc52f1daa9a
zstd -d --sparse "$BOOT_KIT/agentos-pc99.raw.zst" -o "$PC99_INSTALLED"
timeout -k 20 660 make GUEST_OS=none qualification-installed-nodes
unset PC99_INSTALLED PC99_INSTALLED_SHA256
```

The [direct run](compact.json) took 80.935 s including six ARM boot
refusals, five membership boots and two restarts. The [selected events](events.jsonl)
show identical disk and firmware digests after restart, clone refusal,
leader replacement, denial of stale and replayed commands and a minority
timeout. The audit record committed but the supervisor withheld dispatch.
All three successful runs removed scratch and left zero children.
Durations are individual observations. The Linux supervisor holds
credentials and controls QMP. Three loopback mTLS voters provide no
independent machine failure domains. Pi boot, physical networking,
physical isolation and migration are outside this test.

For negative checks rerun the direct target separately with
[PAIR_INPUT also set](mixed.log), then against a disposable kit copy
with [byte zero of the Pi archive replaced with ASCII X](damaged.json),
then [X appended to SHA256SUMS](manifest.json). Expect nonzero status
before enrollment in each case. The [16 provisioning tests](unit.log.gz)
ran with `cargo test --offline -p xtask qualification::provision`.
[Host tests](host.log.gz) passed with `make GUEST_OS=none test-host`.
Paths in test logs are abbreviated. No kernel or guest code changed.
