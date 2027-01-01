# Arm virt cold boot from installed media · #468

[Criteria](criteria.md) · [Base](base) · [Harness](../../../../xtask/tests/management/installed_arm.rs) · [EFI source](../../../../boards/installer/install.c)

The [four-role test](../arm-control/) writes Pi bytes, then uses a separate
Arm virt disk at runtime. This additional scenario connects installation
and runtime on the same virtual board model. It keeps the original Pi and
PC99 writer profiles separate.

## Reproduce on Linux

Follow the [compact kit prerequisites](../compact-media/) for the private
build directory, pinned firmware, Linux KVM management VM, loopback SSH
and offline Cargo cache. Supply the [EFI inputs](../../dec21/admission-efi/)
including GNU_EFI_SOURCE pointing at gnu-efi_4.0.0.orig.tar.gz. Use
Clang, lld-link and mtools on PATH. The new target needs MGMT_DEPS and
MGMT_ARM. Only the independent regression uses MGMT_WRITER.

    export MGMT_ARM="$build/pair/arm" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-arm-installed
    MGMT_RESULT="$(mktemp -d)/result" MGMT_PROFILE=compact make GUEST_OS=none qualification-management
    cargo test --locked --offline -p xtask --test management
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

See [tool versions](tools.txt). Use private scratch and fresh absolute
result paths. The Make target bounds the VM test at 650 seconds. On a
forced kill, treat an incomplete result as failed and check for abandoned
private scratch containing keys before reusing the lab.

## Boundaries

AAVMF runs a private AArch64 build of the USB EFI writer on QEMU virt
TCG with Cortex-A57. The test packs nonzero pages of the admitted disk,
deletes the staged raw input and removes build intermediates. The
AOS_ARM_VIRT_ONLY build excludes desktop selection and recognizes
only the arm-virt tag. Its first VM receives a Pi tag on a 96 MiB disk.
Require no enrollment before geometry, plus equal full hashes after
shutdown. The second VM receives a fresh enrolled blank disk. Require
body verification and readback, shutdown, the original device and inode
held open throughout and the full [admission digest](../../../../boards/qemu-aarch64/admission.sha256).
Remove the writer before a fresh QEMU process boots the same file over
read-only virtio-blk using separately pinned U-Boot. Recheck identity and
digest after runtime. The bus and firmware change across this reboot.

These checks assume trusted host tools, firmware, account and private
directories. They cannot rule out a transient substitution by the host.
Root SSH terminates on separate disposable Linux management VMs. They
own the console and control channel. This exercises neither physical
Pi firmware nor HP console routing, power-loss durability, DMA isolation
or a two-machine deployment. No new seL4 build or OS gate claim.

## Results

The [positive pilot](first.log.gz) passed in 37.65 s. The first
[foreign-tag attempt](final.log.gz) exited 2. The [console](refusal-failed.console.gz)
showed the intended refusal but the harness still required positive
write progress. That failure could not establish an unchanged disk.
Only the refusal branch now requires absence of scanning, writing and
successful readback. Both positive write markers are still required.

The [corrected run](checked.log.gz) passed in 60.00 s including the
refusal, two positive boots and SSH checks. The [Pi-tagged file](unchanged.sha256)
retained its digest. The [installed disk](result.json) matched the
100663296-byte Arm virt input before and after runtime. The [three
sessions](roles.json) verified root access and rejected a wrong key,
wrong host pin, reverse forwarding, replay and a revoked credential.
The [control receipts](node.jsonl) show worker 1 progressing and
stopping, then worker 2 retiring on a cross-write fault. Final active
slot 0, epoch 3, retirement mask 3. See the compressed consoles for
[refusal](foreign-arm-installer.console.gz), [installation](arm-installer.console.gz)
and [runtime](arm-runtime.console.gz). Treat terminal bytes as untrusted.

[Five management component tests](components.log.gz) passed, including
rejection of a same-byte replacement, symlink and changed contents.
The [initial host suite](host.log.gz) passed. One repeat used an
[invalid timeout option](host-repeat.log.gz) and exited 125 before Make.
The [corrected host run](verified-host.log.gz) passed with 666 focused
tests and 152 ignored. The [standard writer comparison](standard.sha256)
used clang -E -P for both Windows GNU targets on the base and current
install.c with compact sizes and hashes, GNU EFI headers, -ffreestanding
-fshort-wchar -Wall -Werror -O2 and no private define. Both comparisons
matched. This checks preprocessed C only. The four-role runs consume
the existing pinned compact writer.

The independent [initial regression](baseline.log.gz) passed in 134.58 s.
The [final regression](regression.log.gz) passed in 135.25 s with
[identical pins](regression.json), four managed stages and reenrollment.
