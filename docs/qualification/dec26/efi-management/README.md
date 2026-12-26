# EFI and administrative SSH for the v0.9.0 diagnostic pair

[Issue 536](https://github.com/jordanhubbard/agentos/issues/536) ·
[Input build](../boot-media/) · [Management trust model](../../../TCB.md#dedicated-management-guest)

This is a host qualification change after the release. Use a private
Linux x86-64 lab with KVM and local scratch. Only QEMU may use the
automatic writer. Never attach physical drives or boot it on a board.
Enrollment sectors and firmware device paths do not establish safe
ownership of a physical disk. Quarantine interrupted writes even if
the next boot finds a valid header. Cold VM restarts cannot prove
durability across a power failure.

## Reproduce

Use the exact private kit from the input build. A new build can
change the receipt or GPT identity and require a separate review.
Set GNU_EFI_SOURCE and AAVMF_DIR using the [EFI setup](../../dec21/admission-efi/).
Use the [management setup](../../dec21/management/) for MGMT_DEPS,
MGMT_ARM and host packages. Keep the logs and image files private.

```sh
set -eu
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=063b4df74840c5a1fc9efc10ad1cf2e80420af86258d01728fbf9476ab1c133a
(cd "$BOOT_KIT" && sha256sum --strict -c SHA256SUMS)
test "$(sha256sum "$BOOT_KIT/SHA256SUMS" | cut -d' ' -f1)" = "$BOOT_KIT_SHA256"
timeout -k 20 1600 make qualification-efi-install
timeout -k 20 1600 make qualification-efi-verify
# Set install_dir to the first command's Qualification evidence directory.
jq -e '.passed and .cleanup.scratch_removed' "$install_dir/result.json"
lab=$(mktemp -d /var/tmp/aos-check.XXXXXXXX)
MGMT_PROFILE=release09 MGMT_WRITER="$install_dir/install.img" \
  MGMT_RESULT="$lab/results" make qualification-management
cat "$lab/results/result.json"
cargo test --locked --offline -p xtask --test management
cargo test --locked --offline -p xtask --lib qualification::provision
make test-host
```

## Admission controls

The [original installer](before.json) refused this manifest. The
allowlist adds only that SHA-256 digest to both EFI suites. For the
[writer](changed-install.json) and [reader](changed-verify.json)
negative tests, copy the kit, append a newline to provision.json,
replace its SHA-256 entry in SHA256SUMS and supply the new valid
manifest digest b95366051a8180fcbd4128981f77df5011945d8d7494155e8f79734bea16465e.
Both refused it and cleaned up without exporting a firmware image.

Leave MGMT_PROFILE unset for the original compressed admission writer.
The release09 profile accepts the exact raw USB writer and selects
the matching PC99 disk hash. The Pi disk pin is common to both.
Both profiles read a bounded regular file into private scratch and
verify the raw bytes before QEMU starts. The legacy path also checks
the compressed copy before decompression. The [wrong writer](profile-mismatch.json)
test passed the legacy archive to release09 and failed before VM launch.
[Component tests](component.log.gz) cover malformed inputs, symlinks,
unknown profiles and launcher races. [Provisioning tests](unit.log.gz)
cover the supporting disk helpers.

## Independent reader

The [reader](verify.json) completed in 260.687 seconds. The
[firmware observations and disk hashes](verify.jsonl.gz) cover
the 8 GB PC99 disk with OVMF and 16 GB Pi disk with AAVMF. A fresh
VM ran the verifier after each writer exited. It refused SATA and
ambiguous targets, detected PC99 byte flips at 100, 134217728 and
7999999999, and the host rechecked both complete restored files.
The [host suite](host.log.gz) passed after correcting a
[format check](format-fail.log.gz).

## Automatic writer

The [writer suite](install.json) completed in 700.531 seconds.
Compare its pc99 and pi5b SHA-256 values with the [independent
exports](../boot-media/raw.sha256). Both firmware paths produced
the same 16 GB Pi image. The [event log](install.jsonl.gz) includes
the QEMU command lines, desktop boot checks, transport denials,
geometry and enrollment checks, interrupted I/O and retry outcomes.
Only the private PCI fixture accepted virtio and exercised injected
storage failures. The management profile pins the USB writer alone.

## Management boundary

The [legacy run](legacy.json) passed [both tests](legacy.txt) in
158.47 seconds. Use the original [legacy command](../../dec21/management/)
without setting MGMT_PROFILE to repeat it. Each stage gets a fresh
key and a dedicated diskless Linux management VM with a full root shell.
The administrative host, image builder, key distribution, QEMU and
console wiring are trusted. This test uses loopback SSH, KVM for
management and TCG for targets. PC99 runtime boots the installed file
with an emulated debug port. Arm runtime boots the separately pinned
Arm virt admission image. AAVMF writes the Pi file but cannot establish
Pi firmware boot. Physical HP USB console access, Pi UART operation,
hardware isolation and installation of a working cluster remain open.

The [release09 run](results.json) passed [both tests](results.txt)
in 159.35 seconds. Each of four roles demonstrated UID 0 and rejected
a wrong key, mismatched host, reverse forwarding, revoked credentials
and replay. Reenrollment also exercised a revoked initrd substitution
at launch. No keys, root filesystems or automatic writers are published.
