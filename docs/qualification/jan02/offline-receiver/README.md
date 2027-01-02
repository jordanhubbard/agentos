# Separate the offline receiver from the media

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [AgentOS revision](base) · [External revision](receiver)
· [Artifact hashes](SHA256SUMS) · [Instructions](RECEIVER.md)

The private agentos-prep receiver archive contains its pinned decoder,
C++ renderer inputs, hosted source and locked Rust dependencies. The
only file under client/ is agentos-media. Keeping the transfer separate
lets the operator reuse an authenticated build without circulating a
disk or enrollment. The [two](deliver-a.gz) [assemblies](deliver-b.gz)
compared equal. [Offline compilation and PTY checks](deliver-check.gz)
used a fresh Cargo home on the [previous host](../offline-keyboard/versions).
The [original suite](receiver-host.gz) and [compact extraction](compact-test.gz)
passed. Compact and standalone builds produced identical binaries.
The digest list covers private files. The guide here redirects its links
to the equivalent evidence pages. The artifacts remain private.

## Rehearse independent sizing

The old two-argument interface passed the sizes read from media.json
straight back to the decoder. It remains available for compatibility.
The new --fitted mode requires canonical decimal sizes for all three
roles and matches them before menu display. The decoder retains the
format checks and performs full verification on verify or extract.
Supply independently checked measurements. Matching sizes cannot
establish physical identity, freshness or write authorization.

In the extracted receiver after make receiver-check, set TRANSFER_DIR
to the trusted [fitted transfer](../installer-qmp/media.json) directory
and PLAN to the original [virtual inventory](../installer-qmp/large.json).
The package builder and test harness assume trusted local paths.
No device paths are opened. Use new private output directories.

    set -eu
    umask 077
    export TRANSFER_DIR
    export SETUP_BYTES=$(jq -er .setup.bytes "$PLAN")
    export PC99_BYTES=$(jq -er .pc99.bytes "$PLAN")
    export PI5B_BYTES=$(jq -er .pi5b.bytes "$PLAN")
    export TRANSFER_SHA256=6e83d33aceaaff6296f89d9a1afc757d565756ed66b7ca85a4052de02868ad92
    export RECEIVE_OUT="$(mktemp -d)/received"
    make test-fitted-receiver

[Results](fit.txt) cover the 8 GB setup, 8 GB PC and 16 GB Pi case.
The test tried a leading zero, three single-role size changes, swapped
PC and Pi sizes and a changed manifest. Each failed before the menu.
Only the setup disk was extracted. It matched the saved original
byte for byte. No additional boot of this keyboard image is claimed.

## Private SSH

The [separate enrolled image](../ssh-received-boot/) workflow was
exercised with a previously prepared 251660288-byte disposable lab
setup and its own receipt. Only the compressed setup was copied from
that transfer. The current decoder came from the new receiver.
[Checks](deliver-private.gz) covered cancellation, wrong packed pin,
0600 publication, overwrite refusal and equality to the original disk.
All key material, private digests, boot IDs and shell logs stay private.

For a fresh rehearsal, follow the [operator procedure](RECEIVER.md).
In the agentOS checkout set INSTALLER_OUT to the original private
current directory, SSH_SETUP_RAW to the newly received file and
MGMT_RESULT to a new path. Use base_sha256, host_pub_sha256, sha256
and setup_bytes from the independently authenticated setup result for
INSTALLER_SHA256, INSTALLER_HOST_SHA256, SSH_SETUP_SHA256 and SETUP_BYTES.

    taskset -c 0-15 make GUEST_OS=none test-management-ssh test-management-client

[Five CLI tests and the QEMU operator test](operator.txt) passed.
The [redacted result](operator.json) confirms root terminal access,
menu cancellation, wrong key refusals, revocation for this boot and
zero writable disks. The private received.jq check bound this boot
to the expected image and host and required a different boot ID from
the earlier client session. Reboot restores the embedded enrollment.
This is a Linux setup manager on loopback, with no installed guest
SSH, Pi execution or physical qualification.
