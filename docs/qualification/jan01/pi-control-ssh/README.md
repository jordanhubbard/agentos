# Pi control media through a dedicated SSH installer

[Criteria](criteria.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Keyboard profile](../pi-primary/) · [SSH precautions](../ssh-access/OPERATOR.md)

The x86-64 Linux setup machine accepts an explicitly enrolled Ed25519
operator and grants full administrative access. Root can bypass the menu.
Keep the host key private and verify its public pin independently.
Use an isolated management network only. The configured address is
10.0.2.15. The [Pi debug UART](../../../../boards/rpi5/CONTROL.txt)
grants control without a login. Physically secure it. Neither installed
target inherits the Linux manager, its credentials or an SSH daemon.

## Reproduce on a private QEMU host

Use the [same provisioned disks](../pi-primary/) and matching receipt.
Set MGMT_DEPS and USB_MODULE to the trusted inputs for that build.
BOOT_DISKS contains the two raw sources. Use absolute paths.

    export MGMT_DEPS USB_MODULE BOOT_DISKS
    export BOOT_RECEIPT="$BOOT_DISKS/provision.json"
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT INSTALLER_OUT INSTALLER_SHA256 AOS_PI_CONTROL
    export MGMT_RESULT="$(mktemp -d)/check"
    make GUEST_OS=none test-installer-pi-control-ssh

To build a separate private setup image with your own operator public
key, use the same inputs and a new directory. This operation makes files
only. The image contains a private SSH host key. Never publish it.

    umask 077
    export INSTALLER_OUT="$(mktemp -d)/setup"
    MGMT_PUB=/absolute/operator.pub make GUEST_OS=none installer-usb-pi-control

## Evidence

The [first](first.json) and [final](access.json) disposable enrollments
used different host keys. The final Q35 KVM run used loopback forwarding,
USB scratch targets and no serial console. It checked the [local menu](menu)
and remote warning before selecting the Pi disk. [Pasted input](queued.gz)
and [empty confirmation](cancel.gz) failed to authorize a write. Both
[PC](pc99.gz) and [Pi](pi5b.gz) writes passed [whole disk checks](result.json).
The PC disk produced the expected [display](display.json) on a separate
QEMU boot. No Pi execution or physical write occurred. SHA256SUMS identifies
ephemeral setup inputs that were discarded.

The real SSH client rejected wrong host and operator identities, opened
a root PTY, cancelled the menu and lost fresh login after authorized_keys
removal in RAM. This does not evict sessions or persist across reboot.
Terminate sessions and replace all old media to retire an enrollment.

The missing key, key supplied to the local profile and ordinary Pi payload
all returned Make status 2 as expected (missing, localkey, wrong). The stock
USB regression passed twice. The final host suite passed including 746
focused tests with 212 ignored. Management passed 46 with 70 ignored and
both client suites passed 11 total. The ignored hardware scenarios remain
unqualified. Logs are gzip files with corresponding exit status files.
