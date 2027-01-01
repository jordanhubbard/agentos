# Reproduce the enrolled compact kit

[Issue 738](https://github.com/jordanhubbard/agentos/issues/738) ·
[Criteria](criteria.txt) · [Base](base) · [Inputs](versions) ·
[Trust boundary](../../../TCB.md#offline-boot-installer)

The [previous rebuilds](../media-refresh/) produced identical input
disks but different GPT identities and receipts. Their installer
refusals remain correct. The new [builder](../../../../xtask/src/qualification/provision/kit.rs)
reproduces a single historical enrollment. The EFI allowlist is unchanged.

The compact builder uses the original GPT disk and partition GUIDs
with fixed capacities of 8,000,000,000 PC bytes and 16,000,000,000 Pi
bytes. It checks source bytes, boots PC99 on Q35, reads the Pi FAT
payload through U-Boot on Arm virt, compresses and decodes each disk,
then compares every measured field with the [enrolled records](../../../../xtask/src/qualification/provision/compact-enrollment.json).
The transported elapsed_ms of 56,665 belongs to the original build.
Current timing and outcomes are in each enclosing result.json.
A separate rehearsal snapshots the five files, checks the enrolled
manifest, revalidates both whole disks and repeats the emulated checks
before publication. Use one copy per isolated lab. Duplicate GUIDs
are unsafe as machine identities or selectors among attached clones.

## Reproduction

Use the [paired build prerequisites](../../dec27/integration/#build-and-rehearse)
and [EFI dependencies](../../dec21/admission-efi/). Check the
[Arm pins](../../../../boards/rpi5/inputs.sha256) under ARM_INPUTS.
For locally unpacked cross tools export their bin directory on PATH,
set BISON_PKGDATADIR and M4 to the unpacked share/bison and bin/m4,
and set LD_LIBRARY_PATH and LIBRARY_PATH for the host libraries.
This lab also used C_INCLUDE_PATH for the unpacked host headers.
Use private local storage with at least 60 GB available. Copy the
printed absolute Qualification evidence path to build after success.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export SEL4_SDK="$MICROKIT_SDK"
    timeout -k 20 1100 make GUEST_OS=none qualification-compact-kit
    export BOOT_KIT="$build/boot-kit"
    export BOOT_KIT_SHA256=18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0
    (cd "$BOOT_KIT" && sha256sum --strict -c SHA256SUMS && echo "$BOOT_KIT_SHA256  SHA256SUMS" | sha256sum -c -)
    timeout -k 20 1600 make GUEST_OS=none qualification-efi-verify

To reuse an existing pair without its provisioned disks or kit, run

    PAIR_INPUT="$build/pair" timeout -k 15 720 make GUEST_OS=none qualification-rebuild-compact

The [first](first.json) and [second](second.json) rebuilds used pair
directories LsuIEW and 0wmzKl. Both matched all five files of ClAkw9
by diff -qr ([first](first.compare), [second](second.compare)).
The runs took 102.620 and 108.299 seconds. Some tests ran concurrently.
This measures elapsed test time only. Keep the private EFI writer,
images, firmware inputs and credentials out of public artifacts.

## Failure checks

[PC corruption](damaged.json) and [Pi corruption](damaged-pi.json)
both exited with Make status 2 before publication. The second trial
completed the PC path before refusing the altered Pi source. Neither
evidence directory contained boot-kit. See [source hashes](damaged.sha256).
To repeat, set build to a successful paired source build and use only
the new temporary files below.

    for board in pc99 pi5b
    do
        work=$(mktemp -d)
        mkdir "$work/diagnostics" "$work/arm"
        cp "$build/pair/arm/virtboot.bin" "$work/arm/"
        cp "$build/pair/diagnostics/agentos-pc99.raw" "$work/diagnostics/"
        if test "$board" = pi5b
        then
            cp "$build/pair/diagnostics/agentos-pi5b.raw" "$work/diagnostics/"
        fi
        printf '\161' | dd of="$work/diagnostics/agentos-$board.raw" bs=1 seek=1450000 conv=notrunc
        if PAIR_INPUT="$work" timeout -k 15 720 make GUEST_OS=none qualification-rebuild-compact
        then
            exit 1
        fi
    done

Require the specific source or capacity refusal in result.json, no
published kit and no remaining children. Other failures are inconclusive.

## Local checks

[Unit tests](lib-final.gz) passed 648 with 98 ignored, including the
enrollment digest check in the passing suite. [Host tests](host.gz)
and [policy](policy.gz) passed. One [host rerun](host-final.gz) used
nonexistent host CPUs 32–39 and failed before Make. The [retry](host-retry.gz)
on CPUs 24–31 passed.

    cargo fmt -p xtask -- --check
    cargo test --locked --offline -p xtask --lib
    make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check

## Source build, export and firmware

The [single command build](source.json) ran the board builds and tests
and reproduced the five files [exactly](source.compare) in 263.515 s.
This checkout had build caches. See [PC events](pc99.gz), [Arm events](arm.gz),
[fresh disk records](source-events.gz) and [private rehearsal](source-rehearse.gz).
The Arm virt admission test exercises a separate worker composition.
Pi execution remains untested.

The [SD export](sd.json) of that build took 62.959 s.
The emulated Pi 4 read the matching Pi 5B payload and correctly
refused execution with zero writes. A [separate checksum pass](raw.verify)
matched both sparse disks. GPT and MBR checks found no errors.
Use the source evidence directory as build, with the same BOOT_KIT
and BOOT_KIT_SHA256 as above. Use the printed new directory as export_dir.

    AOS_SD_DTB="$build/pair/arm/raspi4b.dtb" BOOT_KIT_EXPORT=sd timeout -k 15 840 make GUEST_OS=none qualification-rehearse
    (cd "$export_dir/raw-disks" && sha256sum --strict -c SHA256SUMS && sgdisk -v pc99.raw && sfdisk --verify pi5b.raw)

The [EFI trial](efi.json) used the first rebuild and took 272.219 s.
OVMF on Q35 and AAVMF on Arm virt installed and independently
verified the enrolled 8 GB and 16 GB disks. [Events](efi-events.gz)
include screen verification without serial, SATA and ambiguous target
refusal, three detected corruptions at byte 100, 128 MiB and the last
PC byte, and the restored whole-disk checks. The temporary writer
[matched](writer.sha256) the private compact writer [by cmp](writer.compare).
The verifier publishes only verify.img. Run qualification-efi-install
with the same kit to produce install.img if needed. That separate
full writer fault suite was not repeated here.

## SSH management

The [management run](management.json) used the existing identical
compact writer and the new Arm port artifacts. [All four roles](roles.json)
obtained UID 0 in a dedicated Linux management VM. Replay, wrong keys,
wrong host pins and reverse forwarding were denied. The [tests](mgmt.gz)
also exercised re-enrollment, rotation and loss reporting. No private
keys or administrative transcripts are included. This loopback topology
depends on the host and QEMU console connections. It establishes no
physical console path. Set MGMT_DEPS per the [management lab](../../dec21/management/)
and use a new absolute MGMT_RESULT path in a private directory.

    export MGMT_PROFILE=compact MGMT_WRITER="$install_dir/install.img"
    export MGMT_ARM="$build/pair/arm" MGMT_RESULT="$lab/management"
    timeout -k 20 720 make GUEST_OS=none qualification-management

## Installed inputs and guest recovery

Use [installed suite prerequisites](../../runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery).
The PC disk came from the single-command kit. The separate empty
Arm virt archive zpq2Mm was verified against the installed pins.
The deliberately altered local managed fixture had the wrong firmware
digest. The NAS managed archive NBWfvm passed its file checks and
the independent installed-suite pins. Use that original archive.
The Pi disk participates in kit verification only. The Linux host
controls the emulators and three loopback mTLS etcd members.

    unset PC99_INSTALLED PC99_INSTALLED_SHA256 PAIR_INPUT AOS_PORTABLE_LAB
    unset BOOT_KIT_SHA256 BOOT_KIT_EXPORT AOS_SD_DTB
    export BOOT_KIT="$build/boot-kit"
    export ARMVIRT_BOOT_DIR="$media/armvirt-zpq2Mm"
    timeout -k 20 720 make GUEST_OS=none qualification-installed-compact
    export ARMVIRT_BOOT_DIR="$media/armvirt-managed-NBWfvm"
    timeout -k 20 720 make GUEST_OS=none qualification-installed-compact-guest-io
    timeout -k 25 1430 make GUEST_OS=none qualification-compact-publication

[Membership](membership.json) passed five boots, two restarts and
clone denial in 89.782 s. [Guest I/O](guest.json) took 110.727 s.
Both the normal case and the lost create reply case refused a busy
slot and released it after teardown. The normal case also checked three
stale denials. See [membership](membership-events.gz) and [guest](guest-events.gz)
events with command records omitted. No migration or physical fencing
was tested here.

The [publication suite](publication.gz) passed both supervisor SIGKILL
boundaries in 226.54 s overall. The damaged trials deliberately have
failed inner receipts. The outer test required that exact refusal,
no replacement boot, and successful comparison of the surviving state.
Each trial used a separate store and left zero children.

| Release transaction | Damaged disk | Intact disk |
| --- | --- | --- |
| Before commit | [84.216 s](before-release-damage.json), [quarantined](before-release-damage-events.gz) | [142.075 s](before-release.json), [cold recovery](before-release-events.gz) |
| After commit | [83.051 s](after-release-damage.json), [revision 17 retained](after-release-damage-events.gz) | [140.035 s](after-release.json), [cold recovery](after-release-events.gz) |

These observations cover the host-supervised laboratory. The media
lack onboard cluster credentials and independent storage fencing.
A recovered guest starts cold. No downtime estimate follows from the
total test times.

The [repository gate](gate.txt) exited zero with 27 Arm, 10 x86-64
and 10 RISC-V QEMU passes, including [two-guest routing and durable
reconciliation](vnet.txt). Use the [pinned SDL consumer](../../dec26/cm5-join/)
as REMOTEOS_SDL_BIN with the four-board SDK and the repository gate
guest inputs. The local run used CPUs 0–15.

    timeout -k 30 2000 taskset -c 0-15 make gate
