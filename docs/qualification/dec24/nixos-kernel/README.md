# NixOS 26.05 kernel generations on installed EFI media

[Acceptance](../../acceptance.md#nixos-kernel-generation-494) ·
[Issue 494](https://github.com/jordanhubbard/agentos/issues/494) ·
[Generation checks](../../../../xtask/src/qualification/nix_kernel.rs)

## Scope

A Linux x86-64 host with nested Intel VMX builds two NixOS closures
from the same [pinned expressions](../../../../xtask/src/qualification/nixos_root.rs).
The default generation uses Linux 6.18.68. The candidate enables
pkgs.linuxPackages_latest from that revision and resolves to Linux
7.3.9. The lab signs each closure with the disposable store key and
copies it into the offline guest store. Each dependency query must
include the exact system path and 536 paths. These are overlapping
sets. See the [inventory and configuration digests](guest.sha256).

The two kernels and initrds are prepositioned on ext4 and checked
against independent pins. One unchanged GRUB program chooses both
the kernel pair and matching system init. The operator holds root on
this disposable guest through pinned SSH. The guest checks its running
kernel, active system and profile link, and hashes the candidate files.
It rejects generation 99, switches the system profile to generation 2,
and publishes the boot selector after sync. On the next authenticated
boot it selects generation 1 and removes the selector. Both store
closures remain installed. The delivery path for GRUB itself is
[qualified separately](../grub/README.md).

This procedure tests an offline-prepared upgrade and planned rollback
with orderly guest shutdown. It does not cover an in-place network
rebuild, automatic fallback during failed boot, an interrupted
profile update, Secure Boot or physical NVRAM. The profile link
and boot selector are separate writes. After interruption discard
this private disk and start fresh. Never use a host disk or an
existing installation as the test target.

## Reproduce

Use the [installed distribution setup](../../runbook.md#intel-installed-distribution-tests)
and [EFI tools](../disk-efi/README.md). Provide the pinned NixOS
minimal ISO, OVMF image, Cargo lock and the normal release and binary
cache access. Use a private local checkout with at least 60 GiB free.
The builder uses bubblewrap and needs user namespaces. Preserve the
printed evidence directory privately because the raw disk contains
SSH keys.

```sh
set -eu
unset AOS_TEST_GRUB AOS_GRUB_EXPECT AOS_TEST_EFI_MOVE
unset AOS_TEST_ROCKY_KERNEL AOS_ROCKY_STAGE AOS_NIXOS_STAGE
export TMPDIR=/var/tmp
sha256sum --strict -c docs/qualification/dec24/nixos-kernel/input.sha256
AOS_TEST_NIXOS_KERNEL=1 timeout -k 20 4800 make qualification-nixos-efi-session
```

Discovery used two disposable builds. The first produced a different
store path than the baseline and failed the existing pin. The second
stopped after exporting both candidate hashes and the inventory.
Neither qualified a boot. The first integration build failed on Rust
visibility of the opt-in predicate. After fixing it, the harness refused
[simultaneous loader changes](conflict.json) and
[simultaneous EFI transfer](stale.json) before disk creation.

## Results

The [complete run](generations.json) took 870.272 seconds including
the builds and initial login probe. The [guest checks](generations.txt)
and [events](generations.jsonl) record three distinct boot IDs,
the same machine and root filesystem identities and three S5 shutdowns.

|Session|Kernel|Elapsed|Guest operation|
|---|---|---:|---|
|Original|6.18.68|231.863 s|Reject generation 99 and select 2|
|Candidate|7.3.9|225.865 s|Verify generation 2 and select 1|
|Restored|6.18.68|195.572 s|Verify original system and absent selector|

With the [same source inputs](input.sha256) over 5de608eee5,
`cargo test --locked --offline -p xtask` passed with 395 main
binary tests and one ignored. `make test-host policy-check` and
`make gate` passed with [45 emulator checks](gate.txt). The
[loader trials](../grub/README.md) used the earlier harness without
the generation option. Physical acceptance remains separate.
