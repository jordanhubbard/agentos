# Install a saved PC99 and Arm virt pair by local keyboard

[Criteria](criteria.txt) · [Keyboard driver](../../../../xtask/tests/management/local.rs) · [Installed pair](../../../../xtask/tests/management/usb_boot.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Use this path to rehearse installation and placement without enrolling
the setup machine. The installer is a Linux x86-64 UEFI VM with a USB
keyboard, no NIC and no serial console. The two payloads are for the
QEMU admission workloads only. Use the [separate diagnostic kit](../paired-media-trace/)
for PC and Pi 5B media preparation. No physical writes or boots here.

## Reproduce

Start with the [installed pair prerequisites](../usb-persist/#commands)
and the [pinned input disks](../../dec31/usb-pair/#repeat). Use a trusted
Linux KVM host, private local scratch on one filesystem and short paths.
Keep the same [timing settings](../usb-recover/) across boots.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS USB_MODULE PC99_ADMIT_DISK MGMT_ARM
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT AOS_PC99_DISPLAY PAIR_DEBUG_SECONDS
    unset PC99_BYTES PI5B_BYTES AOS_TEST_ADDRESS
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    export PAIR_STATE="$(mktemp -d)/state"
    make GUEST_OS=none install-qemu-pair-local
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none check-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list | jq length

The first command creates and boots temporary setup media, then sends
keystrokes over QMP. Inspect [inventory](inventory.png) to distinguish
the read-only setup disk and both destinations. Each selection is
cancelled first. The test then reselects, enters the device path,
waits for the image check and types the serial-specific confirmation.
See [PC review](confirm-pc99.png) and [Arm review](confirm-arm-virt.png).
Block counters and independent full-file digests provide the write
checks. The harness powers down setup, discards staging sources and
retains open file handles to check object identity through placement.
Each later boot uses fresh management SSH credentials. The normal
[operator window](../pair-access/) remains available. Setup enrollment
and subsequent runtime management have independent lifetimes.

## Build only

To retain a separate QEMU setup image, use the same inputs.

    work=$(mktemp -d)
    export USB_ADMISSION_INPUT="$work/disks" INSTALLER_OUT="$work/setup"
    mkdir "$USB_ADMISSION_INPUT"
    cp "$PC99_ADMIT_DISK" "$USB_ADMISSION_INPUT/pc99.raw"
    cp "$MGMT_ARM/port.raw" "$USB_ADMISSION_INPUT/arm-virt.raw"
    make GUEST_OS=none installer-usb-admission-local
    export INSTALLER_SHA256=$(cut -d' ' -f1 "$INSTALLER_OUT/SHA256SUMS")
    make GUEST_OS=none check-installer-admission-local

The build checks the embedded EFI application and initrd against their
staged bytes and compares the unpacked file names with the [admission
allowlist](../../../../tools/management/admission-local.files).
The installer hash identifies one build. It supplies no signature or
independent provenance. The disk pins are fixed separately. Keep setup
images private and off physical devices.

## Measurements and regressions

The [first compile](local.gz) collided with an existing test name. The
renamed helper is shared by the two keyboard paths. The [installation](install.gz)
then passed in 118.23 seconds including placement and injected failures.

| [Keyboard observations](keyboard.json) | Capacity | Bytes written at cancel | Final write bytes | Reads observed |
|---|---:|---:|---:|---:|
| [PC99](verified-pc99.png) | 69,206,016 | 0 | 9,437,184 | 207,631,360 |
| [Arm virt](verified-arm-virt.png) | 100,663,296 | 0 | 8,392,704 | 302,003,200 |

Read counts are snapshots after crossing the harness threshold. The writer
can skip zero regions after the blank check. Both [disk identities](disk-identity.jsonl)
were unchanged before and after placement and at save. The [PC receipt](reconciled.json)
records 32 calls. The [Arm receipt](arm-reconciled.json) shows progress
from 265 to 6559 and retirement. Both histories matched after deliberate
manager kills. These are functional receipts with a trusted host. No
durability, physical isolation or general failover qualification follows.

The [image checked](checked.sha256) during the boot matched keyboard.json.
That run started before the Make allowlist check was integrated, so
[verification](verified.gz) ran independently against that exact setup
directory. A [second build](build.gz) exercised automatic verification.
Its [different hash](build.sha256) is recorded separately. Only the first
admission setup image exercised both writes. The second [reached the menu](retained.png)
and powered off by keyboard without targets attached. Its SHA-256 matched
before and after this separate boot. The FAT tool warned that the
partition ended before the end of the disk. The GPT check passed.

* [An enrollment input](invalid-key.gz), [incorrect PC bytes](invalid-image.gz),
  [the diagnostic allowlist against admission media](wrong-profile.gz)
  and [reuse of an occupied state path](reuse.gz) all returned Make status 2.
* [Enrolled installation](enrolled.gz) with install-qemu-pair in a second
  private directory passed including refusal of the setup key by both
  runtimes. The [diagnostic keyboard test](diagnostic.json) also passed
  on fresh compact PC and Pi images using the [diagnostic commands](../paired-media-trace/).
* [Management](management.gz) passed 37 with 55 ignored. The [host suite](host-final.gz)
  passed 726 library tests with 201 ignored and completed host integration.
  No seL4 code change or new OS gate claim.

    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The [separate boot](boot.gz) passed in 49.66 seconds using the [saved
disks](boot-1/result.json). Both manager IDs changed. The [PC](boot-1/reconciled.json)
completed 32 calls again and [Arm](boot-1/arm-reconciled.json) progressed
from 431 to 9131. The [final preflight](final.gz) passed and the journal
listing contained six records. Time here includes teardown and fault
injection. It does not measure time to readiness.

To inspect the standalone image without attaching any writable drives,
use a graphical QEMU host and select p then Enter to shut down. The
recorded test used the same virtual devices with display output captured
through the monitor.

    qemu-system-x86_64 -machine q35,accel=kvm -cpu host -m 1536 \
      -bios /usr/share/ovmf/OVMF.fd -no-reboot -device qemu-xhci -device usb-kbd \
      -drive "if=none,id=boot,file=$INSTALLER_OUT/installer.raw,format=raw,readonly=on" \
      -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on \
      -nic none -serial null
