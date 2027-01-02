# Build diagnostic installers without installing the old driver tree

The keyboard and SSH installers use Linux 7.0.0-48-generic on the
x86-64 management machine. Pi 5B is a destination. The build host here
ran 7.0.0-56-generic. Previously, even with the kernel in MGMT_DEPS,
the build required modules under /lib/modules/7.0.0-48-generic. SSH
also required /lib/firmware. A module was reopened after its hash check.

## Prepare once on a trusted Linux builder

Use [the matching inputs](../../dec31/usb-ssh/) and the workspace Rust
toolchain with its locked dependencies cached. Use a private local directory
and a fresh absolute output. The default input is /lib. To use extracted
packages instead, set MGMT_DRIVER_ROOT to the absolute directory directly
containing modules and firmware. The keyboard profile only reads the three
HID files. The export target needs all 37 inputs.

```sh
umask 077
# In a fresh checkout on each builder, initialize the ignored lock from the tracked pin.
if test ! -e Cargo.lock && test ! -L Cargo.lock; then cp -n boards/installer/pc-rebuild.lock Cargo.lock; fi
cmp boards/installer/pc-rebuild.lock Cargo.lock || exit 1
private=$(mktemp -d)
export DRIVER_OUT="$private/lib"
make GUEST_OS=none installer-drivers
```

Keep the bundle private, including LICENCE.r8169. It contains the
[compressed modules](../../../../tools/management/menu-modules.sha256)
and compressed copies of the [firmware](../../../../tools/management/menu-firmware.sha256).
It excludes SSH keys, setup images, the management kernel and the separate
USB storage module. Keep using MGMT_DEPS and USB_MODULE. This addresses
driver portability only. Host libraries, BusyBox, image tools, KVM and the
remaining [keyboard](../../jan01/keyboard-menu/) or [SSH](../ssh-menu-verify/)
prerequisites still apply.

## Use the copied directory

```sh
export MGMT_DRIVER_ROOT="$private/lib"
make GUEST_OS=none test-installer-drivers
make GUEST_OS=none install-media
```

Choose 3 for fitted keyboard or 4 for SSH. Before choosing 4, set
SSH_MENU_OUT to a new absolute path under a private directory. Guard the
result as root credentials. Use a fresh path if an output operation fails.
The test uses disposable copies under TMPDIR. An explicit empty, relative
or incomplete driver root fails without trying the host tree.

The [host tool](../../../../xtask/src/bin/agentos-menu-drivers.rs)
captures regular final components with no-follow and nonblocking opens,
limits compressed and expanded bytes to 4 MiB each per file, and limits
the Zstandard window to 8 MiB. It checks compressed module hashes before
decoding and firmware hashes after decoding. Images use those checked
payloads. The firmware pins allow recompression. Trust the source
directory hierarchy, build tools, repository and private account. There
is no filesystem latency guarantee, atomic bundle publication, or defense
against another process controlling that account.

## Rehearsal

[Criteria](criteria.txt) · [Base](base) · [Versions](versions) · [Bundle inventory](bundle.sha256)

Use the compact diagnostic PAIR_INPUT, MGMT_ARM, MGMT_DEPS, USB_MODULE
and USB_KERNEL described in [the USB exercise](../ssh-usb-size/).
The following answers use synthetic capacities for disposable QEMU disks.
The CPU sets refer to this host. Each menu ran separately with its own
output. The baseline used the original build recipe and no override.

```sh
export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
unset MGMT_RESULT MGMT_PUB PC_REBUILT PI_REBUILT INSTALLER_PRIVATE_EXPORT SETUP_BYTES
f=docs/qualification/jan02/installer-drivers
unset SSH_MENU_OUT
/usr/bin/timeout -k 15 800 taskset -c 16-23 make GUEST_OS=none install-media <"$f/keyboard"
export SSH_MENU_OUT="$(mktemp -d)/new"
/usr/bin/timeout -k 15 800 taskset -c 8-15 make GUEST_OS=none install-media <"$f/ssh"
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
cargo test --locked --offline -p xtask --test management
```

