# Install the QEMU pair from retained setup media

[Operator procedure](OPERATOR.md) · [Acceptance](criteria.txt) · [Source base](base) · [Tools](versions) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The existing [keyboard path](../pair-keyboard/) rebuilds the setup
disk using both original target images. The additional Make target
`install-qemu-pair-media` accepts a private two-file directory instead.
Use exactly the [previously checked setup build](../pair-keyboard/build.sha256)
and the [Arm firmware](../../../../boards/qemu-aarch64/admission.sha256).
The test binary embeds those pins independently of the supplied files.
Staging checks the final file descriptors for type, bounds the copy and
checks the staged bytes before QEMU. As elsewhere this assumes protected
parent directories and a trusted host account.

The [private package](package.sha256) contains OPERATOR.md, media.sha256
and the [two payloads](media.sha256) under media/. The extracted files
matched those hashes. The installer has no SSH credentials. Runtime
management still needs the source checkout, pinned Linux dependencies,
firmware and fresh keys. See [setup prerequisites](../../dec31/usb-pair/),
[installed pair](../usb-persist/) and [operator access](../pair-access/).
Neither the original source disks nor a USB kernel module were provided
to the receiving process. No fallback to the setup build occurs.

## Evidence

* [Before](before.gz) the Make target was missing. Replacing the image
  with a [symlink](link.json) or the [PC and Pi diagnostic setup](diagnostic.json),
  appending one byte to [firmware](firmware.json), adding an [extra file](extra.json)
  or setting [MGMT_PUB](enroll.json) failed before keyboard launch.
  Each used a new PAIR_STATE path. Keep failed states offline.
* [Installation](install.gz) took 116.62 s including both managers,
  keyboard waits and history checks. [Cancellations](keyboard/result.json)
  wrote zero bytes. Confirming [PC99](keyboard/verified-pc99.png) and
  [Arm virt](keyboard/verified-arm-virt.png) produced the pinned disks.
  [Device and inode checks](disk-identity.jsonl) cover before placement,
  after placement and persistence. [PC](reconciled.json) completed 32
  calls and [Arm](arm-reconciled.json) advanced from 190 to 6014.
* After shutdown the state directory was renamed on the same filesystem
  to private durable storage, preserving the disk inodes. QEMU_PAIR_MEDIA
  was unset. [Preflight](preflight.gz) passed before the separate boot.
* [Management](mgmt.gz) passed 38 with 63 ignored. [Host](host.gz)
  passed 737 xtask tests with 207 ignored. Run the following separately
  from the operator steps.

      cargo test --locked --offline -p xtask --test management
      make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

These are two bounded admission workloads with separate Linux managers
on one host. No new seL4 code, hardware support, resident physical
cluster, live migration or public redistribution claim follows.

The [separate boot](boot.gz) passed in 48.01 s with the same installed
disks, fresh manager IDs and fresh request IDs. [PC](boot-1/reconciled.json)
completed another 32 calls and [Arm](boot-1/arm-reconciled.json)
advanced from 422 to 5825. [Final preflight](final.gz) passed.
The [six journal rows](entries.json) include four receipts and two
deliberately unconfirmed fixture intents. The first [list command](records.gz)
succeeded but parsing the combined log [failed](mixed-error) because
Cargo warnings were mixed into JSON. Rerunning just the list command
with stderr separate confirmed six rows.
