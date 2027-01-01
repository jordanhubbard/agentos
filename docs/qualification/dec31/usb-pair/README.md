# Place work on two USB-installed QEMU targets

[Acceptance](criteria.txt) · [Trust model](../../../TCB.md) ·
[Harness](../../../../xtask/tests/management/usb_boot.rs) ·
[Placement](../../../../xtask/tests/management/installed_pc.rs) ·
[Inputs](disks) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The dedicated **QEMU ONLY** menu installs the existing 66 MiB PC99
admission image and 96 MiB Arm virt admission image. The harness then
boots those same virtual disk files together and uses agentos-place to
request work on the matching members. The separate default menu still
prepares PC and Pi 5B diagnostic media. The hardware targets and the
emulator pair cannot substitute for each other.

## Repeat

Use the [UEFI installer prerequisites](../usb-boot/) with an x86-64 KVM
host, private scratch, USB_MODULE and MGMT_DEPS. Obtain the pinned
[PC99 disk](../pc-admission/) from qualification-pc99-admit and set
PC99_ADMIT_DISK to its absolute agentos-pc99.raw path. Use
[the compact kit](../../dec29/paired-software/) and set MGMT_ARM to
the absolute pair/arm directory containing both port.raw and
port-boot.bin. The new USB targets require neither the old EFI writer
nor physical access. The independent older path needs GNU_EFI_SOURCE
as described in [the installed pair](../installed-pair/).

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_ARM PC99_ADMIT_DISK USB_MODULE MGMT_DEPS
    unset INSTALLER_PRIVATE_EXPORT AOS_PC99_DISPLAY
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/normal" make GUEST_OS=none test-usb-placement
    MGMT_RESULT="$lab/discard" make GUEST_OS=none test-usb-placement-discard
    MGMT_RESULT="$lab/journal" make GUEST_OS=none test-usb-placement-journal
    make GUEST_OS=none test-usb-placement-replay
    MGMT_RESULT="$lab/legacy" make GUEST_OS=none qualification-management-pc
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

Require each Make exit and passed=true in the corresponding result.json.
The three USB placement scenarios each have a 900 s outer deadline.
The replay runs on the repository fixtures. See [the diagnostic
procedure](../usb-boot/) to repeat test-installer-usb with the original
8 GB PC and 16 GB Pi archives. No physical device path is involved.

## What was exercised

OVMF cold boots the private setup stick in an x86 KVM VM. The test
selects a board locally, cancels and checks the SSH host pin and key
policy. A cancelled write leaves all PC bytes zero. The operator then
uses the same text menu over SSH to write each USB disk. The menu has
explicitly different work profiles and USB serials. After local poweroff
the host hashes both outputs, removes the raw staging copies and renames
the output files into the runtime directory. It holds descriptors from
creation through teardown and verifies device, inode and complete digest
before and after execution. The compressed copies inside preparation
media are never attached to either runtime.

The Arm target boots via port-boot.bin with port.raw as a read-only
virtio disk. PC99 boots via OVMF with a snapshot of installed.raw. Both
use TCG on one host, independent KVM service VMs and pinned SSH sessions.
Each service refuses the setup key and its peer's key and host identity.
The real two-member CLI refuses wrong roles, stale boots and duplicates.
The PC serial evidence binds the admission challenge to 32 survivor
calls, intact memory and retirement. Arm progress is observed across a
run and stop. Arm restart and late STATUS checks use the same management
SSH session. Counters below are workload observations, not rates.

| Scenario | End-to-end seconds | PC calls | Arm before → after |
|---|---:|---:|---:|
| [Normal](normal/) | 53.56 | 32 | 378 → 10194 |
| [Lost replies](discard/) | 54.74 | 32 | 545 → 9688 |
| [Journal](journal/) | 56.45 | 32 | 489 → 10172 |

[Initial pair](pair/) passed before the disk identity rows were added.
Lost replies discard the two service responses and use the existing
claims for reconciliation. The journal run instead sends CLI output to
/dev/full, rejects resubmission, kills both manager processes and removes
VM scratch. Offline histories match the prior live witnesses. Two extra
reserved intents remain unresolved. [Replay](replay.gz) rejects truncated
disk rows, changed inodes, wrong disk pins, orphaned entries, symlinks,
swapped receipts and damaged journal data. The replay cannot establish
that processes actually ran. Each logs.tar.gz retains the original
transcripts, which can contain terminal controls.

A [negative build](bad.gz) put the 96 MiB Pi diagnostic at arm-virt.raw
beside the pinned pc99.raw in a private USB_ADMISSION_INPUT directory.
With a fresh MGMT_PUB and INSTALLER_OUT, installer-usb-admission refused
the Arm digest with Make exit 2 and produced no installer.raw.
The unchanged [diagnostic workflow](diag/) also passed in 111.95 s.

The two predefined jobs do not establish general agent placement, a
resident network cluster, transparent guest migration, cross-ISA
migration or recovery of a running workload. The independent journal
retains past receipts only. No hardware or new kernel assurance follows.

[Host regression](host2.gz) passed including 717 xtask library tests
(195 ignored). [Management](unit2.gz) passed 16 active tests including
the offline archive check, with 20 ignored. The live scenarios above
are separately invoked ignored tests. [Versions](versions) identify
the toolchain. The initial pair preceded identity logging. The normal
and discard runs preceded the additional journal branch and its
offline_history result field. No timings from the diagnostic install
or original EFI suite enter the table.

The independent [older EFI regression](legacy/result.json) installed
both disks and failed the Arm progress requirement. The manager reported
34 then 2795 over 500117723 ns. The minimum remains 4096. The operation
was unconfirmed and the harness tore down the deployment without retrying
the request. Other runs overlapped that trial. The receipts do not
establish a cause. See also [earlier variability](../paired-tcg/).

A [fresh EFI run](legacy2/) with unchanged limits passed in 109.25 s,
with 408 then 5929 events. The first miss remains evidence of variability.
[Earlier admission replay](prior.gz) also passed. The USB workflow does
not relax these limits or establish a reliability rate.