The [focused run](check.gz) compared the default decoded tree with a
relocated admission tree. It refused damaged firmware, missing, symlinked,
FIFO and damaged HID inputs with exit 1 and no output. Removing network,
serial and firmware inputs still produced the same three HID files in
local mode. The [first test recipe](check-first.gz) exited 2 when Make
expanded a shell variable prematurely. Escaping the dollar fixed it.
The [first menu launch](initial) exited 2 on incomplete input through
a local timeout wrapper. Use /usr/bin/timeout for redirected answers.

The two [keyboard](usb-local.trace.gz) and [SSH](usb-menu.trace.gz)
file-open traces from the host tool show 3 and 37 driver opens respectively,
each with O_NONBLOCK and O_NOFOLLOW under the copied directory, zero
under system firmware or module directories. Repeat with the corresponding
role and a new output for each run.

```sh
role=usb-menu
strace -o "$private/$role.trace" -s 320 -e trace=open,openat,openat2 \
  _build/cargo/debug/agentos-menu-drivers "$MGMT_DRIVER_ROOT" \
  "$private/$role" 7.0.0-48-generic "$role"
```

The QEMU runs used the initial [export](export.gz). The later
[re-export](reexport.gz) adds LICENCE.r8169 to the private input kit.
All 37 compressed files compared equal. Both SSH initrds already include
the notice from the repository. [Staging logs](staging) record the selected
root. The four [keyboard modules](keyboard-modules.sha256), including
the separate USB storage input, and modules.sha256 matched the baseline
byte for byte. The SSH session reported the [loaded modules](modules)
and [firmware hashes](firmware) matching the firmware manifest.

[Host regressions](host.log.gz) passed including 766 focused xtask tests
with 219 ignored. [Management](management.gz) passed 86 with 107 ignored.
No device was connected or written. The work covers the host build and
disposable QEMU media. It does not qualify release distribution, HP or
Pi boot, physical USB, network hardware or cluster installation.

A [clean build](clean.gz) used git checkout-index -a with an empty
destination and the [source tree](source-tree) before adding this evidence
directory. The [initial failure](clean-first.gz) was a missing ignored
Cargo.lock. The tracked pc-rebuild.lock matched the original workspace
[lock hash](lock.sha256). After copying it into the clean workspace,
test-installer-drivers compiled offline and passed with the relocated kit.
No dependency resolution changes were required. Three [invalid roots](invalid-roots)
were also tried with installer-drivers, each with a fresh destination and
a 15 second bound. All returned Make exit 2 without creating the output.

The [SSH menu](ssh.json) passed with a 268435968 byte setup disk.
All three [rotation sessions](ssh-rotation.json) opened root PTYs, refused
wrong operator and host credentials, denied reverse forwarding and refused
access following in-memory removal. The [observer](observer.json) and
[operator](operator.json) recorded session revocation and stale denial.
The [write](ssh-write.json), [target checks](ssh-targets.jsonl) and
[debug exercise](ssh-debug.json) passed. The setup disk has administrative
SSH authority. The installed diagnostic images do not. No persistent
revocation across reboot was demonstrated.

An [independent check](independent) used sha256sum -c on the nine compressed
modules and 28 expanded firmware files. All 37 decoded files from the SSH
staging tool compared equal to zstd -dc of the relocated inputs.

The [baseline](baseline.json) and [relocated keyboard run](keyboard.json)
both produced fitted 268435968 byte setups. The [original](baseline-written.json)
and [relocated](keyboard-written.json) postflight verified the written
disks, including both PC boot paths and the Pi payload read. The Arm
reader did not execute that payload. Whole disk hashes differ between
builds. Only driver equality is claimed. The baseline started on the
original recipe before edits. The SSH run started while the auxiliary
modules.sha256 receipt was being restored. The keyboard run used the
restored receipt. The staged Rust executable source stayed unchanged.
