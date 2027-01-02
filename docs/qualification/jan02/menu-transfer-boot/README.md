# Keyboard transfer verification before publication

[Criteria](criteria.txt) · [Starting commit](base) · [Tools](versions) · [Physical gate](https://github.com/jordanhubbard/agentos/issues/468)

Options 2 and 3 previously exercised the setup image before transfer packaging.
The menu now consumes the selected four files through the receiver, including
the resized setup when applicable. The extra rehearsal takes place before
the top-level result appears. Treat any directory lacking that success
record as incomplete, even if a nested test passed.

The menu reuses the existing written-target test. Provisioning supplies the
reviewed PC and Pi source/partition combinations and the selected pair supplies
the reader. The existing archive and SSH paths keep their explicit profiles.
The keyboard test cancels once per drive and checks zero writes, confirms
each write by keyboard, shuts down and hashes both complete disks. It keeps
open file handles across the target checks. PC99 runs twice under QEMU with
different console paths. Arm U-Boot reads and hashes agentos.img without
executing it. The parent checks the receipts against the original selection,
then verifies the setup and all transfer streams again.

## Repeat on Linux

Follow the [keyboard prerequisites](../../jan01/keyboard-menu/) with KVM,
OVMF and absolute PAIR_INPUT, MGMT_DEPS and USB_MODULE paths. These tests
use the compact desktop and admission Pi profile. Use a private directory
with room for scratch disks. The answers specify artificial capacities.

```sh
umask 077
export TMPDIR=/var/tmp MGMT_PROFILE=compact
unset PC_REBUILT PI_REBUILT MGMT_PUB INSTALLER_PRIVATE_EXPORT
make GUEST_OS=none test-keyboard-menu
make GUEST_OS=none install-media <docs/qualification/jan01/fitted-transfer/answers
cargo test --locked --offline -p xtask --lib install_menu::
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
MGMT_RESULT="$PWD/docs/qualification/jan01/ssh-control-readback/final" \
  make GUEST_OS=none check-installer-ssh-control-targets
```

The [compact](compact/) and [resized](final/) runs record the selected
manifest, summary, original provisioning, keyboard writes, target results
and boot logs. The compact integration test injects stale environment
values. The fitted run also supplied bogus KEYBOARD_ARCHIVE, PI_READER,
TRANSFER_DIR, TRANSFER_SETUP_BYTES and TRANSFER_SHA256. Neither selected
those inputs. Earlier base-run (base.gz) and chosen pilots predate the
final post-boot digest check. Two earlier attempts (fit and fitted, exit 2)
lost redirected answers at the first prompt under the host timeout wrapper.
Use the direct command above. The Make stages have their own deadlines.

## Refusals and regressions

* **changed** used a disposable copy of PAIR_INPUT. During test-installer-local
  after provisioning, replace arm/virtboot.bin there with the control reader
  (see [hashes](replaced)). The keyboard writes passed, then the wrong Pi
  reader failed. This pilot precedes the final digest check.
* **late** appended one newline to a disposable option 2 media.json after
  written/keyboard/qemu.log appeared. The change preserves parsed JSON.
  Both boot checks succeeded on already staged bytes. The manifest digest
  failed on return. See [event](late-event) and the two retained manifests.
* Both returned Make status 2 and left neither result.json nor pending.json
  at the top level. The focused tests mutate each required receipt field,
  cross profiles, reject UART control and reject incorrect setup length,
  symbolic links and FIFO inputs.
* Unit 9 passed. Management 79 passed and 100 ignored. Host checks passed
  including 759 focused xtask tests with 216 ignored. The pinned SSH control
  replay and a real [prior keyboard archive](../../jan01/keyboard-readback/)
  rehearsal passed separately (ssh.gz and archive.gz). No fresh SSH enrollment
  or OS gate was run here.

The staged reads bound input by observed length plus one byte. They assume
trusted parent directories, tools and account, with no filesystem latency
guarantee. The checks cannot exclude transient changes restored between
observations, or edits after publication. Keep independent pins and reverify
on receipt. These are private local keyboard diagnostics with no SSH keys.
No physical boot, device write, Pi execution, cluster installation or
public distribution clearance is established.

## Receiver checks

The additional menu stage took 83.82 seconds for compact and 82.17 seconds
for fitted on this host. Those are single-run test durations including
keyboard delays and two desktop boots. Each virtual disk reported zero
written bytes on cancellation. The completed writes used sparse output.
The integrity check covers the full logical size, including skipped zeros.

See the [private receiver procedure](OPERATOR.md) for independent pins
and replay. Do not substitute a matching filename from another build.
The generated PC GUID differs between the two successful builds.

Both private handoff copies passed verify, exclusive unpack and a fresh
written-target rehearsal. The delivered-compact and delivered-fitted
reports matched their respective written.json files byte for byte.
All six raw files matched the selected manifest hashes. The [checksums](SHA256SUMS)
cover the four files per transfer, their raw images and the Arm reader.
