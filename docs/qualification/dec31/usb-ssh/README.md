# USB provisioning over an isolated administrative SSH connection

[Physical tracking](https://github.com/jordanhubbard/agentos/issues/468) ·
[Reviewed assumptions](../../../TCB.md) · [Acceptance](criteria.txt) ·
[Versions](versions) · [Inputs](provision.json) · [Harness](../../../../xtask/tests/management/usb.rs)

## Operator model

Use Linux x86-64 with KVM. The pc-usb-lab and pi-usb-lab roles extend
the [management service](../../dec21/management/) only for these tests.
Each uses a fresh client key and server key, one-use enrollment and
a loopback-only SSH port with a pinned server identity. The authorized
operator receives a full root shell. The launcher attaches one new virtual
USB drive at 66 or 96 MiB by inherited descriptor. There is no argument
for a physical target. Starting a manager consumes its enrollment even
when a scratch file already exists or QEMU fails. Never reuse that directory.

The operator uploads one **raw** file over a non-PTY SSH session to
/run/boot.raw, loads the pinned USB driver with insmod /etc/usb.ko and
waits for /dev/sda. In a fresh SSH PTY the operator runs the following
inside the disposable VM using the raw digest from the trusted receipt.

    /bin/agentos-write /run/boot.raw TRUSTED_RAW_SHA256 /dev/sda

Confirm only the displayed lab serial AOS-MANAGED. The test verifies
input and output digests and compares the returned file byte for byte
after reaping the manager. It rejects a truncated upload, missing PTY,
wrong serial and attempted repeat on a populated disk. The original media
remain private input files. The operator can bypass checks inside this VM.
QEMU, the host, the operator, firmware and distribution of credentials
remain trusted. No guest gets SSH access, a USB grant or a new seL4 cap.

The cold reader uses only the two recovered archives and the original
receipt snapshot. The PC runtime test then boots the very same returned
PC disk under a snapshot, using a different SSH manager and operator key.
It checks installer key rejection, console offsets, restart while SSH stays
connected, revocation, replay rejection and the final backing file digest.
QEMU routes port 0x3f8 to the diagnostic link. The physical HP console
has not been identified. On Arm virt, U-Boot reads the Pi file and refuses
cross-board execution. This test does not boot a Pi or validate Pi runtime
SSH, media power-loss behavior, real USB devices or cluster installation.

## Reproduction

Use the [installer menu inputs](../install-menu/) and the
[management dependencies](../../dec21/management/). Set MGMT_DEPS to the
pinned extracted dependency tree, USB_MODULE to the matching compressed
usb-storage.ko.zst in versions and PAIR_INPUT to the compact pair directory.
Use new absolute paths in trusted private directories. In a checkout
with a populated Cargo cache and the four-board SDK run

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_DEPS USB_MODULE PAIR_INPUT
    printf '1\n69206016\n100663296\nBUILD\n' | make GUEST_OS=none install-media

Set provision to the printed evidence directory. Generate fresh GPT
identifiers through the normal provisioner. Preserve its own receipt.

    export BOOT_DISKS="$provision/boot-disks" BOOT_RECEIPT="$provision/result.json"
    export MGMT_RESULT="$(mktemp -d)/run"
    make GUEST_OS=none test-management-usb
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

Require the Make exit status and MGMT_RESULT/result.json passed=true.
Retain the evidence before removing the private run. Each logs.tar.gz
here excludes the two compressed disk images. Serial and SSH logs can
contain terminal escape sequences. Inspect them as data.

## Development evidence

- [t1](t1/result.json) failed after the harness closed PTY input early.
  The remote echo alone did not establish a decision. The client now
  waits for the prompt and holds stdin open through process exit.
- [t2](t2/result.json) exercised both writes. [t3](t3/result.json)
  added partial and repeat cases. Both cold checks ran separately.
- [t4](t4/result.json) and [t5](t5/result.json) incorporated cold replay
  before accepting a pass. t4 supplied incompatible inventory selectors
  that the harness removes before invoking the reader.
- [t6](t6/result.json) replaced virtboot.bin with 1058456 zero bytes.
  Both writes completed. The unqualified reader failed the overall test.
- [t7](t7/result.json) and [t8](t8/result.json) added the same-disk
  PC runtime test. Both passed. The authenticated shell survived a target
  restart, with 10253 bytes before and 10253 after. Observed readiness
  was 6.337029 and 7.470428 seconds respectively. These timings are
  specific to the emulated setup. t8 also set BOOT_KIT to a nonexistent
  directory, BOOT_KIT_EXPORT to inventory and BOOT_KIT_SHA256 to bad.
- The active management suite passed 15 tests under umask 022, with 15
  ignored. The separate live re-enrollment regression passed, including
  deliberate capture errors. The host suite passed with 717 xtask tests
  and 195 ignored. This change affects the hosted management environment
  and test harness only. The target binaries were reused.
