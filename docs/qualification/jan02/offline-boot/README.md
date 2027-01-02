# Boot the offline keyboard receiver output

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [Base revision](base) · [Tools](versions) ·
[Receiver procedure](../offline-keyboard/OFFLINE.md)

Use the exact private offline archive from the [pinned diagnostic build](../offline-keyboard/SHA256SUMS).
Verify its hash separately before unpacking and running make offline-check.
[Receiver log](receiver.gz). Keep RECEIVED set to that extracted kit root,
including client/transfer and extracted. Use a trusted local directory
without spaces, Linux x86-64 with KVM, QEMU, OVMF, mtools, GNU tar and
cpio and the agentOS offline Rust build environment. From agentOS run

    umask 077
    export RECEIVED=/absolute/path/to/checked/receiver
    export MGMT_RESULT="$(mktemp -d)/boot"
    make GUEST_OS=none test-installer-offline

The [test](../../../../xtask/tests/management/inventory.rs) authenticates
the four transfer files against the [reviewed manifest](../offline-keyboard/source-media.json)
and checks private copies of all three received raw files. It boots that
setup copy. It reads the single EFI file through mtools and finds initrd by
name inside the pinned GRUB tar. The FAT and GRUB offsets still depend on
this kit. No manual initrd offset or length is required. It compares the
complete cpio listing to local.files and checks both embedded compressed
payloads and their size and digest records against the staged transfer.
It never runs the receiver's decoder or opens a host block device.

The [first attempt](first.json) correctly refused the older hardlink
assumption. The previous image stored the installer and init as one file.
This build has separate, nonempty executables. Each reader selects its
own layout before parsing. The fixture tests reject the opposite layout,
truncated hardlinks and empty or identical split payloads. The [older
8 GB and 16 GB transfer](standard.gz) passed inventory-installer-transfer.
The [management suite](management.gz) passed 98 with 133 ignored.
The [host run](host-boot.gz) passed 774 focused tests with 224 ignored.

The [QEMU run](boot.gz) took 66.74 seconds. The [menu](menu.png) and
[inventory](inventory.png) offered disposable USB files. Cancellation
wrote zero bytes on each device. After confirmation and shutdown, both
the [PC](verified-pc99.png) and [Pi](verified-pi5b.png) full raw hashes
matched the [expected values](result.json). QMP write counters cover
actual I/O, not logical capacity. The keyboard installer had no NIC or
SSH enrollment. This exercises creation of diagnostic media only.
Neither target was booted in this test.

To repeat refusals, copy the receiver into four independent fresh trees.
In each copy replace byte 100 with ASCII X in one of the files below
and rerun the same Make target with a new MGMT_RESULT. Each returned
Make exit 2, a failing result and no qemu.log.

* [client/transfer/media.json](reject-manifest.json)
* [extracted/setup.raw](reject-setup.json)
* [extracted/pc99.raw](reject-pc99.json)
* [extracted/pi5b.raw](reject-pi5b.json)

## Separate runtime SSH regression

The new operator.tar did not match the [previous pin](../pair-watch/kit.sha256).
The [current manifest](operator-pins) differs for agentos-place and
agentos-ssh. The cause of the binary differences was not isolated.
At the base revision, make GUEST_OS=none export-management-operator
with fresh PRIVATE_OUT directories produced the [same archive](operators.sha256)
in the working tree and two clean local clones using the same Cargo.lock.
Do not substitute this hash for another release.

After checking the extracted SHA256SUMS we used that kit as PAIR_CLIENTS
in the [saved pair procedure](../pair-transport-cut/), also running
test-pair-reviewed-shell. [Test summaries](pair.txt) cover a transport
cut, watch, resume, both administrative PTYs and preflight 7 to 8.
The [operator stop](runtime.json) used the reviewed Arm management boot.
[Revocation](operator.json) denied new logins. Existing shells are outside
that check. These separate Linux managers serve a PC99 and Arm virt lab
on one host. No credentials, private images or endpoint details are included.
