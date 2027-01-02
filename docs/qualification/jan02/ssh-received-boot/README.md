# Boot the private setup image after transfer

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.md) · [AgentOS base](base) · [External builder](builder) · [Results](summary.json)

The private keyboard and SSH installer ran under x86-64 QEMU/KVM
with loopback forwarding on one Linux host. The authorized operator
obtained root on the setup manager. This grants the power to bypass
writer policy. The PC99 and Pi 5B images remain diagnostic payloads
without installed SSH. No physical devices were attached.

## Repeat privately

Use the trusted external agentos-prep bundle at the recorded revision
and boot/PRIVATE-SOURCE.md. The bundle SHA-256 is
fc90ddf9fdc01239be6b94184b259420f2d706c7c27ded60d12b304e4978ea34.
The external repository has no public remote. Use [management drivers](../installer-drivers/),
[compact inputs](../ssh-menu-verify/) and the [host toolchain](../repeat-media/versions).
The working agentOS clone is temporary. It changes the management
build to install the external renderer separately from PID 1. The
writer, login service and operator test are unchanged. With absolute
paths and environment set as in the external guide, run in that checkout

    set -eu
    umask 077
    export lab="$(mktemp -d)"
    export S="$lab/build"
    make native-ssh-tree ssh-menu
    taskset -c 0-15 make ssh-qualify
    make ssh-check ssh-negative
    make -C "$S/tree" GUEST_OS=none PRIVATE_OUT="$lab/tools" export-media-preparation
    mkdir "$lab/client"
    tar xf "$lab/tools/preparation.tar" -C "$lab/client"
    export MEDIA_TOOL="$lab/client/agentos-media"
    taskset -c 0-15 make native-ssh-delivery

Only the decoder and compressed setup image enter the transfer.
The image contains a private host key and the operator's public
authorization. Protect every copy. Authenticate both image hashes,
capacity and the separate host pin through a trusted channel. Keep
the operator key separate. Never reuse the test credentials.

## Evidence

Both enrollments passed. Three rotation sessions denied wrong keys,
wrong host identities, reverse forwarding and new logins after RAM
revocation. [Display checks](display.txt) exercised local keyboard
and SSH menus. The monitored write took 42.656 seconds, including
checks beyond disk I/O. The observer retained root before and after
release. Both PC diagnostic boot paths ran. The Arm reader checked
the Pi payload without executing it.

The [delivery test](delivery.txt) booted the original fitted image,
extracted an independent 0600 copy and compared bytes. The
[staging path](../../../../xtask/tests/management/usb_boot.rs) checked
that copy against the original pin and fitted geometry before the
[operator test](../../../../xtask/tests/management/access.rs) booted
it. Both sessions used zero writable disks and the same independently
pinned host identity with distinct boot IDs. Each proved a root PTY,
menu cancellation, wrong-host and wrong-operator denials and revocation.
Removing authorized_keys in RAM stops fresh logins for this boot.
Reboot restores the embedded enrollment. Previously open sessions
and outstanding copies require separate handling.

The receipt checker rejected eleven mutations including a reused
boot ID. Replaying it from a fresh bundle clone also passed. The
[host suite](host.txt) passed 773 focused tests with 222 ignored.
The [frontend suite](frontend.txt) passed. Raw transcripts, credentials
and media remain private. This is a management integration check.
Physical boot, installed debugging and hardware isolation remain open.
