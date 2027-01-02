# Private SSH setup from the media menu

[Criteria](criteria.txt) · [Starting revision](base) · [Physical acceptance](https://github.com/jordanhubbard/agentos/issues/468)

Choice 4 builds a private x86-64 UEFI setup disk. The operator gets a
full administrative shell on the Linux installer. It can monitor an
independent serial target. The PC99 and Pi 5B disks contain diagnostics.
Neither boots a resident SSH service. For a separate experiment on
installed PC99 and Arm virt disks see [persistent pair](../usb-persist/).

## Build on trusted Linux

Use the [standalone PC and Pi builds](../rebuilt-menu/), the
[SSH setup dependencies](../usb-ssh-fit/) and the compact Arm virt inputs
for the independent serial test. Keep all scratch on trusted private
storage. This requires KVM, QEMU, firmware, the pinned USB modules and
a Linux filesystem with hard links. No TAP, sudo, physical drive or
external network is needed for these tests.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
export MGMT_DEPS USB_MODULE MGMT_ARM
unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT
export PC_REBUILT="$pc/build/agentos-pc99.raw"
export PI_REBUILT="$pi/build/pi.raw"
private=$(mktemp -d)
export SSH_MENU_OUT="$private/setup"
make GUEST_OS=none install-media
```

Choose **4**. Enter HP, Pi and setup capacities in that order using
exact decimal byte counts aligned to 512 bytes. See the [size limits](../keyboard-menu/).
Review the destination and sizes. Type **BUILD SSH**. Plain BUILD cancels.
The output must be absent under a canonical, owner-private directory
outside this checkout. Trusted ancestors, tooling and account are assumed.
Use a short path. For a persistent private build choose protected storage
instead of temporary scratch.

Only use a successful result.json. The fitted image is ssh-setup.raw.
The current directory inside the output holds the base installer.raw,
host.pub, operator and operator.pub. Keep the operator private key on
the management workstation. The installer contains a private host key.
Never publish either image or distribute the output directory. Protect
the result and digests independently. A digest copied from an untrusted
directory cannot authenticate it. Failure can leave credentials and
partial files. Quarantine the directory and rebuild into a fresh path.
Old copies of media and keys stay usable. Rotation here tests replacing
the entire disk and does not revoke other copies.

## Validation

Use [answers](answers) only for the virtual sizes in this run.
The fitted loopback path checks both declarations and Linux sector
counts before any menu action. It uses QEMU restricted user networking
with an ephemeral 127.0.0.1 SSH forward. The separate [direct Ethernet
test](../ssh-sized/) retains its own TAP and carrier-loss assertions.
The debug boot has zero writable disks and exercises an independent
Arm virt serial stream. No actual Pi firmware or HP ports are exercised.

```sh
make GUEST_OS=none test-ssh-menu
make GUEST_OS=none test-keyboard-menu
make GUEST_OS=none test-rebuilt-menu
cargo test --locked --offline -p xtask --lib -- install_menu::
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none install-media < docs/qualification/jan01/ssh-menu/answers
```

The dedicated integration test uses its own disposable directory. It
checks stale inputs, private file modes, receipt identity, permission
denials and refusal to overwrite an existing enrollment.

## Connection and recovery boundary

The [installer](../../../../tools/management/installer.c) requests
10.0.2.15/24 on eth0. Use a dedicated isolated link only. The following
client example assumes a separately authorized setup boot and a trusted
host.pub file digest from the build. It makes no network configuration
changes. The QEMU tests instead use a private forwarded port.

```sh
cd "$SSH_MENU_OUT"
printf '%s  current/host.pub\n' "$trusted_host_file_sha256" | sha256sum -c -
pins=$(mktemp)
printf '10.0.2.15 %s\n' "$(cat current/host.pub)" > "$pins"
ssh -F /dev/null -o IdentitiesOnly=yes -o ForwardAgent=no \
    -o StrictHostKeyChecking=yes -o UserKnownHostsFile="$pins" \
    -o GlobalKnownHostsFile=/dev/null -i current/operator root@10.0.2.15
```

Stop on any identity mismatch. Recheck the original build and isolate
suspect media. Do not accept a newly discovered key as a substitute.
A root operator can bypass all menu checks. Never attach another
writable disk during debugging. Physical writes, exact recovery plans
and device approval remain under [#468](https://github.com/jordanhubbard/agentos/issues/468).

## Recorded runs

* [Before](before.gz) rejected choice 4. [Initial enrollment](live.gz)
  passed before the extra fitted writer check. [Existing destination](duplicate.gz)
  and [conflicting enrollment](conflict.gz) failed before provisioning.
  With the initial export, its two base hashes and exact capacities,
  setting SSH_SETUP_SHA256 to 64 zeros for
  `make GUEST_OS=none test-installer-fitted-loopback` returned
  [hash mismatch](refusal.json) before creating a QEMU log or attaching
  targets. The offline [client settings](client-config) were checked
  with ssh -G and the pinned address with ssh-keygen -F.
* The [dedicated test](ssh.gz) passed in 161.91 seconds.
  [Keyboard suite](keyboard.gz) passed 3, [selectors](selectors.gz)
  passed 2 and [management](management.gz) passed 38 with 60 ignored.
  The first [host run](host.gz) caught three tracked evidence files
  using a reserved package manifest name. [Renaming only](https://github.com/jordanhubbard/agentos/commit/bb5cad92e0f5b0cfffbfad83ae4cee5b4d1b2e2f)
  restored the [policy check](policy.gz). The [host rerun](host2.gz)
  passed with 734 Rust tests and 206 ignored.
* The [previous](fitted/previous-check.json) and [current](fitted/current-check.json)
  base builds and [fitted writer](fitted/write.json) agreed on both disk
  hashes. The [preflight](fitted/attached) recorded 266242 and 491524
  sectors. The [rotation](fitted/rotation.json) recorded three distinct
  boot IDs and denied wrong operators, host pins and reverse forwarding.
  The [fitted GPT](fitted/gpt) passed sgdisk -v. Comparing 132120576
  bytes at offset 1048576 with cmp verified the unchanged EFI partition.
  See [permissions](fitted/modes) and [independent hashes](fitted/full.sha256).
* The [final menu invocation](final.gz) published its [summary](fitted/result.json)
  only after a [debug boot](fitted/debug.json) using the same fitted image
  and host pin. [Collector checks](fitted/sessions.json) cover busy and stale
  clients and loss reporting. The [provision receipt](fitted/provision.json)
  identifies both targets. No key material or raw disk is included.
