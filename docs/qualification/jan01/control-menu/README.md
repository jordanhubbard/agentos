# Build a private SSH installer for HP diagnostics and Pi 5B UART control

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Acceptance criteria](criteria.txt) · [Host command](../../../../xtask/src/qualification/install_menu.rs)

**Use option 5 only with a physically isolated Pi debug connection.**
Anyone able to send bytes on that cable can interact with the bootloader
and start and stop agents without logging in. SSH protects access to the
separate Linux management environment. It cannot secure the Pi connector.
Choose [option 4](../ssh-menu/) for the ordinary Pi diagnostic instead.

## Inputs

Use a trusted Linux x86-64 host with KVM, QEMU for PC and Arm, OVMF,
GNU mtools, sgdisk and the remaining [SSH prerequisites](../usb-ssh-fit/).
Use short absolute paths on a private filesystem outside the checkout
for SSH_MENU_OUT and the build inputs. Keep enough space for several
copies of the chosen disk capacities. Never supply a device path.

* Set PC_REBUILT to the compact 1080p [PC rebuild](../rebuilt-menu/).
* Set PI_REBUILT to rpi5b_2gb.raw in the [primary build](../primary-uart/).
  The sibling virtboot/u-boot.bin is required for reading back the Pi
  payload as data. The ordinary Pi firmware and reader are incompatible.
* Alternatively unset both rebuild variables and set PAIR_INPUT to the
  [pinned three-file input](../pi-primary/).
* Set MGMT_DEPS, USB_MODULE and MGMT_ARM as for option 4. MGMT_ARM supplies
  the independent Arm virt console test. It does not boot the Pi disk.

## Build files only

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS USB_MODULE MGMT_ARM PC_REBUILT PI_REBUILT
    unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT
    private=$(mktemp -d)
    export SSH_MENU_OUT="$private/setup"
    make GUEST_OS=none install-media

Choose **5** and enter the exact PC, Pi and separate setup capacities
in bytes for media with 512-byte logical sectors. The lower bounds are
66, 96 and 128 MiB respectively. Each maximum is 128 GiB. Review the
three sizes, output directory and both authority warnings. Enter
`BUILD SSH CONTROL` to generate new credentials or press Enter to cancel.
The [test inputs](plan) use synthetic capacities only.

Use the output only after successful completion and a fresh
`$SSH_MENU_OUT/result.json` with both passed and pi_uart_control true.
Check the host key and the full fitted image against independently kept
pins. The setup file is ssh-setup.raw. The current/installer.raw base
is an intermediate image. Protect both as root credentials. Keep
current/operator separate from any boot media. Use the [operator guide](../ssh-access/OPERATOR.md)
for login, captures and revocation. Discard incomplete private builds.
Do not distribute the images. No physical operation is authorized here.

The setup machine serves SSH while running the management environment.
It must remain separate to monitor an installed target during reboot.
The PC99 disk runs a display diagnostic. The Pi disk carries the
[release single-UART profile](../primary-uart/). Neither target contains
an SSH daemon. This workflow prepares test disks for two architectures.
It does not deploy a connected cluster.

## Development evidence

The [previous command](before.gz) did not recognize choice 5. The
[first control build](menu.gz) and [diagnostic run](stock.gz) exposed a
profile mismatch after successful provisioning. The subprocess followed
the reviewed option while its parent used AOS_PI_CONTROL from the
environment to check the receipt. Both now use the reviewed option.
The next attempts [failed](compile.gz) to compile the debug test because
a capturing closure was used as a function pointer. Both entry points
now pass their profile explicitly through noncapturing functions.

The [cancel test](finalcancel.gz) supplied BUILD SSH for choice 5.
It returned without creating an output directory. The [ordinary disk
under choice 5](wrong.gz) and [control disk under choice 4](reversed.gz)
failed digest validation. [Focused tests](focused.gz) cover both
confirmation directions and both archived provision receipts. The
[host suite](host.gz) passed including 750 focused tests with 212
ignored. [Management](suite.gz) passed 49 with 76 ignored.

    cargo test --locked --offline -p xtask --lib install_menu
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The next [control](control5.gz) and [diagnostic](diag4.gz) attempts
completed the monitored writes but failed before summary publication.
Each write stage had a valid result.json of its own, archived under
[control5](control5/result.json) and [diag4](diag4/result.json).
The live [operator receipt](control5/operator.json) now includes two
text captures. The host was still checking an older exact shape without
text_frames. The corrected reader requires exactly two, verifies the
boot against the observer and rejects missing, extra or altered fields.
The [focused regression](focused2.gz) uses the captured receipt. Both
crossed debug sessions refused the wrong profile ([control as diagnostic](control5-wrong.gz),
[diagnostic as control](diag4-wrong.gz)). The [final host](host2.gz)
and [management](suite2.gz) suites passed with the same counts.

The two profile tests use separate Linux KVM management boots and
loopback SSH forwarding. They never attach a physical disk. The
[ordinary input](standard) uses the same capacities. Run the procedure
with PAIR_INPUT set to a standard diagnostic pair, both rebuild variables
unset, AOS_PI_CONTROL=1 inherited and a different private output path
to repeat the ordinary selection test. Option 4 must stay diagnostic.

## Final end-to-end runs

Both [option 5](verified5.gz) with the rebuilt files and [option 4](verified4.gz)
with a diagnostic pair and AOS_PI_CONTROL=1 completed. Option 1 also
[rejected](implicit.json) a control pair with the same inherited flag.
The full runs used CPUs 8,10,12,14 and 16,18,20,22 respectively.

| Stage | Option 5 | Option 4 |
|---|---|---|
| Source, FAT and destination pins | [control](verified5/provision.json) | [diagnostic](verified4/provision.json) |
| Key replacement and cold restart | [rotation](verified5/rotation.json) | [rotation](verified4/rotation.json) |
| Whole-disk checks | [writes](verified5/write.json) | [writes](verified4/write.json) |
| Root session and revocation | [operator](verified5/operator.json) | [operator](verified4/operator.json) |
| Separate boot without writable disks | [debug](verified5/debug.json) | [debug](verified4/debug.json) |
| Fitted setup and host key pins | [summary](verified5/result.json) | [summary](verified4/result.json) |

For each build the 201,327,104-byte fitted image passed sgdisk verification.
The 132,120,576-byte EFI partition at byte offset 1,048,576 matched its
base. Independent hashes matched the rotation, write and debug receipts.
The monitors checked a PC display frame plus two Arm virt UART and text
captures. All SSH images and keys created for these tests were disposable
and have been removed. The recorded paths identify the runs only.

Subsequent option 5 builds include the [one-job USB exercise](../usb-progress/)
on the SSH manager. This requires a dedicated bidirectional test adapter.
The original archived enrollments predate that helper. Option 4 and local
keyboard media do not include it.
