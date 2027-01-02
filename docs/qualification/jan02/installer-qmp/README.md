# Deep installer evidence directories

An 8 GB setup image fitted in a private keyboard workspace failed during
QMP connection at cb5857b2a. See [the failed test](before.log) and
[its receipt](before.json). QEMU bound installer.qmp in its working
directory. The harness tried to connect with the entire absolute name.

At 18e47b4f4 the Linux client holds the directory descriptor during
connect and names the socket through procfs. No global working-directory
change, new listener, socket relocation or QMP protocol change is needed.
This assumes a trusted private working directory and mounted procfs.
Only the installer.qmp and late.qmp clients using qmp_session are covered.

Run `make GUEST_OS=none test-installer-qmp` on Linux. It tests both
names with real Unix listeners and refuses the absent peer. The
[focused output](test-installer-qmp.gz) and [host suite](host-final.gz)
include this test. The [management integration binary](management.gz)
ran with `cargo test --locked --offline -p xtask --test management`
and reported 94 passed and 126 ignored. The Linux test-host dependency
was added after the QEMU source snapshot. No runtime code changed.

## QEMU rehearsal

Use an absolute workspace with a long prefix, Linux KVM, OVMF and the
compact diagnostic pair and driver inputs described in
[installer-drivers](../installer-drivers/README.md). Use a private
copy of [the virtual inventory](large.json) as MEDIA_INVENTORY.
Run `make GUEST_OS=none install-media`, choose i3, review HP 8000000000,
Pi 16000000000 and setup 8000000000 bytes and confirm BUILD for these
virtual disks only. Use TMPDIR=/var/tmp. The recorded fit socket name
was 128 bytes including the private temporary directory and leaf.
No real disks were attached.

The recorded run used an external display build of the diagnostic
installer. Its private management Makefile installs a separate static
menu binary instead of a hard link to init. The standard repository
build retains its original display. The upstream QMP client, keyboard
events, limits and readback tests are identical. The [base](base.json)
and [fitted](fit.json) boots recorded the same complete target hashes
and zero writes before confirmation. The [fit test](fit.log) took
227.23 seconds including startup, writing and readback.

The receiver booted the [fitted transfer](media.json) and repeated both
writes. The [receiver keyboard result](recipient.json) matches the fitted
boot's keyboard receipt byte for byte. The [final report](written.json)
records desktop-port and desktop-usb boots and an Arm virt read of the
Pi firmware payload without execution. The recipient test took 271.72 s.
The full i3 build returned zero. These measurements cover a diagnostic
pair on one QEMU host, with no physical installation or cluster launch.
